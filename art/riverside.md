# 溪畔花坊

游戏从 `client/assets/resources/art/` 读取成品，不依赖原图、生成工具或网络图片服务。
这批素材用内置 imagegen 生成。所有图集按行从左到右读取，单独导出带透明通道的 PNG。
背景用 JPEG，铺满竖屏，超出的两侧会裁掉。

| 原图 | 客户端资源 | 用途 |
| --- | --- | --- |
| garden | `riverside.jpg` | 花坊、草坪、桥和池塘 |
| beds1、beds2、beds3 | `flowers/<id>_ripe.png` | 每张 3 行 3 列，27 种花丛。按 256×256 画布底部居中，根部对准地块 |
| heads | `flowers/<id>.png`、`vases/<id>.png` | 5 列 6 行，前 27 格为单朵花，最后 3 格为花瓶。花头居中，花瓶底部居中 |
| land | `tiles/`、`flowers/seedling.png`、`flowers/bud.png`、`icons/drop.png` | 前 6 格依次为干土、湿土、三种草地和可开垦的地块。末行是幼苗、花苞、水滴 |
| menu | `icons/` | 五个导航入口、翠鸟头像、金币、花币和设置 |
| frames、logo | `ui/` | 订单纸、头像框、两种铭牌和登录标题 |
| props | `scenery/` | 花田周围的九件摆设，按图片原比例放置 |

花丛和花头的 ID 依次对应 `tools/art/assets.py` 的 `COLOURS` 表。
原有单图清单中的 63 项仍用 `art/picks.json` 标记候选。其他 30 项直接存放在成品目录。
更换贴图时保留对应的 `.meta`。更换花丛或花瓶后，用原有的 `pick` 流程更新高度表，
让点击范围、弹窗位置和瓶口高度保持一致。详见[素材流水线](../tools/art/README.md)。

## 生成提示词

以下路径属于本地工作目录，原始图集不参与客户端打包。

## garden

原图保存到 `art/raw/riverside/garden.png`。

```text
Use case: stylized-concept. Produce ONE high-resolution vertical phone GAME BACKGROUND, 9:16 portrait, edge-to-edge painted scenery. Original concept: 'The kingfisher's flower shop', a hidden riverside garden in an idyllic traditional Jiangnan water town in late spring. Spectacular richly painted premium mobile simulation game art, a lively, sunny, comforting world. Orthographic isometric bird's eye from about 40 degrees above the ground; no horizon, no sky. Detailed yet clear chunky silhouettes, clean gouache brush shapes, dimensional hand-painted highlights and ambient occlusion, fine warm colored linework, luminous backlit foliage in multiple planes, vibrant jade, turquoise, warm honey, pink peach blossom, cool blue-green shadow accents. Not a photograph or render.
CRITICAL layout for gameplay: top 28 percent only: a charming medium-size single flower shop nestled among flowering peach trees, slightly right of center. White stucco walls, upturned jade blue ceramic tile roofs, honey-colored timber doors, a coral fabric awning, small hanging lanterns, stone steps and pots with bright flowers. On the upper left edge, small bamboo fence and blooming cherry tree, a narrow winding path to the shop. At top edge see overlapping blue tile roofs among trees. Keep roof and entrance in upper quarter!
Middle of image: the PLAYFIELD IS EMPTY sunlit light yellow-green lawn. Must be a broad completely open soft area across the full width from 32% to 64% of image height. Only a few scattered tiny petals, subtle painterly grass patches in very close tones, no crops, no tiles, no objects, no path through this region. No visible border to the lawn. Soft dappled tree shadows just at the extreme side edges. Tiny flowers along edges.
Lower third: from 66 percent down a curved shore of light mossy boulders, on lower left a small picturesque arched timber footbridge crossing a sparkling clear celadon and turquoise stream with lily pads, lotus flowers, little orange koi and broken sunlight; tree leaves, sprays of peach blossoms at foreground corners. A couple of stone steps on lower right. Water visible across bottom. Composition purposeful for a premium mobile farming game. Absolutely NO UI, no icons, no words, NO people, no grids, no planting beds, no watermark.
```

## beds1

原图保存到 `art/raw/riverside/beds1.png`。

```text
Use case: stylized-concept. Production game sprite atlas, SQUARE image with PRECISE 3 by 3 evenly spaced grid of NINE separate illustrated game sprites. True transparent background, no grid lines. EACH sprite isolated and centered in its own square cell, entirely within that cell with ample transparent gutters on all sides, no overlap, no cropping. Center points at 1/6, 1/2, 5/6 of width and height.
Each sprite is one dense low mounded clump of flowering plants, seen from 35 degrees above, isometric 3/4 overhead game view. Compact and about as wide as tall. A vivid mass of flowers fills the upper 2/3 of the dome with uneven staggered heights, open centers, foreshortened side flowers, tiny buds. Show 5 to 8 large readable blossoms per bush. Leafy base is a wide low skirt of overlapping glossy leaves, tapering down to a root point bottom center. Deep jade green shaded foliage, lime sunlit leaf tips. Natural lively silhouettes, strong value contrast, petals luminous. No pot, ground, soil or floating petals. Nine sprites the same scale and visual weight.
TOP ROW, left to right: white daisies with round golden centers; pink daisies with golden centers; lemon yellow daisies with orange centers. Each daisy has many narrow rounded petals, small spoon-shaped leaves.
MIDDLE ROW, left to right: velvety violet purple pansies with golden centers; bright yellow pansies with deep purple markings; rich cornflower blue pansies with white centers. Large flat five overlapping petal blooms.
BOTTOM ROW, left to right: sunny golden sunflowers; vivid tangerine-orange sunflowers; scarlet red sunflowers. All sunflowers have BIG dark brown circular centers, chunky pointed petals and big leaves.
Premium hand-painted Asian garden simulation game art. Miniature and charming, saturated jewel colors, rich dimensional shading with fine colored outlines, warm sunlight upper left and gentle blue-green shadow right, delicate rim light on curved edges. Exquisitely polished but chunky shapes for excellent readability at 64px. No lettering or numbers or symbols, no cast shadows, no background elements, no watermark, no frames or bases, no white sticker outline, no labels.
```

## beds2

原图保存到 `art/raw/riverside/beds2.png`。

```text
Use case: stylized-concept. Production game sprite atlas, SQUARE image with PRECISE 3 by 3 evenly spaced grid of NINE separate illustrated game sprites. True transparent background, no grid lines. EACH sprite isolated and centered in its own square cell, entirely within that cell with ample transparent gutters on all sides, no overlap, no cropping. Center points at 1/6, 1/2, 5/6 of width and height.
Each sprite is one dense low mounded clump of flowering plants, seen from 35 degrees above, isometric 3/4 overhead game view. Compact and about as wide as tall. A vivid mass of flowers fills the upper 2/3 of the dome with uneven staggered heights, open centers, foreshortened side flowers, tiny buds. Show 5 to 8 large readable blossoms per bush. Leafy base is a wide low skirt of overlapping glossy leaves, tapering down to a root point bottom center. Deep jade green shaded foliage, lime sunlit leaf tips. Natural lively silhouettes, strong value contrast, petals luminous. No pot, ground, soil or floating petals. Nine sprites the same scale and visual weight.
TOP ROW, left to right: ruby RED tulip clump; bright yellow tulip clump; grape purple tulip clump. Each about 7 beautiful upright egg cup shaped tulip flowers, smooth folded petals with light edges, elegant long broad leaves.
MIDDLE ROW, left to right: pink cosmos flowers; pure white cosmos flowers; tangerine orange cosmos flowers. Eight notched petals around yellow center, delicate stems and fine feathery foliage.
BOTTOM ROW, left to right: violet purple lavender; rich BLUE lavender; ivory WHITE lavender. Each a low dense bush of slender leaves with a fan of many tall upright spikes of bead-like tiny blooms.
Premium hand-painted Asian garden simulation game art. Miniature and charming, saturated jewel colors, rich dimensional shading with fine colored outlines, warm sunlight upper left and gentle blue-green shadow right, delicate rim light on curved edges. Exquisitely polished but chunky shapes for excellent readability at 64px. No lettering or numbers or symbols, no cast shadows, no background elements, no watermark, no frames or bases, no white sticker outline, no labels.
```

## beds3

原图保存到 `art/raw/riverside/beds3.png`。

```text
Use case: stylized-concept. Production game sprite atlas, SQUARE image with PRECISE 3 by 3 evenly spaced grid of NINE separate illustrated game sprites. True transparent background, no grid lines. EACH sprite isolated and centered in its own square cell, entirely within that cell with ample transparent gutters on all sides, no overlap, no cropping. Center points at 1/6, 1/2, 5/6 of width and height.
Each sprite is one dense low mounded clump of flowering plants, seen from 35 degrees above, isometric 3/4 overhead game view. Compact and about as wide as tall. A vivid mass of flowers fills the upper 2/3 of the dome with uneven staggered heights, open centers, foreshortened side flowers, tiny buds. Show 5 to 8 large readable blossoms per bush. Leafy base is a wide low skirt of overlapping glossy leaves, tapering down to a root point bottom center. Deep jade green shaded foliage, lime sunlit leaf tips. Natural lively silhouettes, strong value contrast, petals luminous. No pot, ground, soil or floating petals. Nine sprites the same scale and visual weight.
TOP ROW, left to right: sky BLUE hydrangea bush; rose PINK hydrangea bush; lavender PURPLE hydrangea bush. Each has 5 big round pom-poms composed of tiny four-petalled florets above broad veined leaves.
MIDDLE ROW, left to right: white lilies; intense pink lilies; bright orange lilies. Large open six pointed star-shaped trumpet blooms with visible orange stamens, long slender leaves.
BOTTOM ROW, left to right: pink peony bush; rich crimson RED peony bush; cream WHITE peony bush. Each has 5 giant fluffy ruffled peonies with many layers of silk petals and carved glossy leaves.
Premium hand-painted Asian garden simulation game art. Miniature and charming, saturated jewel colors, rich dimensional shading with fine colored outlines, warm sunlight upper left and gentle blue-green shadow right, delicate rim light on curved edges. Exquisitely polished but chunky shapes for excellent readability at 64px. No lettering or numbers or symbols, no cast shadows, no background elements, no watermark, no frames or bases, no white sticker outline, no labels.
```

## menu

原图保存到 `art/raw/riverside/menu.png`。

```text
Use case: stylized-concept. Production game sprite atlas, SQUARE image with PRECISE 3 by 3 evenly spaced grid of NINE separate illustrated game sprites. True transparent background, no grid lines. EACH sprite isolated and centered in its own square cell, entirely within that cell with ample transparent gutters on all sides, no overlap, no cropping. Center points at 1/6, 1/2, 5/6 of width and height.
Draw nine gorgeous compact icons for a riverside Chinese flower shop game, no surroundings.
TOP LEFT: a little ochre paper seed packet with a picture of a sunflower on front, a green sprout and three seeds. TOP CENTER: closed plump woven rattan garden backpack trimmed in tan leather with green straps and leafy sprouts peeking out of top. TOP RIGHT: exuberant huge blooming pink peony with two little white buds and leaves in a small elegant turquoise round porcelain vase with gold rim.
MIDDLE LEFT: a tiny flower market stall with coral and ivory striped awning and boxes of flowers. MIDDLE CENTER: gold edged emerald book with a large raised golden five-pointed star on the cover, red bookmark. MIDDLE RIGHT: a friendly round blue and orange kingfisher bird with a large dark shiny eye and a tiny white daisy behind its ear, facing right, cute game's mascot portrait, head and chest.
BOTTOM LEFT: a single tilted shiny gold coin with embossed four-petal blossom. BOTTOM CENTER: a single pink jewel shaped like a five-petaled sakura blossom set in a gold coin. BOTTOM RIGHT: a chunky golden bronze settings gear with a small circular hole in center.
Premium hand-painted Asian garden simulation game art. Miniature and charming, saturated jewel colors, rich dimensional shading with fine colored outlines, warm sunlight upper left and gentle blue-green shadow right, delicate rim light on curved edges. Exquisitely polished but chunky shapes for excellent readability at 64px. No lettering or numbers or symbols, no cast shadows, no background elements, no watermark, no frames or bases, no white sticker outline, no labels.
```

## land

原图保存到 `art/raw/riverside/land.png`。

```text
Use case: stylized-concept. Production game sprite atlas, SQUARE image with PRECISE 3 by 3 evenly spaced grid of NINE separate illustrated game sprites. True transparent background, no grid lines. EACH sprite isolated and centered in its own square cell, entirely within that cell with ample transparent gutters on all sides, no overlap, no cropping. Center points at 1/6, 1/2, 5/6 of width and height.
For a garden game. First SIX sprites are perfectly matching ISOMETRIC DIAMOND ground tiles, in a strict 2 to 1 projection as seen from above at 30 degrees, corners pointing up, right, down, left. Tile widths 90% of cell. Diamond top face twice as wide as tall with straight edges, thin darker front sides only 1/10 as thick as the width of tile. Slightly rounded corners. 
TOP LEFT: a diamond plot of rich warm cinnamon brown tilled soil with three gently ridged furrows and a few tiny pebbles. TOP CENTER: similar diamond of moist dark chocolate soil with the same furrows, slightly glossy. TOP RIGHT: a low diamond of fresh apple-green garden lawn with a few tiny grass blades.
MIDDLE LEFT: another low diamond of soft spring-green grass with a few tiny white daisies on one edge. MIDDLE CENTER: another low diamond of yellow-green grass with a tiny tuft of grass on a corner. MIDDLE RIGHT: another low diamond of fresh lawn with a narrow golden rim and tiny yellow wildflower on one edge.
BOTTOM ROW, three object icons: left, a small young seedling with two large fresh green leaves, a tiny leaf at center, very short stem, no soil, no pot. Center, a small cluster of 6 green leaves with a tightly closed pale yellow flower bud on short stem, no soil, no pot. Right, a single plump glossy bright cyan droplet of water with a blue rim and white highlight.
Premium hand-painted Asian garden simulation game art. Miniature and charming, saturated jewel colors, rich dimensional shading with fine colored outlines, warm sunlight upper left and gentle blue-green shadow right, delicate rim light on curved edges. Exquisitely polished but chunky shapes for excellent readability at 64px. No lettering or numbers or symbols, no cast shadows, no background elements, no watermark, no frames or bases, no white sticker outline, no labels.
```

## heads

原图保存到 `art/raw/riverside/heads.png`。

```text
Use case: stylized-concept. Single production sprite sheet on transparent background, 5 columns and 6 rows, PORTRAIT 5:6 aspect ratio. EXACTLY THIRTY evenly spaced isolated inventory icons all of equal size. Each icon centered in its OWN SQUARE cell with transparent margin on all sides, never touching, even regular gutters. NO grid lines. First 27 icons are SINGLE flower heads, facing the viewer, full bloom with beautiful layered chunky petals, no greenery, no stems. Last 3 are small empty flower vases. 
Row 1 left to right: WHITE daisy, PINK daisy, YELLOW daisy, PURPLE pansy, YELLOW pansy.
Row 2: BLUE pansy, GOLD sunflower with dark center, ORANGE sunflower with dark center, RED sunflower with dark center, RED tulip cup.
Row 3: YELLOW tulip cup, PURPLE tulip cup, PINK cosmos with yellow center, WHITE cosmos with yellow center, ORANGE cosmos.
Row 4: PURPLE lavender spikes, BLUE lavender spikes, WHITE lavender spikes, BLUE hydrangea pompom, PINK hydrangea pompom.
Row 5: PURPLE hydrangea pompom, WHITE lily, PINK lily, ORANGE lily, PINK fluffy peony.
Row 6: RED fluffy peony, WHITE fluffy peony, an empty terracotta clay vase with incised band, an empty celadon porcelain vase with jade ring, an empty lavender blue iridescent glass bulb vase with gold neck.
Premium hand-painted Asian garden simulation game art. Miniature and charming, saturated jewel colors, rich dimensional shading with fine colored outlines, warm sunlight upper left and gentle blue-green shadow right, delicate rim light on curved edges. Exquisitely polished but chunky shapes for excellent readability at 64px. No lettering or numbers or symbols, no cast shadows, no background elements, no watermark, no frames or bases, no white sticker outline, no labels.
```

## frames

原图保存到 `art/raw/riverside/frames.png`。

```text
Use case: stylized-concept. Draw a polished, adorable hand painted game interface asset sheet for a Chinese riverside flower shop game. FOUR blank decorative UI components, perfectly face-on, orthographic, on a fully transparent background. Warm ivory parchment, gilded honey edges on rosewood, subtle rich occlusion, jewel-like highlights, light from above left, peach blossoms and tiny jade leaves. Fine gentle colored outlines, like intricate crafted miniatures. NO text, no symbols, no icons, no numbers, no characters, no shadows outside shapes. Each item must be isolated, complete and separate with wide transparent margins. Beautiful and readable at mobile scale.
Square composition with 2 columns, 2 rows, one component centered in each quadrant. 
1 top left: a square blank light cream paper order ticket with softly rounded corners, layered with another sheet behind it, slim golden-brown stitched edging, a tiny red heart-shaped pushpin in top left corner, small peach petal in lower right. Near-white completely clear interior to fill later with content. Minimal decorations restricted to edges. Square.
2 top right: a circular portrait medallion frame of shiny warm gold with a flat pale mint opaque center and two small pink peach blossoms on lower left rim, a few jade leaves and a pair of tiny buds. 
3 bottom left: a very wide short HORIZONTAL blank cream nameplate, like a little carved ivory scroll, 3.2 times wider than tall, honey gold thin rim, symmetrically flared ornate ends, clear empty center.
4 bottom right: another very wide short HORIZONTAL blank nameplate, 3.2 times wider than tall, this one in lacquered deep kingfisher teal with thin shiny gold rim and two little pink blossoms and leaves at one end, large flat empty central space.
FOUR items precisely in their individual quadrants, only one object per quadrant. No words anywhere.
```
## props

原图保存到 `art/raw/riverside/props.png`。

```text
Use case: stylized-concept. A SQUARE 3 by 3 atlas of exactly nine fully SEPARATED decorative environment props with transparent background for a high quality hand painted mobile gardening game. Nine equally sized cells, evenly distributed. Full object visible, one object centered inside each square with 10% empty margins, ample gutters, no touching. No grids, no outlines around cells, no letters, no text, no badge, no interface, no background. Bright sunny spring morning. Orthographic isometric camera looking DOWN at 35 degrees. Premium gouache storybook Chinese water town aesthetic. Soft fine colored linework, round chunky shapes, vivid spring greens, teal shadows, pale honey petal highlights, warm light from upper left. Each vignette has a tiny bit of green tufted grass at its base, no ground planes, no floating bits, no platform.
TOP LEFT: A beautiful rustic flower gardener's potting workbench of honey oak planks, little terracotta pots, a tiny gardening trowel, pink peonies and a large turquoise watering can on the ground beside the table.
TOP CENTER: A chubby sleeping orange and white kitten curled up on a flat sun-warmed rock with two sprigs of grass and tiny daisy at its base.
TOP RIGHT: A low golden wicker basket laden with pink and white peonies, sage and hydrangeas, two tiny pink petals fallen at base.
MIDDLE LEFT: a small Chinese traditional stone lantern with soft yellow light and tiny pink blooms around the base. MIDDLE CENTER: a group of three small rounded grey-beige flat natural stepping stones in a few wisps of lime grass. MIDDLE RIGHT: A rustic miniature section of TWO wooden fence posts connected with two horizontal rails slightly overgrown with pink flowers and green climbing vines, diagonal from lower left to upper right.
BOTTOM LEFT: a patch of mixed light green and lemon-yellow grass blades interspersed with little white daisies. BOTTOM CENTER: a low cluster of little rocks with moss and tiny coral pink blossoms. BOTTOM RIGHT: a small flowering pink azalea bush, round and lush with glossy emerald green leaves.
```

## logo

原图保存到 `art/raw/riverside/logo.png`。

```text
Use case: stylized-concept. A bespoke horizontal Chinese lettering title for a cozy garden sim, painted by hand. Clean cutout on a truly transparent background. Wide landscape image aspect 2.5:1. Center a single row of exactly FOUR simplified Chinese characters "梦幻花园" written in that order, fully readable and correct, absolutely no other words, no English, no extra symbols. Large bold flowing playful Chinese brush script, cream ivory filled characters with warm pale golden bevels, rich dark jade teal outlines, thin gilded honey edging. The four characters take up most of the width, occupying 70% of the canvas height. They are the star. Lightly arched arrangement with pleasing rhythm. Hand-painted embellishment at far left is a cute tiny kingfisher bird with blue wings, orange chest and a little peach blossom behind its ear perched by the first character with a fresh sprig of leaves. A lush pink peony with a bud and green leaves at far right by the last character. A few loose pink petals, fine gold decorative flourish beneath the word. Airy silhouette. Nothing obscures the characters. Refined original dimensional gouache painting, warm highlights from upper left, fine colored edge linework, joyful and bright like a spring morning. No rectangle, no plaque, no ribbon, no scenery, no watermarks. Leave 5% clear margin at all outer edges.
```

