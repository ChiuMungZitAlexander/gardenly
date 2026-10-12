#!/usr/bin/env python3
# 美术素材流水线：用 Gemini 的图片模型批量出图，裁掉空白、缩到统一大小，挑好的放进客户端。
#
#   python3 tools/art/art.py list                     看素材清单
#   python3 tools/art/art.py gen --group pilot -n 3   试点那一批，每张出 3 个候选
#   python3 tools/art/art.py gen daisy_white_ripe     只出某一张
#   python3 tools/art/art.py cut                      把候选裁好、缩好
#   python3 tools/art/art.py page                     生成挑图页 art/index.html，用浏览器打开看
#   python3 tools/art/art.py pick daisy_white_ripe 2  选第 2 张，放进 client/assets/resources/art/
#   python3 tools/art/art.py anchor daisy_white_ripe  把选定的这张当「定稿样张」，以后出图都参考它的画风
#   python3 tools/art/art.py jobs --group shared -n 2 不自己出图，写一张出题单 art/jobs.md，交给别的画图工具照着画
#   python3 tools/art/art.py jobs --group vase1 --missing --split 6 --name vase1
#                                                     只写还没有图的；每 6 张图分一张出题单 art/jobs/vase1-01.md、-02.md……
#
# 要装：pip install pillow numpy
# 要有：环境变量 GEMINI_API_KEY，或者仓库根目录 .env 里的 GEMINI_API_KEY=...（这个 key 要开通付费才能出图）
#
# 目录：
#   art/raw/<素材>/<n>.png    模型给的原图（不进仓库）
#   art/cut/<素材>/<n>.png    裁好缩好的候选（不进仓库）
#   art/picks.json            每张素材选了第几张
#   art/style_anchor.png      定稿样张
#   client/assets/resources/art/<素材>.png   成品

import argparse
import base64
import concurrent.futures
import io
import json
import os
import shutil
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple

sys.path.insert(0, str(Path(__file__).resolve().parent))
from assets import ASSETS, Asset, build_prompt, select  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
ART = ROOT / "art"
RAW = ART / "raw"
CUT = ART / "cut"
PICKS = ART / "picks.json"
ANCHOR = ART / "style_anchor.png"
FINAL = ROOT / "client" / "assets" / "resources" / "art"

API = "https://generativelanguage.googleapis.com/v1beta/interactions"
DEFAULT_MODEL = "gemini-nano-banana-3"


# ---------------------------------------------------------------- 小工具


def api_key() -> str:
    key = os.environ.get("GEMINI_API_KEY", "").strip()
    if not key:
        env = ROOT / ".env"
        if env.exists():
            for line in env.read_text(encoding="utf-8").splitlines():
                if line.strip().startswith("GEMINI_API_KEY="):
                    key = line.split("=", 1)[1].strip().strip("\"'")
    if not key:
        raise SystemExit("找不到 GEMINI_API_KEY：设成环境变量，或者写在仓库根目录的 .env 里")
    return key


def candidates(folder: Path, asset_id: str) -> List[int]:
    d = folder / asset_id
    if not d.is_dir():
        return []
    return sorted(int(p.stem) for p in d.glob("*.png") if p.stem.isdigit())


def load_picks() -> Dict[str, int]:
    return json.loads(PICKS.read_text(encoding="utf-8")) if PICKS.exists() else {}


def picked_image(asset_id: str) -> Optional[Path]:
    """这张素材已经选定的那张（裁好的）。没选过就用第一个候选"""
    n = load_picks().get(asset_id)
    if n is None:
        have = candidates(CUT, asset_id)
        n = have[0] if have else None
    if n is None:
        return None
    p = CUT / asset_id / f"{n}.png"
    return p if p.exists() else None


# ---------------------------------------------------------------- 出图


class QuotaZero(Exception):
    pass


def call_model(model: str, prompt: str, refs: List[Path], aspect: str, size: str, background: str, key: str) -> Tuple[bytes, Dict[str, Any]]:
    """发一次请求，拿回一张图的字节和用量"""
    content: List[Dict[str, Any]] = [{"type": "text", "text": prompt}]
    for ref in refs:
        content.append({"type": "image", "mime_type": "image/png", "data": base64.b64encode(ref.read_bytes()).decode("ascii")})
    response_format: Dict[str, Any] = {"type": "image", "mime_type": "image/png", "aspect_ratio": aspect, "image_size": size}
    if background != "auto":
        response_format["background"] = background
    body = json.dumps({"model": model, "input": content, "response_format": response_format}).encode("utf-8")
    wait = 8.0
    for attempt in range(6):
        req = urllib.request.Request(
            API,
            data=body,
            method="POST",
            headers={"x-goog-api-key": key, "Content-Type": "application/json", "Api-Revision": "2026-05-20"},
        )
        try:
            with urllib.request.urlopen(req, timeout=300) as res:
                data = json.loads(res.read().decode("utf-8"))
            image = find_image(data)
            if image is None:
                raise RuntimeError("模型没有给图：" + json.dumps(strip_data(data), ensure_ascii=False)[:600])
            return image, data.get("usage") or {}
        except urllib.error.HTTPError as e:
            text = e.read().decode("utf-8", "replace")
            try:
                message = json.loads(text).get("error", {}).get("message", text)
            except ValueError:
                message = text
            if e.code == 429 and "limit: 0" in message:
                raise QuotaZero(message)
            if e.code in (429, 500, 502, 503, 504) and attempt < 5:
                print(f"    接口忙（{e.code}），{wait:.0f} 秒后再试", flush=True)
                time.sleep(wait)
                wait = min(wait * 2, 120)
                continue
            raise RuntimeError(f"接口报错 {e.code}：{message[:600]}")
        except (urllib.error.URLError, TimeoutError) as e:
            if attempt < 5:
                print(f"    网络不通（{e}），{wait:.0f} 秒后再试", flush=True)
                time.sleep(wait)
                wait = min(wait * 2, 120)
                continue
            raise
    raise RuntimeError("试了几次都不行")


def find_image(data: Any) -> Optional[bytes]:
    """从返回里找最后一张成品图。模型「思考」时画的草稿在 thought 里，不要"""
    found: List[str] = []

    def walk(node: Any) -> None:
        if isinstance(node, dict):
            if node.get("type") == "thought":
                return
            if node.get("type") == "image" and isinstance(node.get("data"), str):
                found.append(node["data"])
                return
            inline = node.get("inlineData") or node.get("inline_data")
            if isinstance(inline, dict) and isinstance(inline.get("data"), str):
                found.append(inline["data"])
                return
            for value in node.values():
                walk(value)
        elif isinstance(node, list):
            for value in node:
                walk(value)

    walk(data)
    return base64.b64decode(found[-1]) if found else None


def strip_data(node: Any) -> Any:
    """打印返回内容之前把大段的图片数据去掉"""
    if isinstance(node, dict):
        return {k: ("<...>" if k == "data" and isinstance(v, str) and len(v) > 200 else strip_data(v)) for k, v in node.items()}
    if isinstance(node, list):
        return [strip_data(v) for v in node]
    return node


def cmd_gen(args: argparse.Namespace) -> None:
    assets = select(args.names, args.group)
    if not assets:
        raise SystemExit("要出哪张？给素材名，或者 --group pilot")
    jobs: List[Tuple[Asset, int, str, List[Path]]] = []
    for asset in assets:
        refs: List[Path] = []
        for ref_id in asset.refs:
            ref = picked_image(ref_id)
            if ref is None:
                raise SystemExit(f"{asset.id} 要参考 {ref_id}，但它还没有出过图。先出它，再 cut，再来")
            refs.append(ref)
        use_anchor = not refs and asset.use_anchor and ANCHOR.exists() and not args.no_anchor
        if use_anchor:
            refs = [ANCHOR]
        prompt = build_prompt(asset, with_style_ref=use_anchor)
        if args.background != "transparent":
            # 模型出不了透明底的时候：让它画在纯色底上，cut 的时候再抠掉
            prompt = prompt.replace("Transparent background.", "Perfectly flat solid pure magenta (#FF00FF) background, no gradient, no texture.")
        start = max(candidates(RAW, asset.id) + [0]) + 1
        for n in range(start, start + args.n):
            jobs.append((asset, n, prompt, refs))
    if args.dry:
        for asset, n, prompt, refs in jobs:
            print(f"--- {asset.id} #{n}  {asset.aspect}  参考图：{[r.name for r in refs] or '无'}\n{prompt}\n")
        return

    key = api_key()
    print(f"要出 {len(jobs)} 张，模型 {args.model}", flush=True)

    def run(job: Tuple[Asset, int, str, List[Path]]) -> str:
        asset, n, prompt, refs = job
        began = time.time()
        image, usage = call_model(args.model, prompt, refs, asset.aspect, args.size, args.background, key)
        out = RAW / asset.id / f"{n}.png"
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_bytes(image)
        meta = {
            "model": args.model,
            "prompt": prompt,
            "refs": [str(r.relative_to(ROOT)) for r in refs],
            "aspect": asset.aspect,
            "size": args.size,
            "background": args.background,
            "seconds": round(time.time() - began, 1),
            "usage": usage,
            "time": time.strftime("%Y-%m-%d %H:%M:%S"),
        }
        out.with_suffix(".json").write_text(json.dumps(meta, ensure_ascii=False, indent=2), encoding="utf-8")
        return f"  好了 {asset.id} #{n}（{meta['seconds']} 秒）"

    failed = 0
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
        futures = {pool.submit(run, job): job for job in jobs}
        for future in concurrent.futures.as_completed(futures):
            asset, n, _, _ = futures[future]
            try:
                print(future.result(), flush=True)
            except QuotaZero as e:
                pool.shutdown(wait=False, cancel_futures=True)
                raise SystemExit(f"这个 key 的图片额度是 0，要先在 AI Studio 开通付费。\n接口原话：{e}")
            except Exception as e:  # 一张失败不耽误别的
                failed += 1
                print(f"  失败 {asset.id} #{n}：{e}", flush=True)
    if failed:
        raise SystemExit(f"有 {failed} 张没出来，重跑同一条命令会接着补")


# ---------------------------------------------------------------- 出题单


JOBS_HEAD = """# 出题单

这是要画的图。每一张：照「提示词」画，存成 PNG，放到「存到」写的路径（路径从仓库根目录算）。

要求：

- 背景要全透明。画图工具出不了透明底，就用纯洋红（#FF00FF）平涂的底，不要渐变、不要影子，也不要自己抠：后面 `cut` 会抠。
- 长边至少 1024 像素。主体完整地在画面里，四周留一点空，不要被切掉。
- 一张图只画一个主体。不要文字、边框、水印、地面、花盆。
- 只按这里的提示词画。不要拿别的游戏、别的画师的图当参考，也不要在提示词里提它们的名字。
- 写了「参考图」的，把那张图一起给画图工具，只学它的画风（线条、上色、细节多少），不要照着画它的内容。画图工具带不了参考图，就只照提示词画。
- 一张图画一次就行，不用自己挑、不用重画。哪张没画成，最后说一声是哪张。
- 只往 `art/raw/` 里放图，别的文件都不要动。

全部画完后，由流水线这边运行（画图的一方不用管）：

```bash
python3 tools/art/art.py cut
python3 tools/art/art.py page
```
"""


def cmd_jobs(args: argparse.Namespace) -> None:
    assets = select(args.names, args.group)
    if not assets:
        raise SystemExit("要画哪张？给素材名，或者 --group shared")
    if args.missing:
        assets = [a for a in assets if not candidates(RAW, a.id)]
        if not assets:
            print("这一批都已经有图了，没有要画的")
            return
    # 每个素材一段；一张出题单里放几段，看 --split
    blocks: List[Tuple[str, int]] = []
    for asset in assets:
        refs: List[Path] = []
        for ref_id in asset.refs:
            ref = picked_image(ref_id)
            if ref is None:
                raise SystemExit(f"{asset.id} 要参考 {ref_id}，但它还没有图。先画它，再 cut，再来")
            refs.append(ref)
        use_anchor = not refs and asset.use_anchor and ANCHOR.exists() and not args.no_anchor
        if use_anchor:
            refs = [ANCHOR]
        prompt = build_prompt(asset, with_style_ref=use_anchor)
        start = max(candidates(RAW, asset.id) + [0]) + 1
        outs = [f"art/raw/{asset.id}/{n}.png" for n in range(start, start + args.n)]
        lines = [f"## {asset.id}\n", f"- 长宽比：{asset.aspect}"]
        lines.append("- 存到：" + "、".join(f"`{o}`" for o in outs) + ("（每个路径一张，各画各的，不要复制）" if len(outs) > 1 else ""))
        if refs:
            lines.append("- 参考图：" + "、".join(f"`{r.relative_to(ROOT)}`" for r in refs))
        lines.append("- 提示词：\n\n```text\n" + prompt + "\n```\n")
        blocks.append(("\n".join(lines), len(outs)))
    total = sum(n for _, n in blocks)
    ART.mkdir(parents=True, exist_ok=True)
    if not args.split:
        out = ART / "jobs.md"
        out.write_text("\n".join([JOBS_HEAD] + [b for b, _ in blocks]), encoding="utf-8")
        print(f"出题单：{out.relative_to(ROOT)}（{len(assets)} 个素材，{total} 张图）")
        return
    # 分成几张：画图工具一次画太多容易超时，一张出题单最多 --split 张图
    sheets: List[List[str]] = [[]]
    room = args.split
    for block, n in blocks:
        if sheets[-1] and n > room:
            sheets.append([])
            room = args.split
        sheets[-1].append(block)
        room -= n
    folder = ART / "jobs"
    folder.mkdir(parents=True, exist_ok=True)
    for i, sheet in enumerate(sheets, 1):
        out = folder / f"{args.name}-{i:02d}.md"
        out.write_text("\n".join([JOBS_HEAD] + sheet), encoding="utf-8")
        print(f"出题单：{out.relative_to(ROOT)}（{len(sheet)} 个素材）")
    print(f"一共 {len(assets)} 个素材，{total} 张图，分成 {len(sheets)} 张出题单")


# ---------------------------------------------------------------- 裁切、缩放


def to_rgba(raw: Path):
    """读原图。模型给的是透明底就直接用；不是的话（纯色底）把底抠掉"""
    import numpy as np
    from PIL import Image, ImageDraw, ImageFilter, ImageOps

    im = Image.open(raw).convert("RGBA")
    a = np.asarray(im).astype(np.float32)
    if (a[..., 3] < 250).mean() > 0.02:
        return im
    rgb = a[..., :3]
    border = np.concatenate([rgb[0], rgb[-1], rgb[:, 0], rgb[:, -1]])
    bg = np.median(border, axis=0)
    dist = np.sqrt(((rgb - bg) ** 2).sum(axis=2))
    near = dist < 60.0
    if bg.max() - bg.min() < 150:
        # 白底、灰底这种：主体里也可能有接近底色的地方，所以只抠和画面边缘连着的那一片
        mask = Image.fromarray((near * 255).astype(np.uint8))
        padded = ImageOps.expand(mask, 1, 255)
        ImageDraw.floodfill(padded, (0, 0), 128)
        near = np.asarray(padded)[1:-1, 1:-1] == 128
    # 鲜艳的纯色底（洋红、纯绿）主体里不会有，花瓣之间漏出来的小洞也一起抠
    back = Image.fromarray((near * 255).astype(np.uint8))
    # 底色旁边的几圈像素是「主体和底色混在一起」的边：单独算它们有多透明、本来是什么颜色
    band = np.asarray(back.filter(ImageFilter.MaxFilter(9))) > 0
    edge = band & ~near
    inside = ~band
    # 边上每个像素本来的颜色：拿它里面那一侧的主体颜色往外抹过来
    weight = Image.fromarray((inside * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(4))
    colour = Image.fromarray((rgb * inside[..., None]).astype(np.uint8), "RGB").filter(ImageFilter.GaussianBlur(4))
    w = np.asarray(weight).astype(np.float32)[..., None] / 255.0
    known = w[..., 0] > 0.02
    subject = np.where(known[..., None], np.asarray(colour).astype(np.float32) / np.maximum(w, 1e-3), rgb)
    # 像素 = 透明度 × 主体色 + (1 − 透明度) × 底色，反过来解出透明度
    span = subject - bg
    alpha_edge = np.clip(((rgb - bg) * span).sum(axis=2) / np.maximum((span**2).sum(axis=2), 1.0), 0.0, 1.0)
    alpha = np.where(near, 0.0, np.where(edge, alpha_edge, 1.0))
    out_rgb = np.where((edge & known)[..., None], subject, rgb)
    out = np.dstack([out_rgb, alpha * 255.0])
    return Image.fromarray(np.clip(out, 0, 255).astype(np.uint8), "RGBA")


def bleed(im):
    """给全透明的像素填上旁边的颜色。不然缩放、旋转时边上会出一圈黑边或白边"""
    import numpy as np
    from PIL import Image, ImageFilter

    a = np.asarray(im).astype(np.float32)
    alpha = a[..., 3] / 255.0
    pre = Image.fromarray((a[..., :3] * alpha[..., None]).astype(np.uint8), "RGB").filter(ImageFilter.GaussianBlur(6))
    weight = Image.fromarray((alpha * 255).astype(np.uint8), "L").filter(ImageFilter.GaussianBlur(6))
    w = np.asarray(weight).astype(np.float32)[..., None] / 255.0
    spread = np.clip(np.asarray(pre).astype(np.float32) / np.maximum(w, 1e-3), 0, 255)
    rgb = np.where(alpha[..., None] <= 0.0, spread, a[..., :3])
    return Image.fromarray(np.dstack([rgb, a[..., 3]]).astype(np.uint8), "RGBA")


def subject_height(image_path: Path) -> int:
    """一张裁好的图里，主体从最高的地方到画布底边有多高"""
    from PIL import Image

    im = Image.open(image_path).convert("RGBA")
    box = im.getchannel("A").point(lambda v: 255 if v > 24 else 0).getbbox()
    return im.height - box[1] if box else im.height


def cut_one(raw: Path, asset: Asset):
    from PIL import Image, ImageFilter

    im = to_rgba(raw)
    alpha = im.getchannel("A")
    # 找主体的范围：先去掉零星的杂点，免得一个脏点把范围撑大
    solid = alpha.point(lambda v: 255 if v > 24 else 0).filter(ImageFilter.MedianFilter(5))
    box = solid.getbbox()
    if box is None:
        raise RuntimeError("整张图是空的")
    im = im.crop(box)
    width, height = asset.size
    touches = box[0] <= 1 or box[1] <= 1 or box[2] >= alpha.width - 1 or box[3] >= alpha.height - 1
    if asset.anchor == "fill":
        # 地块：要和游戏里的格子严丝合缝，所以直接拉到正好铺满画布（长宽比差一点没关系）
        if abs(im.width / im.height / (width / height) - 1) > 0.2:
            print(f"    注意：{asset.id} 画出来的长宽比是 {im.width / im.height:.2f}，要的是 {width / height:.2f}，拉伸得有点多")
        small = im.convert("RGBa").resize((width, height), Image.LANCZOS).convert("RGBA")
        return bleed(small), touches
    margin = 3
    room_w = (width - 2 * margin) * (asset.fill if asset.anchor == "center" else 1.0)
    room_h = (height - 2 * margin) * asset.fill
    if asset.grow and asset.refs:
        ref = picked_image(asset.refs[0])
        if ref is not None:
            room_h = min(room_h, (subject_height(ref) - margin) * asset.grow)
    scale = min(room_w / im.width, room_h / im.height)
    new = (max(1, round(im.width * scale)), max(1, round(im.height * scale)))
    # 先乘上透明度再缩，颜色才不会被透明像素带脏
    small = im.convert("RGBa").resize(new, Image.LANCZOS).convert("RGBA")
    canvas = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    x = (width - new[0]) // 2
    y = height - margin - new[1] if asset.anchor == "bottom" else (height - new[1]) // 2
    canvas.paste(small, (x, y))
    return bleed(canvas), touches


def cmd_cut(args: argparse.Namespace) -> None:
    assets = select(args.names, args.group) if (args.names or args.group) else list(ASSETS.values())
    done = 0
    for asset in assets:
        for n in candidates(RAW, asset.id):
            out = CUT / asset.id / f"{n}.png"
            raw = RAW / asset.id / f"{n}.png"
            if out.exists() and out.stat().st_mtime >= raw.stat().st_mtime and not args.force:
                continue
            try:
                image, touches = cut_one(raw, asset)
            except Exception as e:
                print(f"  跳过 {asset.id} #{n}：{e}")
                continue
            out.parent.mkdir(parents=True, exist_ok=True)
            image.save(out, optimize=True)
            done += 1
            print(f"  裁好 {asset.id} #{n}" + ("（注意：主体顶到了画面边，可能被切掉一块）" if touches else ""))
    print(f"裁了 {done} 张")


# ---------------------------------------------------------------- 挑图


def cmd_pick(args: argparse.Namespace) -> None:
    asset = select([args.name], None)[0]
    src = CUT / asset.id / f"{args.n}.png"
    if not src.exists():
        raise SystemExit(f"没有这张：{src.relative_to(ROOT)}")
    picks = load_picks()
    picks[asset.id] = args.n
    PICKS.write_text(json.dumps(picks, ensure_ascii=False, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    dst = FINAL / (asset.id + ".png")
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, dst)
    print(f"{asset.id} 选了第 {args.n} 张 → {dst.relative_to(ROOT)}")
    write_sizes()


def write_sizes() -> None:
    """把每张成品里主体有多高记进客户端的一个小表里：星星、气泡要摆在植物头顶上，得知道它多高"""
    lines = [
        "// 每张图里主体占画布多高（0 到 1，从底边量）。tools/art/art.py pick 的时候自动生成，不要手改。",
        "",
        "export const ART_HEIGHTS: Record<string, number> = {",
    ]
    for png in sorted(FINAL.rglob("*.png")):
        name = png.relative_to(FINAL).as_posix()[:-4]
        from PIL import Image

        lines.append(f"    '{name}': {subject_height(png) / Image.open(png).height:.3f},")
    lines.append("};")
    out = ROOT / "client" / "assets" / "scripts" / "art" / "ArtHeights.ts"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("\n".join(lines) + "\n", encoding="utf-8")


def cmd_anchor(args: argparse.Namespace) -> None:
    asset = select([args.name], None)[0]
    src = picked_image(asset.id)
    if src is None:
        raise SystemExit(f"{asset.id} 还没有图")
    shutil.copyfile(src, ANCHOR)
    print(f"定稿样张 = {src.relative_to(ROOT)}；以后出图都会带上它当画风参考")


def cmd_list(args: argparse.Namespace) -> None:
    picks = load_picks()
    for asset in ASSETS.values():
        have = candidates(CUT, asset.id)
        state = f"选了 #{picks[asset.id]}" if asset.id in picks else (f"{len(have)} 个候选" if have else "还没出")
        print(f"{asset.id:34} {asset.size[0]}x{asset.size[1]}  {','.join(asset.groups):22} {state}")
    print(f"一共 {len(ASSETS)} 张")


PAGE_HEAD = """<!doctype html>
<meta charset="utf-8">
<title>美术素材候选</title>
<style>
  body { font: 15px/1.5 -apple-system, "PingFang SC", sans-serif; margin: 24px; background: #f4efe6; color: #4a3b2a; }
  h1 { font-size: 22px; } h2 { font-size: 17px; margin: 28px 0 8px; }
  .row { display: flex; flex-wrap: wrap; gap: 14px; }
  .cand { background: #fff; border-radius: 12px; padding: 10px; box-shadow: 0 1px 3px #0002; }
  .cand.picked { outline: 3px solid #f08a5d; }
  .cand b { display: block; margin-bottom: 6px; }
  .views { display: flex; gap: 6px; align-items: flex-end; }
  .views div { border-radius: 8px; display: flex; align-items: flex-end; justify-content: center; }
  .cream { background: #fff6e5; } .grass { background: #7cc474; } .dark { background: #3b3550; }
  .tile { position: relative; background: #7cc474; padding: 10px 10px 4px; }
  .tile svg { position: absolute; left: 50%; bottom: 6px; transform: translateX(-50%); }
  .tile img { position: relative; }
  code { background: #fff; padding: 1px 6px; border-radius: 6px; }
  p.note { color: #7a6a55; max-width: 60em; }
</style>
<h1>美术素材候选</h1>
<p class="note">每个候选放在三种底色上看边缘干不干净；最右边是按游戏里的大小摆在地块上的样子。
橙色框是现在选定的那张。想换就告诉我编号，或者自己跑 <code>python3 tools/art/art.py pick 素材名 编号</code>。</p>
"""


def cmd_page(args: argparse.Namespace) -> None:
    picks = load_picks()
    parts = [PAGE_HEAD]
    shown = 0
    for asset in ASSETS.values():
        have = candidates(CUT, asset.id)
        if not have:
            continue
        w, h = asset.size
        parts.append(f"<h2>{asset.id} <small>（成品 {w}×{h}）</small></h2><div class='row'>")
        for n in have:
            src = f"cut/{asset.id}/{n}.png"
            picked = " picked" if picks.get(asset.id) == n else ""
            views = "".join(f"<div class='{bg}'><img src='{src}' width='{w}' height='{h}'></div>" for bg in ("cream", "grass", "dark"))
            small = ""
            if asset.anchor == "bottom" and asset.id.startswith("flowers/"):
                # 游戏里地块宽 90、高 48，植物的图显示多高写在素材的 show 里；这里放大 1.5 倍看
                tw, th, ph = 135, 72, round(asset.show * 1.5)
                pw = round(ph * w / h)
                small = (
                    f"<div class='tile' style='width:{max(tw, pw) + 20}px;height:{max(ph, 100) + 30}px'>"
                    f"<svg width='{tw}' height='{th + 14}' viewBox='0 0 90 58'>"
                    "<polygon points='4,24 45,46 45,56 4,34' fill='#8f7050'/><polygon points='86,24 45,46 45,56 86,34' fill='#775c40'/>"
                    "<polygon points='4,24 45,2 86,24 45,46' fill='#c69c6d' stroke='#9e7d57' stroke-width='2'/></svg>"
                    f"<img src='{src}' width='{pw}' height='{ph}' style='margin-bottom:{round(th * 0.42)}px'></div>"
                )
            parts.append(f"<div class='cand{picked}'><b>#{n}</b><div class='views'>{views}{small}</div></div>")
            shown += 1
        parts.append("</div>")
    out = ART / "index.html"
    ART.mkdir(parents=True, exist_ok=True)
    out.write_text("\n".join(parts), encoding="utf-8")
    print(f"挑图页：{out.relative_to(ROOT)}（{shown} 个候选），用浏览器打开")


def main() -> None:
    parser = argparse.ArgumentParser(description="美术素材流水线")
    sub = parser.add_subparsers(dest="cmd", required=True)

    p = sub.add_parser("list", help="看素材清单")
    p.set_defaults(run=cmd_list)

    p = sub.add_parser("gen", help="让模型出图")
    p.add_argument("names", nargs="*", help="素材名，比如 daisy_white_ripe")
    p.add_argument("--group", help="一次出一批：shared（幼苗、水滴、地块、按钮图标）、vase1 / vase2 / vase3（各 9 朵花）、ripe、icons、vases")
    p.add_argument("-n", type=int, default=3, help="每张出几个候选（默认 3）")
    p.add_argument("-j", "--jobs", type=int, default=3, help="同时发几个请求（默认 3）")
    p.add_argument("--model", default=os.environ.get("ART_MODEL", DEFAULT_MODEL))
    p.add_argument("--size", default="1K", help="出图大小：1K、2K、4K（默认 1K，够用也最便宜）")
    p.add_argument("--background", default="transparent", choices=["transparent", "opaque", "auto"], help="透明底（默认）；模型不支持时用 opaque，出纯色底再抠")
    p.add_argument("--no-anchor", action="store_true", help="这次不带定稿样张")
    p.add_argument("--dry", action="store_true", help="只打印提示词，不发请求、不花钱")
    p.set_defaults(run=cmd_gen)

    p = sub.add_parser("jobs", help="写出题单 art/jobs.md，交给别的画图工具照着画")
    p.add_argument("names", nargs="*")
    p.add_argument("--group")
    p.add_argument("-n", type=int, default=2, help="每张画几个候选（默认 2）")
    p.add_argument("--no-anchor", action="store_true", help="不带定稿样张")
    p.add_argument("--missing", action="store_true", help="只写还一张图都没有的素材")
    p.add_argument("--split", type=int, default=0, help="一张出题单最多几张图；给了就写成 art/jobs/<name>-01.md、-02.md……")
    p.add_argument("--name", default="jobs", help="分开写的时候，出题单文件名的前半截")
    p.set_defaults(run=cmd_jobs)

    p = sub.add_parser("cut", help="裁掉空白、缩到成品大小")
    p.add_argument("names", nargs="*")
    p.add_argument("--group")
    p.add_argument("--force", action="store_true", help="已经裁过的也重裁")
    p.set_defaults(run=cmd_cut)

    p = sub.add_parser("page", help="生成挑图页 art/index.html")
    p.set_defaults(run=cmd_page)

    p = sub.add_parser("pick", help="选定一张，放进客户端")
    p.add_argument("name")
    p.add_argument("n", type=int)
    p.set_defaults(run=cmd_pick)

    p = sub.add_parser("anchor", help="把一张选定的图当定稿样张")
    p.add_argument("name")
    p.set_defaults(run=cmd_anchor)

    args = parser.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
