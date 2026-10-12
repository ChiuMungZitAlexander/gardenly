// 花田的格子顺序与存档一致。地面、植株和缺水提示各画一层，前排土块不会截断后排的叶子。

import { EventTouch, Graphics, Label, Node, UITransform, Vec3, tween } from 'cc';
import { drawPlant, lookOf } from '../art/FlowerArt';
import { polygon } from '../art/Pen';
import { TILE_H, TILE_W, TileKind, drawIcon, drawTile } from '../art/SceneArt';
import { ART_HEIGHTS } from '../art/ArtHeights';
import { art } from '../art/Sprites';
import { CELLS, GRID, cellAt, cellPosition, drawOrder } from '../game/Field';
import { Game, PlotView, formatNumber } from '../game/Game';
import { C, box, paint, picture, popIn, setPicture, shape, text } from '../ui/Kit';

const PLANT_SCALE = 1.35;
const DROP_SIZE = 29;
const DROP_Y = 34;
// 地面中心对齐菱形的左右两个角，底部约一成是土层。轻微重叠，缩放时不露缝。
const SOIL_W = TILE_W + 1;
const SOIL_H = TILE_H + 6;
const SOIL_ANCHOR_Y = 0.55;
const LAWNS = ['tiles/meadow', 'tiles/lawn', 'tiles/meadow', 'tiles/daisies', 'tiles/lawn'];

// 所有尺寸都是田地坐标。开花时稍压低花丛，让后排花冠也能看清、点到。
const PLANTS = {
    seedling: { width: 49, height: 49, root: -6 },
    bud: { width: 51, height: 51, root: -9 },
    ripe: { width: 83, height: 72, root: -13 },
};
type Look = keyof typeof PLANTS;

interface PlotNode {
    ground: Node;
    soil: Node;
    body: Node;
    plant: Node;
    drop: Node;
    drawn: string;
    look: Look | null;
    /** 实际花冠顶点，供弹窗和点击共用 */
    top: number;
    x: number;
    y: number;
}

export interface GardenHost {
    /** 存档里的下标；等于已有地数就是下一块要买的地 */
    onPlotTap(index: number): void;
}

/** 田埂外的摆设按屏幕宽度定位，高度随草坪留白变化，和开垦时的田地缩放分开。 */
function decorate(parent: Node, h: number): void {
    const shadows = box(parent, 'shadows');
    const objects = box(parent, 'scenery');
    const place = (name: string, x: number, y: number, w: number) => {
        const frame = art('scenery/' + name);
        if (!frame) {
            return;
        }
        const size = frame.originalSize;
        const height = w * size.height / size.width;
        shape(shadows, 'shadow', x + 4, y + height * 0.1, (pen) => {
            pen.ellipse(0, 0, w * 0.52, w * 0.16);
            pen.fill('#49551a29');
            pen.ellipse(0, 2, w * 0.43, w * 0.12);
            pen.fill('#48561c42');
        });
        picture(objects, name, x, y, frame, w, height, 0);
    };
    const back = h * 0.12;
    const front = -h * 0.15;
    place('steps', 33, back + 76, 76);
    place('grass', -205, back + 35, 57);
    place('bench', -284, back, 146);
    place('stones', -207, back - 17, 75);
    place('azalea', -363, back - 59, 105);
    place('fence', 330, back + 7, 112);
    place('cat', 246, back - 9, 106);
    place('grass', 321, back - 32, 69);
    place('lantern', 313, front + 38, 85);
    place('stones', 267, front + 25, 82);
    place('grass', -273, front + 45, 67);
    place('basket', -237, front + 5, 89);
}

export class GardenView {
    readonly node: Node;
    private field: Node;
    private shadow: Node;
    private roots: Node;
    private zoom = 1;
    private rings = -1;
    private plots: PlotNode[] = [];
    private order = drawOrder();
    private indexOf = new Map<string, number>();
    private priceTag: Node;
    private priceLabel: Label;
    private time = 0;

    constructor(
        parent: Node,
        private game: Game,
        private host: GardenHost,
    ) {
        this.node = box(parent, 'garden');
        decorate(this.node, parent.getComponent(UITransform)!.height);
        this.field = box(this.node, 'field');
        this.shadow = box(this.field, 'field-shadow');
        const terrain = box(this.field, 'terrain');
        this.roots = box(this.field, 'root-shadows');
        const plants = box(this.field, 'plants');
        const drops = box(this.field, 'drops');
        const dropArt = art('icons/drop');
        // 每层内部从后往前画
        for (const i of this.order) {
            const cell = CELLS[i];
            this.indexOf.set(cell.col + ',' + cell.row, i);
            const { x, y } = cellPosition(cell);
            const ground = box(terrain, 'ground' + i, x, y);
            const soil = picture(ground, 'soil', 0, 0, null, SOIL_W, SOIL_H, SOIL_ANCHOR_Y);
            const body = box(plants, 'plot' + i, x, y);
            const plant = picture(body, 'plant', 0, 0, null, 0, 0, 0);
            const drop = box(drops, 'drop' + i, x, y + DROP_Y);
            if (dropArt) {
                picture(drop, 'art', 0, 0, dropArt, DROP_SIZE, DROP_SIZE);
            } else {
                paint(drop, (pen) => drawIcon(pen, 'water', 0, 0, 12));
            }
            drop.active = false;
            this.plots[i] = { ground, soil, body, plant, drop, drawn: '', look: null, top: 0, x, y };
        }

        // 开垦牌保持固定字号，绿加号与开垦提示相符。
        this.priceTag = shape(this.node, 'price', 0, 0, (pen) => {
            pen.roundRect(-54, -22, 108, 39, 19);
            pen.fill('#69402180');
            pen.roundRect(-54, -18, 108, 39, 19);
            pen.fill('#fff6dc');
            pen.stroke('#b1723a', 2.5);
            pen.circle(40, 1, 18);
            pen.fill(C.green);
            pen.stroke('#fffadc', 3);
            drawIcon(pen, 'plus', 40, 1, 10);
            if (!art('icons/coin')) {
                drawIcon(pen, 'coin', -37, 1, 13);
            }
        });
        picture(this.priceTag, 'coin', -37, 1, art('icons/coin'), 31, 31);
        this.priceLabel = text(this.priceTag, '', 0, 2, { size: 23, bold: true, fit: 44 });

        const touch = box(this.field, 'touch', 0, 30, GRID * TILE_W + 30, GRID * TILE_H + 180);
        touch.on(Node.EventType.TOUCH_END, (e: EventTouch) => {
            const ui = e.getUILocation();
            const local = this.field.getComponent(UITransform)!.convertToNodeSpaceAR(new Vec3(ui.x, ui.y, 0));
            const index = this.pick(local.x, local.y);
            if (index >= 0) {
                this.host.onPlotTap(index);
            }
        });
        this.refresh();
    }

    plotPosition(index: number): { x: number; y: number } {
        const p = this.plots[index];
        return p ? { x: p.x * this.zoom, y: p.y * this.zoom } : { x: 0, y: 0 };
    }

    /** 弹窗避开花冠、水滴和地块下沿 */
    plotSpan(index: number): { x: number; top: number; bottom: number } {
        const p = this.plots[index];
        const height = p.drop.active ? DROP_Y + DROP_SIZE / 2 + 3 : Math.max(TILE_H / 2, p.top);
        return { x: p.x * this.zoom, top: (p.y + height) * this.zoom, bottom: (p.y - TILE_H / 2 - 6) * this.zoom };
    }

    /** 只显示到下一块可买的地所在的那一圈 */
    private fitZoom(owned: number): void {
        const rings = ringOf(Math.min(owned, CELLS.length - 1));
        if (rings === this.rings) {
            return;
        }
        const first = this.rings < 0;
        this.rings = rings;
        const side = 2 * (rings + 1);
        paint(this.shadow, (pen) => {
            // 阴影向右下方渐淡，宽度跟随当前已显示的田地。
            const x = side * TILE_W / 2;
            const y = side * TILE_H / 2;
            for (const spread of [12, 8, 4, 0]) {
                const w = x + spread;
                const h = y + spread * 0.55;
                polygon(pen, [3 - w, -7, 3, h - 7, w + 3, -7, 3, -h - 7]);
                pen.fill('#55361319');
            }
        });
        this.zoom = Math.min(2, GRID / (side + 0.4));
        const scale = new Vec3(this.zoom, this.zoom, 1);
        if (first) {
            this.field.setScale(scale);
        } else {
            tween(this.field).to(0.35, { scale }, { easing: 'quadOut' }).start();
        }
        this.plots.forEach((p, i) => {
            p.ground.active = ringOf(i) <= rings;
        });
    }

    pulse(index: number): void {
        const p = this.plots[index];
        popIn(p.look ? p.body : p.ground);
    }

    animate(dt: number): void {
        this.time += dt;
        const bob = Math.sin(this.time * 3) * 2.5;
        for (const p of this.plots) {
            if (p.drop.active) {
                p.drop.setPosition(p.x, p.y + DROP_Y + bob, 0);
            }
        }
    }

    refresh(): void {
        const state = this.game.state;
        const owned = state ? state.plots.length : 0;
        const hasNext = !!(state && state.next_plot);
        this.fitZoom(owned);
        let rootsChanged = false;
        for (let i = 0; i < this.plots.length; i++) {
            const p = this.plots[i];
            const before = p.look;
            if (i >= owned) {
                this.draw(p, i === owned && hasNext ? 'next' : 'locked', null);
            } else {
                const v = this.game.plotView(i);
                this.draw(p, v.stage === 'growing' || v.stage === 'ripe' ? 'wet' : 'dry', v);
            }
            rootsChanged = rootsChanged || p.look !== before;
        }
        if (rootsChanged) {
            // 把所有根部阴影合在一次绘制里，避免在每两张花图间切换材质。
            paint(this.roots, (pen) => {
                for (const p of this.plots) {
                    if (p.look) {
                        const ripe = p.look === 'ripe';
                        pen.ellipse(p.x + 1, p.y - 5, ripe ? 32 : 16, ripe ? 12 : 6);
                    }
                }
                pen.fill('#45231655');
            });
        }
        this.priceTag.active = hasNext && owned < this.plots.length;
        if (this.priceTag.active && state && state.next_plot) {
            const { x, y } = this.plotPosition(owned);
            // 向田地外侧移一点，尤其最后一块地不要被前排花朵遮住。
            // 高处要避开相邻的花冠和水滴；地块越密，牌子越往外放。
            const offset = this.rings === 1 ? (y > 0 ? 30 : -17) : (y > 0 ? 49 : -34);
            this.priceTag.setPosition(Math.max(-307, Math.min(307, x)), y + offset, 0);
            this.priceLabel.string = formatNumber(state.next_plot.cost);
        }
    }

    private draw(p: PlotNode, tile: TileKind, v: PlotView | null): void {
        const planted = v && v.stage !== 'empty' ? v : null;
        const look = planted ? lookFor(planted) : null;
        const thirsty = planted?.stage === 'planted';
        const key = planted ? `${tile}:${planted.flowerId}:${look}:${thirsty}` : tile;
        if (p.drawn === key) {
            return;
        }
        p.drawn = key;
        p.look = look;
        p.drop.active = thirsty;
        p.body.active = !!look;
        const lawn = LAWNS[Math.abs(p.x / (TILE_W / 2) + 2 * p.y / (TILE_H / 2)) % LAWNS.length];
        const name = tile === 'locked' ? lawn : tile === 'dry' ? 'tiles/soil' : 'tiles/' + tile;
        const soil = art(name);
        setPicture(p.soil, soil, SOIL_W, SOIL_H);
        if (!soil) {
            paint(p.ground, (pen) => drawTile(pen, tile));
        } else {
            p.ground.getComponent(Graphics)?.clear();
        }
        if (!planted || !look) {
            p.top = 0;
            return;
        }
        const { width, height, root } = PLANTS[look];
        const path = look === 'ripe' ? 'flowers/' + planted.flowerId + '_ripe' : 'flowers/' + look;
        const frame = art(path);
        const ripe = look === 'ripe';
        p.plant.setPosition(0, root, 0);
        setPicture(p.plant, frame, width, height);
        if (frame) {
            p.body.getComponent(Graphics)?.clear();
            p.top = root + height * (ART_HEIGHTS[path] || 1);
        } else {
            paint(p.body, (pen) => drawPlant(pen, planted.flowerId, ripe ? 'ripe' : 'sprout', PLANT_SCALE));
            const shape = lookOf(planted.flowerId);
            p.top = ripe ? (38 * shape.stem + 19.5 * shape.size) * PLANT_SCALE : 22;
        }
    }

    /** 从最上层的提示到花冠、再到地面。椭圆剔除花冠四角的透明区域。 */
    private pick(x: number, y: number): number {
        const owned = this.game.state ? this.game.state.plots.length : 0;
        if (this.priceTag.active) {
            const tag = this.priceTag.position;
            const zoom = this.field.scale.x;
            // 标签是圆头的，四角留给相邻地块。
            const dx = Math.max(0, Math.abs(x * zoom - tag.x - 2) - 37);
            if (Math.hypot(dx, y * zoom - tag.y - 1) <= 21) {
                return owned;
            }
        }
        for (let i = 0; i < owned; i++) {
            const drop = this.plots[i].drop;
            if (drop.active && Math.hypot(x - drop.position.x, y - drop.position.y + 1) <= DROP_SIZE * 0.43) {
                return i;
            }
        }
        const ground = this.groundAt(x, y);
        for (let k = this.order.length - 1; k >= 0; k--) {
            const i = this.order[k];
            const p = this.plots[i];
            if (!p.look) {
                continue;
            }
            const { root, width } = PLANTS[p.look];
            const dx = (x - p.x) / (width * 0.46);
            const dy = (y - p.y - (p.top + root) / 2) / ((p.top - root) / 2);
            // 最高的花瓣可能探到正后方的格子，给后排的地块中心让出点击空间。
            if (dx * dx + dy * dy <= 1) {
                if (ground >= 0 && ground < owned && !this.plots[ground].look && y - p.y >= TILE_H - 1) {
                    return ground;
                }
                return i;
            }
        }
        // 最外一圈厚约 6 像素的土层也可以点。
        return ground < 0 ? this.groundAt(x, y + 6) : ground;
    }

    private groundAt(x: number, y: number): number {
        const cell = cellAt(x, y);
        if (!cell) {
            return -1;
        }
        const index = this.indexOf.get(cell.col + ',' + cell.row);
        return index === undefined || !this.plots[index].ground.active ? -1 : index;
    }
}

function ringOf(index: number): number {
    const mid = (GRID - 1) / 2;
    const cell = CELLS[index];
    return Math.floor(Math.max(Math.abs(cell.col - mid), Math.abs(cell.row - mid)));
}

function lookFor(v: Exclude<PlotView, { stage: 'empty' }>): Look {
    if (v.stage === 'ripe') {
        return 'ripe';
    }
    return v.stage === 'growing' && v.progress >= 0.5 && art('flowers/bud') ? 'bud' : 'seedling';
}
