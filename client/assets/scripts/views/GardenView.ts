// 花园：64 块地摆成一个大菱形。点地块做事：空地播种，没浇水的浇水，熟了的收获，下一块没买的地开垦。

import { EventTouch, Label, Node, UITransform, Vec3, tween } from 'cc';
import { PlantStage, drawPlant, growingStage, lookOf } from '../art/FlowerArt';
import { TILE_H, TILE_W, TileKind, drawIcon, drawTile } from '../art/SceneArt';
import { CELLS, GRID, cellAt, cellPosition, drawOrder } from '../game/Field';
import { Game, PlotView, formatCountdown, formatNumber } from '../game/Game';
import { C, box, paint, popIn, text } from '../ui/Kit';

/** 地里的植物画多大 */
const PLANT_SCALE = 1.35;

interface PlotNode {
    root: Node;
    /** 地块和植物画在这上面 */
    art: Node;
    /** 植物上方的小标记：要浇水的水滴、成熟的星星、生长进度条 */
    mark: Node;
    /** 现在画的是什么，变了才重画 */
    drawn: string;
    markDrawn: string;
    x: number;
    y: number;
}

export interface GardenHost {
    /** 点了第 i 块地（存档里的下标；i 等于已有地数就是下一块要买的地） */
    onPlotTap(index: number): void;
}

export class GardenView {
    /** 花园的中心。价格牌、气泡、飘字放在这上面，不跟着地一起放大 */
    readonly node: Node;
    /** 所有地块都在这上面。地少的时候整个放大，地多了再缩回去 */
    private field: Node;
    private zoom = 1;
    /** 现在画到第几圈（再往外的地先不画） */
    private rings = -1;
    private plots: PlotNode[] = [];
    private order = drawOrder();
    private indexOf = new Map<string, number>();
    private priceTag: Node;
    private priceLabel: Label;
    private bubble: Node;
    private bubbleLabel: Label;
    private bubblePlot = -1;
    private bubbleUntil = 0;
    private time = 0;

    constructor(
        parent: Node,
        private game: Game,
        private host: GardenHost,
    ) {
        this.node = box(parent, 'garden');
        this.field = box(this.node, 'field');
        CELLS.forEach((cell, i) => this.indexOf.set(cell.col + ',' + cell.row, i));
        // 按从后到前的顺序建，前面的地盖住后面的花
        const nodes: PlotNode[] = [];
        for (const i of this.order) {
            const p = cellPosition(CELLS[i]);
            const root = box(this.field, 'plot' + i, p.x, p.y);
            const art = box(root, 'art');
            const mark = box(root, 'mark');
            nodes[i] = { root, art, mark, drawn: '', markDrawn: '', x: p.x, y: p.y };
        }
        this.plots = nodes;

        // 下一块地的价格牌
        this.priceTag = box(this.node, 'price');
        paint(box(this.priceTag, 'bg'), (pen) => {
            pen.roundRect(-46, -17, 92, 34, 17);
            pen.fill('#4a3728cc');
            drawIcon(pen, 'coin', -30, 0, 11);
        });
        this.priceLabel = text(this.priceTag, '', 10, 1, { size: 22, color: C.white, bold: true, fit: 58 });

        // 点正在长的花时冒出来的小气泡
        this.bubble = box(this.node, 'bubble');
        paint(box(this.bubble, 'bg'), (pen) => {
            pen.roundRect(-110, -22, 220, 44, 22);
            pen.fill('#4a3728e6');
        });
        this.bubbleLabel = text(this.bubble, '', 0, 1, { size: 24, color: C.white, fit: 200 });
        this.bubble.active = false;

        // 整片地上面盖一层透明的，专门接点击
        const touch = box(this.field, 'touch', 0, 40, GRID * TILE_W + 20, GRID * TILE_H + 140);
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

    /** 第 i 块地在 node 里的位置（飘字用），已经算上了放大 */
    plotPosition(index: number): { x: number; y: number } {
        const p = this.plots[index];
        return p ? { x: p.x * this.zoom, y: p.y * this.zoom } : { x: 0, y: 0 };
    }

    /** 地少的时候放大：只画到「下一块要买的地」所在的那一圈，让这一圈正好占满屏幕宽 */
    private fitZoom(owned: number): void {
        const last = Math.min(owned, CELLS.length - 1);
        const rings = ringOf(last);
        if (rings === this.rings) {
            return;
        }
        const first = this.rings < 0;
        this.rings = rings;
        const side = 2 * (rings + 1);
        this.zoom = Math.min(2, GRID / (side + 0.4));
        const scale = new Vec3(this.zoom, this.zoom, 1);
        if (first) {
            this.field.setScale(scale);
        } else {
            tween(this.field).to(0.35, { scale }, { easing: 'quadOut' }).start();
        }
        for (let i = 0; i < this.plots.length; i++) {
            this.plots[i].root.active = ringOf(i) <= rings;
        }
    }

    /** 点一下的反馈：地块弹一下 */
    pulse(index: number): void {
        const p = this.plots[index];
        if (p) {
            popIn(p.art);
        }
    }

    /** 在第 i 块地上方显示它还要长多久 */
    showCountdown(index: number): void {
        this.bubblePlot = index;
        this.bubbleUntil = this.time + 3;
        this.updateBubble();
    }

    /** 每帧调：小标记上下浮动 */
    animate(dt: number): void {
        this.time += dt;
        const bob = Math.sin(this.time * 4) * 3;
        for (const p of this.plots) {
            if (p.markDrawn === 'water' || p.markDrawn === 'ripe') {
                p.mark.setPosition(0, bob, 0);
            }
        }
        if (this.bubble.active && this.time > this.bubbleUntil) {
            this.bubble.active = false;
            this.bubblePlot = -1;
        }
    }

    /** 状态变了、或者每隔一会儿调一次：按最新的状态和时间重画有变化的地 */
    refresh(): void {
        const state = this.game.state;
        const owned = state ? state.plots.length : 0;
        const hasNext = !!(state && state.next_plot);
        this.fitZoom(owned);
        for (let i = 0; i < this.plots.length; i++) {
            const p = this.plots[i];
            if (i > owned || (i === owned && !hasNext)) {
                this.draw(p, 'locked', 'locked', null, null);
                this.drawMark(p, '', 0);
                continue;
            }
            if (i === owned) {
                this.draw(p, 'next', 'next', null, null);
                this.drawMark(p, '', 0);
                continue;
            }
            const v = this.game.plotView(i);
            const stage = stageOf(v);
            const tile: TileKind = v.stage === 'growing' || v.stage === 'ripe' ? 'wet' : 'dry';
            const flowerId = v.stage === 'empty' ? null : v.flowerId;
            this.draw(p, `${tile}:${flowerId}:${stage}`, tile, flowerId, stage);
            if (v.stage === 'planted') {
                this.drawMark(p, 'water', 0);
            } else if (v.stage === 'ripe') {
                this.drawMark(p, 'ripe', plantHeight(v.flowerId, 'ripe'));
            } else if (v.stage === 'growing') {
                this.drawMark(p, 'bar' + Math.round(v.progress * 20), v.progress);
            } else {
                this.drawMark(p, '', 0);
            }
        }
        if (state && state.next_plot && owned < this.plots.length) {
            const p = this.plots[owned];
            this.priceTag.active = true;
            this.priceTag.setPosition(p.x * this.zoom, p.y * this.zoom, 0);
            this.priceLabel.string = formatNumber(state.next_plot.cost);
        } else {
            this.priceTag.active = false;
        }
        this.updateBubble();
    }

    private draw(p: PlotNode, key: string, tile: TileKind, flowerId: string | null, stage: PlantStage | null): void {
        if (p.drawn === key) {
            return;
        }
        p.drawn = key;
        paint(p.art, (pen) => {
            drawTile(pen, tile);
            if (flowerId && stage) {
                drawPlant(pen, flowerId, stage, PLANT_SCALE);
            }
        });
    }

    private drawMark(p: PlotNode, key: string, value: number): void {
        if (p.markDrawn === key) {
            return;
        }
        p.markDrawn = key;
        p.mark.setPosition(0, 0, 0);
        paint(p.mark, (pen) => {
            if (key === 'water') {
                pen.circle(0, 40, 17);
                pen.fill('#ffffffe6');
                drawIcon(pen, 'water', 0, 40, 11);
            } else if (key === 'ripe') {
                drawIcon(pen, 'star', 0, value + 16, 10);
            } else if (key.indexOf('bar') === 0) {
                const w = 46;
                pen.roundRect(-w / 2, -TILE_H / 2 + 2, w, 8, 4);
                pen.fill('#00000066');
                if (value > 0.04) {
                    pen.roundRect(-w / 2 + 1, -TILE_H / 2 + 3, (w - 2) * value, 6, 3);
                    pen.fill('#8be36b');
                }
            }
        });
    }

    private updateBubble(): void {
        if (this.bubblePlot < 0) {
            return;
        }
        const v = this.game.plotView(this.bubblePlot);
        const p = this.plots[this.bubblePlot];
        if (v.stage !== 'growing' || !p) {
            this.bubble.active = false;
            this.bubblePlot = -1;
            return;
        }
        const flower = this.game.flower(v.flowerId);
        this.bubble.active = true;
        this.bubble.setPosition(p.x * this.zoom, (p.y + plantHeight(v.flowerId, growingStage(v.progress)) + 16) * this.zoom + 30, 0);
        this.bubbleLabel.string = `${flower ? flower.name : ''} 还要 ${formatCountdown(v.remainMs)}`;
    }

    /** 点的是哪块地。先看有没有点在前面某株植物身上（植物比地块高，会挡住后面的地），再看地面 */
    private pick(x: number, y: number): number {
        const owned = this.game.state ? this.game.state.plots.length : 0;
        // 价格牌盖在最上面，点它就是点下一块地
        if (this.priceTag.active && owned < this.plots.length) {
            const tag = this.plots[owned];
            if (Math.abs(x - tag.x) * this.zoom <= 54 && Math.abs(y - tag.y) * this.zoom <= 24) {
                return owned;
            }
        }
        for (let k = this.order.length - 1; k >= 0; k--) {
            const i = this.order[k];
            if (i >= owned) {
                continue;
            }
            const v = this.game.plotView(i);
            if (v.stage === 'empty') {
                continue;
            }
            const p = this.plots[i];
            const height = plantHeight(v.flowerId, stageOf(v)!) + 14;
            if (Math.abs(x - p.x) <= 22 && y >= p.y - 4 && y <= p.y + height) {
                return i;
            }
        }
        const cell = cellAt(x, y);
        if (!cell) {
            return -1;
        }
        const index = this.indexOf.get(cell.col + ',' + cell.row);
        return index === undefined ? -1 : index;
    }
}

/** 第 i 块地在第几圈：最中间的 4 块是第 0 圈 */
function ringOf(index: number): number {
    const mid = (GRID - 1) / 2;
    const cell = CELLS[index];
    return Math.floor(Math.max(Math.abs(cell.col - mid), Math.abs(cell.row - mid)));
}

function stageOf(v: PlotView): PlantStage | null {
    if (v.stage === 'empty') {
        return null;
    }
    if (v.stage === 'planted') {
        return 'seed';
    }
    return v.stage === 'ripe' ? 'ripe' : growingStage(v.progress);
}

/** 这株植物大概多高（点击范围和标记的位置用） */
function plantHeight(flowerId: string, stage: PlantStage): number {
    if (stage === 'seed') {
        return 12;
    }
    if (stage === 'sprout') {
        return 22;
    }
    const look = lookOf(flowerId);
    const full = 38 * look.stem * PLANT_SCALE;
    if (stage === 'young') {
        return full * 0.6 + 12;
    }
    if (stage === 'bud') {
        return full * 0.85 + 18;
    }
    return full + 15 * look.size * PLANT_SCALE * 1.3;
}
