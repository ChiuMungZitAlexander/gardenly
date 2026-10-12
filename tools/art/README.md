# 美术素材

游戏里的图原来都是用代码画的简单图形（`client/assets/scripts/art/`）。这里是把它们换成正式图片的流水线：
按统一的画风写好每张图的提示词，让画图工具批量出图，裁掉空白、缩到统一大小，挑好的放进客户端。

## 画风

一句话：**柔和的手绘风，饱满的一大丛花，嫩绿的叶子，粉彩的光**。写给模型的原话在 `assets.py` 最上面，要点是：

- 地里开好的花是饱满的一大丛，十来朵花高高低低，差不多是个圆顶（`STYLE_LUSH`）
- 手绘的笔触看得出来，但花瓣和叶子都略微简化、圆润，不是照片
- 叶子是嫩绿带一点黄绿的叶尖，不要发黑的深绿；光从左上来，边上有一点暖光
- 细细的描边，颜色是本色加深，不用黑线
- 图标、水滴、地块用同一种手绘感，但形状更简单（`STYLE_ICON`、`STYLE_TILE`）
- 不要植物图鉴那种写实画法、不要 3D 渲染感、不要像素风

地里的植物都是「稍微俯视」的角度，和斜 45 度的地块对得上，并且从画面底边中间一个点长出来，这样摆到地块上位置才统一。

画风全是自己描述的，提示词里不引用别的游戏、画师或作品，也不拿别人的图当参考图。

## 单图候选清单

名字就是它在客户端里的位置：`flowers/daisy_white_ripe` → `client/assets/resources/art/flowers/daisy_white_ripe.png`。

| 素材 | 数量 | 成品大小 | 说明 |
| --- | --- | --- | --- |
| `flowers/<花_颜色>_ripe` | 27 | 256×256 | 地里开好的一丛 |
| `flowers/<花_颜色>` | 27 | 192×192 | 单朵花的图标：选花、仓库、订单、插花用 |
| `flowers/seedling` | 1 | 160×160 | 幼苗，浇水后生长过半会换成 `flowers/bud` |
| `tiles/soil` | 1 | 180×120 | 干土。浇过水后换成 `tiles/wet` |
| `icons/drop` | 1 | 128×128 | 没浇水的幼苗上面浮着的水滴 |
| `icons/water`、`icons/shovel`、`icons/speedup` | 3 | 128×128 | 点地块弹出来的选项：浇水、铲除、加速 |
| `vases/<花瓶>` | 3 | 192×256 | 空花瓶；花艺是「花瓶 + 三朵花的图标」在客户端里拼起来的 |

一共 63 张。`python3 tools/art/art.py list` 看全部和每张的进度。

另外 30 张是[溪畔花坊](../../art/riverside.md)的场景和界面素材，直接放在客户端资源目录里，包括背景、草地、湿土、花苞、摆设、导航图标和铭牌。它们不在这 63 张的候选清单里。

## 用法

要装 Python 3.9 以上，再 `pip install pillow numpy`（只写出题单的话不用装）。

出图有两条路，后面的裁切、挑图、进客户端是一样的。

### 让本机的 Antigravity 画（现在用的）

```bash
python3 tools/art/art.py jobs --group shared -n 2 --no-anchor      # 写出题单 art/jobs.md：每张图的提示词、长宽比、存到哪
agy -p "按 art/jobs.md 画图"                                        # Antigravity 照着画，图存进 art/raw/
python3 tools/art/art.py cut && python3 tools/art/art.py page       # 裁好，生成挑图页，然后 open art/index.html
python3 tools/art/art.py pick seedling 2                            # 选第 2 张，放进客户端
```

图多的时候分几张出题单，一张一张让它画（一次画太多会超时）：

```bash
python3 tools/art/art.py jobs --group vase1 -n 1 --no-anchor --missing --split 6 --name vase1
agy -p "按 art/jobs/vase1-01.md 画图"      # 然后 -02、-03……
```

`--missing` 是只写还一张图都没有的素材，所以哪张没画成，重跑同一条命令就只补那几张。

Antigravity 会自己读 `.agents/rules/art.md`，里面写了分工和规矩（只往 `art/raw/` 放图、不参考别的游戏）。
它画的图是纯洋红底的，`cut` 的时候会抠掉。

### 走 Gemini 的接口（要花钱）

key 写在仓库根目录的 `.env` 里：`GEMINI_API_KEY=...`（`.env` 不进仓库）。这个 key 所在的项目要在 AI Studio 开通付费，免费额度出不了图。

```bash
python3 tools/art/art.py gen --group shared -n 3   # 每张出 3 个候选
python3 tools/art/art.py gen daisy_white_ripe      # 只出某一张（再跑一次就是再多出几个候选）
python3 tools/art/art.py gen --group vase1 --dry   # 只看提示词，不发请求、不花钱
```

默认用 `gemini-nano-banana-3`，它能直接出透明底的 PNG，不用抠图。1K 一张大约 0.034 美元。
换模型：`--model gemini-nano-banana-2.1`，或者设环境变量 `ART_MODEL`。
模型出不了透明底的时候加 `--background opaque`：让它画在纯洋红底上，`cut` 的时候自动抠掉。

`python3 tools/art/art.py anchor daisy_white_ripe` 把选定的一张当「定稿样张」，之后走接口出花的时候都带上它当画风参考。

### 批次（`--group`）

`shared` 幼苗、水滴、地块、按钮图标；`vase1` / `vase2` / `vase3` 三个花瓶各自用得到的 9 朵花（开好的一丛和图标）；
`ripe` 所有开好的一丛；`icons` 所有图标；`flowers` 所有花；`vases` 花瓶。

### 另一套画法

环境变量 `ART_LOOK=cute` 换成最早试过的那套：三朵大花，圆润简化，像贴纸，画布是 192×256。不设就是饱满的一大丛（`lush`）。

## 目录

```
tools/art/art.py       流水线
tools/art/assets.py    画风和素材清单，改提示词改这里
art/jobs.md、art/jobs/  出题单（不进仓库）
art/raw/               模型给的原图（不进仓库）
art/cut/               裁好缩好的候选（不进仓库）
art/index.html         挑图页（不进仓库）
art/picks.json         每张素材选了第几张
art/style_anchor.png   定稿样张
client/assets/resources/art/   成品，客户端从这里读
client/assets/scripts/art/ArtHeights.ts   每张成品里主体有多高，pick 的时候自动生成（星星、弹出框要摆在植物头顶上）
```

## 裁切做了什么

1. 原图不是透明底的（纯色底），先把底抠掉：边上那一圈「主体和底色混在一起」的像素单独算透明度，不留色边。
2. 找到主体的范围，裁掉四周的空白（零星的脏点不算）。
3. 缩放：植物和花瓶尽量撑满画布，贴着底边居中；图标放正中；四周留 3 像素。地块直接拉到正好铺满画布，这样和游戏里的格子对得上。
4. 给全透明的像素填上旁边的颜色，这样在游戏里缩放时边上不会出一圈黑边。
