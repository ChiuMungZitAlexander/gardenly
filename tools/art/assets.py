# 美术素材清单：画风写在最上面，下面是每一张图要画什么、出多大。
# 改画风只改 STYLE 这几段；加新花只在 SPECIES / COLOURS 里加一行。
#
# 素材的名字就是它在客户端里的位置：
#   flowers/daisy_white_ripe  →  client/assets/resources/art/flowers/daisy_white_ripe.png
#
# 提示词用英文写（图片模型对英文最稳），都是自己描述的画风，不引用任何别的游戏或画师。

import os
from dataclasses import dataclass, field
from typing import Dict, List, Optional, Tuple

# 两套画法，用环境变量 ART_LOOK 选：
#   lush（默认）  饱满的一大丛，十来朵花高高低低，手绘质感更足
#   cute          三朵大花，圆润简化，像贴纸
LOOK = os.environ.get("ART_LOOK", "lush")

# ---------------------------------------------------------------- 画风

STYLE = (
    "Art style: cute stylized 2D game art for a cozy casual mobile gardening game, with a soft hand-painted look. "
    "Big, simple, rounded, chubby shapes and exaggerated proportions: large flower heads, plump petals, plump leaves, very few details, "
    "like a toy or a sticker, so it stays clear when shown only 100 pixels tall. "
    "Bright, fresh, cheerful pastel colours: sweet candy tones for the petals and lively spring green for the leaves, never dull, olive or greyish. "
    "Soft smooth shading with gentle gradients and a few glossy white highlights, light from the upper left. "
    "A clean, even, medium-weight outline in a darker shade of each local colour, never black. "
    "Not a botanical illustration, not realistic, no fine texture, no thin wispy lines, no photo realism, no 3D render look, no pixel art."
)

STYLE_LUSH = (
    "Art style: lush hand-painted 2D game art for a cozy, dreamy gardening game. "
    "Rich but soft painterly rendering with gentle visible brushwork; petals and leaves slightly simplified and rounded, never photographic. "
    "Fresh spring-green foliage with lighter yellow-green tips, no heavy dark-green or black shadows. "
    "Soft pastel light from the upper left with a faint warm glow on the upper edges, gentle cool shadows inside the clump. "
    "A thin soft outline in a darker shade of each local colour, never black. "
    "Clear silhouette that still reads when shown only 100 pixels tall. "
    "Not a botanical illustration, no photo realism, no 3D render look, no pixel art."
)

# 按钮图标、水滴这些小东西：和花同一种手绘感，但形状更简单，缩到很小也认得出
STYLE_ICON = (
    "Art style: soft hand-painted 2D game icon for a cozy, dreamy gardening game. "
    "Chunky, rounded, friendly shapes with very few details, so it still reads when shown only 48 pixels wide. "
    "Rich but soft painterly shading with gentle visible brushwork, pastel light from the upper left, one or two glossy white highlights. "
    "A thin soft outline in a darker shade of each local colour, never black. "
    "No photo realism, no 3D render look, no pixel art, no flat vector look."
)

# 地块：一块厚厚的、圆角的土
STYLE_TILE = (
    "Art style: soft hand-painted 2D game art for a cozy, dreamy gardening game. "
    "Rounded, friendly shapes; rich but soft painterly shading with gentle visible brushwork; warm, clean earth colours, never muddy or grey. "
    "Pastel light from the upper left, a faint warm highlight along the upper edges. "
    "A thin soft outline in a darker shade of the local colour, never black. "
    "No photo realism, no 3D render look, no pixel art."
)

RULES = (
    "One single subject, centred, completely inside the frame with a small empty margin all around. "
    "Transparent background. "
    "No ground, no soil, no pot, no cast shadow, no scenery, no frame, no border, no text, no letters, no watermark."
)

# 不是植物的东西（图标、地块）用这一条：没有「不要土」那句
RULES_OBJECT = (
    "One single subject, centred, completely inside the frame with a small empty margin all around. "
    "Transparent background. "
    "No cast shadow, no scenery, no frame, no border, no badge, no circle behind it, no text, no letters, no numbers, no watermark."
)

# 地里的植物：稍微俯视，和斜 45 度的地块对得上；从底边中间一个点长出来
PLANT_VIEW = (
    "Viewed from the front and slightly from above (about 30 degrees), like an object standing on an isometric game tile. "
    "The whole plant grows out of one point at the bottom centre of the image. It is a tidy upright clump, a little taller than it is wide; leaves stay close to the plant, nothing spreads wide."
)

PLANT_VIEW_LUSH = (
    "Viewed from the front and slightly from above (about 30 degrees), like an object standing on an isometric game tile. "
    "The clump is a full rounded dome, about as wide as it is tall, growing out of one point at the bottom centre of the image; "
    "the lowest leaves fan out just above the bottom edge and nothing spreads wider than the dome."
)

# 幼苗：所有的花没成熟的时候都是它
SEEDLING_VIEW = (
    "Viewed from the front and slightly from above (about 30 degrees), like an object standing on an isometric game tile. "
    "The whole plant grows out of one point at the bottom centre of the image; it is small, low and tidy, about as wide as it is tall."
)

ICON_VIEW = "Viewed straight from the front, like an inventory icon."

TILE_VIEW = (
    "Classic 2:1 isometric game view, seen from above at an angle: the top face is a diamond about twice as wide as it is tall, "
    "with its four corners pointing left, right, up and down. The slab is perfectly symmetrical left to right and fills the width of the image."
)

VASE_VIEW = (
    "Viewed from the front and very slightly from above, so the opening shows as a thin ellipse. "
    "The vase is empty: no flowers, no water visible. It stands upright, symmetrical."
)

# 有了「定稿样张」之后，每次都把它当参考图带上，后面的图才会是同一个画风
STYLE_REF_NOTE = (
    "The attached reference image shows the exact art style to match: same line weight, same shading, "
    "same level of detail and same colour softness. Do not copy its subject; draw the subject described below."
)

# ---------------------------------------------------------------- 素材的样子


@dataclass
class Asset:
    """一张要画的图"""

    id: str
    """素材名，也是成品在 client/assets/resources/art/ 下的路径（不带 .png）"""
    prompt: str
    """这张图画什么（不含画风，画风会自动加在前面）"""
    size: Tuple[int, int] = (192, 256)
    """成品画布的宽和高，像素"""
    anchor: str = "bottom"
    """主体贴着画布哪里：bottom 底边居中（植物、花瓶），center 正中（图标），fill 拉到正好铺满画布（地块）"""
    fill: float = 1.0
    """主体占画布的比例（1 = 撑满）"""
    grow: float = 0.0
    """给了就不看 fill：主体的高 = 参考图（开好的那张）里主体的高 × grow。花苞、小苗比开好的矮，就靠它"""
    aspect: str = "3:4"
    """让模型出图的长宽比"""
    show: int = 96
    """地里的植物在游戏里显示多高（像素）。挑图页按它在地块上摆一个小样"""
    view: str = PLANT_VIEW
    style: str = ""
    """画风那一段。不写就用整套画法的（STYLE_LUSH 或 STYLE）"""
    rules: str = RULES
    """「只画一个主体、透明底、不要什么」那一段"""
    use_anchor: bool = True
    """要不要带上定稿样张当画风参考。样张是一丛花，图标和地块带上它反而容易画歪"""
    refs: List[str] = field(default_factory=list)
    """参考图：别的素材名（用它已经选定的那张）。比如花苞参考开好的花"""
    ref_note: str = ""
    """参考图是干什么用的，写给模型看"""
    groups: List[str] = field(default_factory=list)
    """属于哪几批，方便一次生成一批：pilot、flowers、vases……"""


# ---------------------------------------------------------------- 花

# 每种花开好的样子。{petal} {accent} {center} 由颜色表填
SPECIES: Dict[str, Dict[str, str]] = {
    "daisy": {
        "name": "daisy",
        "ripe": "a compact clump of daisies: three big round open blooms, each a ring of about twelve plump rounded {petal} petals around a big button-like {center} centre, on short sturdy stems above a tidy tuft of a few plump spoon-shaped leaves",
        "icon": "one big open daisy bloom, a ring of about twelve plump rounded {petal} petals around a big button-like {center} centre",
        "young": "a low tuft of small spoon-shaped green daisy leaves with a few short thin stems",
    },
    "pansy": {
        "name": "pansy",
        "ripe": "a compact clump of pansies: three big flat round-faced blooms with five overlapping plump {petal} petals, a {accent} blotch in the middle around a tiny yellow eye, over a tidy mound of a few plump scalloped leaves",
        "icon": "one flat round-faced pansy bloom with five overlapping {petal} petals and a {accent} blotch in the middle around a tiny yellow eye",
        "young": "a low mound of small scalloped green pansy leaves",
    },
    "sunflower": {
        "name": "sunflower",
        "ripe": "three sunflowers standing close together on thick stems of different heights: big round blooms with a ring of plump pointed {petal} petals around a large {center} seed disc, with a few big heart-shaped leaves",
        "icon": "one big round sunflower bloom with pointed {petal} petals around a large {center} seed disc",
        "young": "three sturdy young sunflower stems of different heights with big heart-shaped green leaves",
    },
    "tulip": {
        "name": "tulip",
        "ripe": "a tight bunch of three tulips of slightly different heights: big smooth egg-shaped cup blooms in {petal} with a {accent} sheen, on short sturdy stems with a few long broad plump leaves",
        "icon": "one smooth egg-shaped tulip cup bloom in {petal} with a {accent} sheen",
        "young": "a tight bunch of long broad blue-green tulip leaves standing upright",
    },
    "cosmos": {
        "name": "cosmos",
        "ripe": "a compact clump of cosmos flowers: three big open blooms with eight broad plump {petal} petals around a small {center} centre, on slim stems over a soft rounded tuft of simplified feathery foliage",
        "icon": "one open cosmos bloom with eight broad {petal} petals around a small {center} centre",
        "young": "an airy clump of thin stems with feathery fine green cosmos foliage",
    },
    "lavender": {
        "name": "lavender",
        "ripe": "a compact rounded tuft of lavender: five plump upright flower spikes made of chunky {petal} bead-like buds, {accent} towards the tips, over a tidy mound of short narrow leaves",
        "icon": "three slender lavender flower spikes of tiny {petal} buds, {accent} towards the tips, tied loosely together",
        "young": "a rounded mound of narrow grey-green lavender leaves",
    },
    "hydrangea": {
        "name": "hydrangea",
        "ripe": "a compact hydrangea shrub: three big round pom-pom flower heads made of chunky simplified four-petal {petal} florets with touches of {accent}, sitting on a few big broad plump leaves",
        "icon": "one big round pom-pom hydrangea flower head made of many tiny four-petal {petal} florets with touches of {accent}",
        "young": "a small rounded shrub of broad toothed green hydrangea leaves",
    },
    "lily": {
        "name": "lily",
        "ripe": "three lilies standing close together on sturdy stems: big trumpet-shaped star blooms with six plump curved pointed {petal} petals, a {accent} blush towards the throat, a few stamens with {center} tips, and a few long glossy leaves",
        "icon": "one large trumpet-shaped lily bloom with six curved pointed {petal} petals, a {accent} blush towards the throat and long stamens with {center} tips",
        "young": "a cluster of upright stems with narrow glossy green lily leaves",
    },
    "peony": {
        "name": "peony",
        "ripe": "a compact peony bush: three big fluffy ball-shaped blooms with layered plump ruffled {petal} petals, {accent} in the folds, a hint of {center} stamens, over a few big rounded divided leaves",
        "icon": "one big fluffy rounded peony bloom with many ruffled layered {petal} petals, {accent} in the folds and a hint of {center} stamens",
        "young": "a small rounded bush of deep green divided peony leaves on reddish stems",
    },
}

# 每朵花的颜色：花瓣、点缀、花心。id 是「花_颜色」，和 content/flowers/ 里的文件名一样
COLOURS: Dict[str, Tuple[str, str, str]] = {
    "daisy_white": ("pure white", "", "warm golden-yellow"),
    "daisy_pink": ("soft pink", "", "warm golden-yellow"),
    "daisy_yellow": ("lemon yellow", "", "orange"),
    "pansy_purple": ("violet purple", "golden-yellow", ""),
    "pansy_yellow": ("sunny yellow", "deep purple", ""),
    "pansy_blue": ("cornflower blue", "white", ""),
    "sunflower_gold": ("golden yellow", "", "chocolate brown"),
    "sunflower_orange": ("bright orange", "", "dark brown"),
    "sunflower_red": ("russet red with orange tips", "", "very dark brown"),
    "tulip_red": ("coral red", "light pink", ""),
    "tulip_yellow": ("buttery yellow", "pale cream", ""),
    "tulip_purple": ("soft purple", "lilac", ""),
    "cosmos_pink": ("candy pink", "", "yellow"),
    "cosmos_white": ("white with a faint lilac tint", "", "yellow"),
    "cosmos_orange": ("tangerine orange", "", "rust orange"),
    "lavender_purple": ("lavender purple", "deeper violet", ""),
    "lavender_blue": ("periwinkle blue", "deeper blue", ""),
    "lavender_white": ("creamy white", "pale lilac", ""),
    "hydrangea_blue": ("sky blue", "lilac", ""),
    "hydrangea_pink": ("rose pink", "pale pink", ""),
    "hydrangea_purple": ("soft purple", "lilac pink", ""),
    "lily_white": ("white", "soft pink", "orange"),
    "lily_pink": ("rose pink", "pale pink", "golden orange"),
    "lily_orange": ("warm orange", "peach", "dark rust"),
    "peony_pink": ("rose pink", "pale pink", "golden"),
    "peony_red": ("crimson red", "pink", "golden"),
    "peony_white": ("creamy white", "blush pink", "golden"),
}

# 试点先画这三朵：三种完全不同的花形（一圈花瓣、杯形、绣球），颜色也拉开
PILOT_FLOWERS = ["daisy_white", "tulip_red", "hydrangea_blue"]


def _fill_colours(text: str, flower_id: str) -> str:
    petal, accent, center = COLOURS[flower_id]
    out = text.replace("{petal}", petal)
    # 没有点缀色 / 花心色的，把那半句去掉的最省事的办法：换成花瓣色的近义说法
    out = out.replace("{accent}", accent or "slightly lighter")
    out = out.replace("{center}", center or "yellow")
    return out


# 花按花瓶分三批：一个花瓶用得到的 9 朵花一起画
VASE_SPECIES = {
    "vase1": ["daisy", "pansy", "sunflower"],
    "vase2": ["tulip", "cosmos", "lavender"],
    "vase3": ["hydrangea", "lily", "peony"],
}


def _flower_assets() -> List[Asset]:
    out: List[Asset] = []
    lush = LOOK == "lush"
    for flower_id in COLOURS:
        species = flower_id.rsplit("_", 1)[0]
        s = SPECIES[species]
        batch = next(name for name, members in VASE_SPECIES.items() if species in members)
        groups = ["flowers", batch] + (["pilot"] if flower_id in PILOT_FLOWERS else [])
        ripe = f"flowers/{flower_id}_ripe"
        if lush:
            # 饱满的一大丛：花头照图标那句描述，叶子照小苗那句描述。一丛差不多是圆的，所以画布是方的
            ripe_prompt = (
                "A garden plant in full bloom: a lush, full, dome-shaped clump of " + s["name"] + " flowers with about a dozen blooms "
                "at slightly different heights and angles, some overlapping, and a few small closed buds among them. "
                "Each bloom looks like this: " + _fill_colours(s["icon"], flower_id) + ". "
                "Underneath: " + s["young"] + ", fuller and wider."
            )
            out.append(Asset(id=ripe, prompt=ripe_prompt, size=(256, 256), aspect="1:1", show=84, view=PLANT_VIEW_LUSH, groups=groups + ["ripe"]))
        else:
            ripe_prompt = "A garden plant in full bloom: " + _fill_colours(s["ripe"], flower_id) + "."
            out.append(Asset(id=ripe, prompt=ripe_prompt, view=PLANT_VIEW, groups=groups + ["ripe"]))
        out.append(
            Asset(
                id=f"flowers/{flower_id}",
                prompt="A single cut flower for an inventory icon: " + _fill_colours(s["icon"], flower_id)
                + ", facing the viewer, on a short green stem with one small leaf, tilted slightly to the right.",
                size=(192, 192),
                anchor="center",
                aspect="1:1",
                view=ICON_VIEW,
                # 三朵大花那套画法里，图标照着开好的那丛画；饱满那套各画各的，这样一张出题单里能一起画
                refs=[] if lush else [ripe],
                ref_note="" if lush else "The reference image is the garden plant this flower comes from: use the same bloom shape and the same colours.",
                groups=groups + ["icons"],
            )
        )
    # 幼苗：种下以后、成熟以前，所有的花都是这一张
    out.append(
        Asset(
            id="flowers/seedling",
            prompt=(
                "A young garden seedling, not flowering yet: a small low tuft of six to eight fresh spring-green leaves of different sizes on short stems, "
                "the two biggest leaves arching outwards to the left and right, the smaller ones upright in the middle, with one tiny closed pale-green bud at the top. "
                "It looks healthy, plump and cute. No flowers, no colour other than greens."
            ),
            size=(160, 160),
            aspect="1:1",
            show=46,
            view=SEEDLING_VIEW,
            use_anchor=False,
            groups=["flowers", "shared"],
        )
    )
    return out


# ---------------------------------------------------------------- 地块、水滴、按钮图标


def _icon(asset_id: str, prompt: str, fill: float = 0.92) -> Asset:
    return Asset(
        id=asset_id,
        prompt=prompt,
        size=(128, 128),
        anchor="center",
        fill=fill,
        aspect="1:1",
        view=ICON_VIEW,
        style=STYLE_ICON,
        rules=RULES_OBJECT,
        use_anchor=False,
        groups=["shared", "icons"],
    )


def _scene_assets() -> List[Asset]:
    return [
        # 一块地。浇过水的样子不另画：客户端把同一张图调暗一点
        Asset(
            id="tiles/soil",
            prompt=(
                "One garden plot for a tile-based gardening game: a thick slab of rich, warm, light-brown tilled soil in the shape of a diamond with generously rounded corners. "
                "The top face is soft, loose, slightly bumpy earth with three shallow parallel furrows and three or four tiny rounded pebbles. "
                "The two front side walls are a darker brown, smooth and gently rounded where they meet the top, and their height is about one quarter of the height of the top face. "
                "Nothing grows on it: no plants, no grass, no leaves."
            ),
            size=(180, 120),
            anchor="fill",
            aspect="3:2",
            view=TILE_VIEW,
            style=STYLE_TILE,
            rules=RULES_OBJECT,
            use_anchor=False,
            groups=["shared", "tiles"],
        ),
        # 浮在没浇水的幼苗上面的水滴
        _icon(
            "icons/drop",
            "A single plump water droplet: bright sky blue with a lighter aqua belly, a darker blue rim at the bottom, "
            "one big glossy white highlight on the upper left and a tiny one below it.",
            fill=0.86,
        ),
        # 弹出框里的三个选项：浇水、铲除、加速
        _icon(
            "icons/water",
            "A small round garden watering can in pastel teal-blue with a cream-coloured band, a curved handle on the left and a long spout "
            "with a round sprinkler head pointing to the upper right, three little sky-blue water drops falling from the sprinkler head.",
        ),
        _icon(
            "icons/shovel",
            "A small garden hand trowel, tilted diagonally with the blade pointing to the lower left: a rounded, slightly scooped silver-grey metal blade "
            "with a soft highlight, and a short chunky warm-brown wooden handle with a coral-red grip band. A few crumbs of brown soil on the tip of the blade.",
        ),
        _icon(
            "icons/speedup",
            "A small chunky hourglass with a rounded warm-brown wooden frame and pale aqua-tinted glass bulbs, golden sand running down, "
            "a tiny green two-leaf sprout growing out of the sand in the lower bulb, and two small four-pointed golden sparkles beside the glass.",
        ),
    ]


# ---------------------------------------------------------------- 花瓶

VASES: Dict[str, str] = {
    "clay": "a small rustic terracotta clay flower vase, wider at the top than at the foot, with a simple incised band around the middle, warm orange-brown, matte",
    "celadon": "an elegant celadon porcelain flower vase with a round belly and a narrow neck, pale jade-green glaze with two fine darker rings and soft glossy highlights",
    "glaze": "a round coloured-glass flower vase with a short neck, glossy translucent periwinkle blue with a swirling lilac band and bright highlights",
}


def _vase_assets() -> List[Asset]:
    out: List[Asset] = []
    for vase_id, look in VASES.items():
        out.append(
            Asset(
                id=f"vases/{vase_id}",
                prompt="A flower vase: " + look + ".",
                view=VASE_VIEW,
                style=STYLE_ICON if LOOK == "lush" else "",
                rules=RULES_OBJECT,
                use_anchor=LOOK != "lush",
                groups=["vases"] + (["pilot"] if vase_id == "clay" else []),
            )
        )
    return out


ASSETS: Dict[str, Asset] = {a.id: a for a in _scene_assets() + _flower_assets() + _vase_assets()}


def build_prompt(asset: Asset, with_style_ref: bool) -> str:
    """拼出发给模型的整段提示词。一次只带一种参考图：素材自己的参考图，或者定稿样张"""
    parts = []
    if asset.refs:
        if asset.ref_note:
            parts.append(asset.ref_note)
    elif with_style_ref and asset.use_anchor:
        parts.append(STYLE_REF_NOTE)
    parts += [asset.prompt, asset.view, asset.style or (STYLE_LUSH if LOOK == "lush" else STYLE), asset.rules]
    return "\n\n".join(parts)


def select(names: List[str], group: Optional[str]) -> List[Asset]:
    """按名字或批次挑素材。名字可以只写后半截，比如 daisy_white_ripe"""
    picked: List[Asset] = []
    if group:
        picked += [a for a in ASSETS.values() if group in a.groups]
    for name in names:
        hits = [a for a in ASSETS.values() if a.id == name or a.id.split("/", 1)[-1] == name]
        if not hits:
            raise SystemExit(f"没有这个素材：{name}（用 list 看全部）")
        picked += hits
    seen = set()
    return [a for a in picked if not (a.id in seen or seen.add(a.id))]
