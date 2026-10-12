// 点地块弹出来的小框：空地是选花，种了没浇水的是「浇水、铲除」，正在长的是「加速、铲除」加一行花的信息。
// 框尽量浮在地块上方，点框外面任何地方就关掉。

import { Label, Node } from 'cc';
import { IconName, drawIcon } from '../art/SceneArt';
import { art } from '../art/Sprites';
import { Game, formatCountdown } from '../game/Game';
import { C, blocker, box, clickable, paint, picture, popIn, shape, text } from '../ui/Kit';
import { PopupHost } from '../ui/Popup';
import { flowerIcon } from './PanelKit';

/** 奶油纸面，用高不透明度保证花田背景上的小字也能读清 */
const PANEL_FILL = '#fff6dcf7';
const PANEL_EDGE = '#ce914b';
/** 框和地块之间留多少（小三角就画在这里） */
const GAP = 20;
/** 框离屏幕边至少多远 */
const EDGE = 12;

/** 选花的格子：一行最多几个、每格多大 */
const PICK_W = 116;
const PICK_H = 132;
/** 选项的格子 */
const OPTION_W = 132;
const OPTION_H = 128;
/** 正在长的花上面那一行信息有多高 */
const INFO_H = 76;

/** 框要浮在哪：都是 host.layer 里的坐标。x 是地块中心，top 是植物的头顶，bottom 是地块的下沿 */
export interface PlotSpot {
    x: number;
    top: number;
    bottom: number;
}

/** 框最高能到哪、最低能到哪（留出状态栏和导航栏） */
export interface PlotMenuBounds {
    top: number;
    bottom: number;
}

interface Option {
    /** 正式图片的名字，比如 icons/water；没有这张图就用 fallback 画一个 */
    art: string;
    fallback: IconName;
    label: string;
    onTap: () => void;
}

export class PlotMenu {
    readonly node: Node;
    /** 关掉之后调 */
    onClosed: (() => void) | null = null;
    /** 正在长的花：倒计时的那行字 */
    private countdown: Label | null = null;
    private closed = false;

    private constructor(
        private host: PopupHost,
        /** 是给第几块地开的 */
        readonly plot: number,
        /** 开的时候这块地是什么状态；状态变了这个框就不对了，要关掉 */
        readonly stage: 'empty' | 'planted' | 'growing',
    ) {
        this.node = box(host.layer, 'plot-menu', 0, 0, host.w, host.h);
        // 整个屏幕盖一层透明的：点框外面就关
        const outside = blocker(this.node, host.w, host.h);
        outside.on(Node.EventType.TOUCH_END, () => this.close());
    }

    /** 点空地：列出现在能种的花，点哪个种哪个 */
    static pick(host: PopupHost, game: Game, plot: number, spot: PlotSpot, bounds: PlotMenuBounds, onPick: (flowerId: string) => void): PlotMenu {
        const menu = new PlotMenu(host, plot, 'empty');
        const flowers = game.flowers().filter((f) => game.flowerStatus(f.id).kind === 'ok');
        const maxColumns = Math.max(1, Math.floor((host.w - EDGE * 2 - 24) / PICK_W));
        const columns = Math.min(maxColumns, Math.max(1, flowers.length));
        const rows = Math.max(1, Math.ceil(flowers.length / columns));
        const w = columns * PICK_W + 24;
        const h = rows * PICK_H + 28;
        const body = menu.panel(w, h, spot, bounds);
        flowers.forEach((f, i) => {
            const x = ((i % columns) - (columns - 1) / 2) * PICK_W;
            const y = ((rows - 1) / 2 - Math.floor(i / columns)) * PICK_H;
            const cell = box(body, 'flower', x, y, PICK_W, PICK_H);
            flowerIcon(cell, f.id, 0, 15, 43);
            text(cell, f.name, 0, -45, { size: 24, bold: true, fit: PICK_W - 12 });
            clickable(cell, () => {
                menu.close();
                onPick(f.id);
            });
        });
        return menu;
    }

    /** 点种了还没浇水的地：浇水、铲除 */
    static planted(host: PopupHost, plot: number, spot: PlotSpot, bounds: PlotMenuBounds, onWater: () => void, onClear: () => void): PlotMenu {
        const menu = new PlotMenu(host, plot, 'planted');
        const body = menu.panel(2 * OPTION_W + 24, OPTION_H + 28, spot, bounds);
        menu.options(body, 0, [
            { art: 'icons/water', fallback: 'water', label: '浇水', onTap: onWater },
            { art: 'icons/shovel', fallback: 'shovel', label: '铲除', onTap: onClear },
        ]);
        return menu;
    }

    /** 点正在长的花：上面一行是哪种花、还要多久，下面是加速、铲除 */
    static growing(
        host: PopupHost,
        game: Game,
        plot: number,
        flowerId: string,
        spot: PlotSpot,
        bounds: PlotMenuBounds,
        onSpeedUp: () => void,
        onClear: () => void,
    ): PlotMenu {
        const menu = new PlotMenu(host, plot, 'growing');
        const w = 2 * OPTION_W + 64;
        const h = INFO_H + OPTION_H + 28;
        const body = menu.panel(w, h, spot, bounds);
        const flower = game.flower(flowerId);
        // 信息：花的图标，右边两行小字
        const info = box(body, 'info', 0, OPTION_H / 2);
        flowerIcon(info, flowerId, -w / 2 + 52, 0, 30);
        text(info, `${flower ? flower.name : ''} · 能收 ${game.harvestQty(flowerId)} 朵`, -w / 2 + 92, 16, {
            size: 22,
            bold: true,
            align: 'left',
            fit: w - 108,
        });
        menu.countdown = text(info, '', -w / 2 + 92, -15, { size: 22, color: C.greenDark, bold: true, align: 'left', fit: w - 108 });
        shape(body, 'rule', 0, (OPTION_H - INFO_H) / 2, (pen) => {
            pen.moveTo(-w / 2 + 20, 0);
            pen.lineTo(w / 2 - 20, 0);
            pen.stroke(C.line, 2);
        });
        menu.options(body, -INFO_H / 2, [
            { art: 'icons/speedup', fallback: 'clock', label: '加速', onTap: onSpeedUp },
            { art: 'icons/shovel', fallback: 'shovel', label: '铲除', onTap: onClear },
        ]);
        menu.tick(game);
        return menu;
    }

    /** 每隔一会儿调：倒计时往下走；这块地的状态变了（长熟了、被铲了）就关掉。返回还开着没有 */
    tick(game: Game): boolean {
        if (this.closed) {
            return false;
        }
        const v = game.plotView(this.plot);
        if (v.stage !== this.stage) {
            this.close();
            return false;
        }
        if (this.countdown && v.stage === 'growing') {
            this.countdown.string = `${formatCountdown(v.remainMs)} 后可以收获`;
        }
        return true;
    }

    close(): void {
        if (this.closed) {
            return;
        }
        this.closed = true;
        if (this.node.isValid) {
            this.node.destroy();
        }
        if (this.onClosed) {
            this.onClosed();
        }
    }

    /** 半透明的底板，带一个指着地块的小三角。能放在地块上方就放上方，放不下就放下方 */
    private panel(w: number, h: number, spot: PlotSpot, bounds: PlotMenuBounds): Node {
        const half = this.host.w / 2;
        const x = Math.max(-half + EDGE + w / 2, Math.min(half - EDGE - w / 2, spot.x));
        const above = spot.top + GAP + h <= bounds.top;
        const below = spot.bottom - GAP - h >= bounds.bottom;
        let y: number;
        // 小三角的尖：-1 朝下（框在地块上方），1 朝上，0 不画（上下都放不下，框只能盖在地块上）
        let tip = 0;
        if (above) {
            y = spot.top + GAP + h / 2;
            tip = -1;
        } else if (below) {
            y = spot.bottom - GAP - h / 2;
            tip = 1;
        } else {
            y = Math.max(bounds.bottom + h / 2, Math.min(bounds.top - h / 2, spot.top + GAP + h / 2));
        }
        const body = box(this.node, 'body', x, y, w, h);
        const tipX = Math.max(-w / 2 + 30, Math.min(w / 2 - 30, spot.x - x));
        paint(box(body, 'bg'), (pen) => {
            pen.roundRect(-w / 2, -h / 2 - 6, w, h, 28);
            pen.fill('#61391a55');
            pen.roundRect(-w / 2, -h / 2, w, h, 28);
            pen.fill(PANEL_FILL);
            pen.stroke(PANEL_EDGE, 4);
            pen.roundRect(-w / 2 + 4, -h / 2 + 4, w - 8, h - 8, 24);
            pen.stroke('#fffef4', 3);
            if (tip !== 0) {
                const edge = (tip * h) / 2;
                pen.moveTo(tipX - 16, edge);
                pen.lineTo(tipX, edge + tip * (GAP - 4));
                pen.lineTo(tipX + 16, edge);
                pen.stroke(PANEL_EDGE, 4);
                pen.moveTo(tipX - 19, edge - tip * 6);
                pen.lineTo(tipX, edge + tip * (GAP - 7));
                pen.lineTo(tipX + 19, edge - tip * 6);
                pen.close();
                pen.fill('#fff6dc');
            }
        });
        // 点在框里面空的地方不算点外面
        blocker(body, w, h);
        popIn(body);
        return body;
    }

    /** 一排带图标的选项，图标在上、字在下 */
    private options(body: Node, y: number, options: Option[]): void {
        options.forEach((option, i) => {
            const x = (i - (options.length - 1) / 2) * OPTION_W;
            const cell = box(body, 'option', x, y, OPTION_W - 6, OPTION_H);
            const frame = art(option.art);
            const clear = option.fallback === 'shovel';
            shape(cell, 'ring', 0, 15, (pen) => {
                pen.circle(0, 0, 42);
                pen.fill(clear ? '#ffe5c6' : '#daefdf');
                pen.stroke(clear ? '#eac38e' : '#98c6aa', 2);
                if (!frame) {
                    drawIcon(pen, option.fallback, 0, 0, 24);
                }
            });
            if (frame) {
                picture(cell, 'icon', 0, 15, frame, 84, 84);
            }
            text(cell, option.label, 0, -45, { size: 25, bold: true, color: clear ? C.redDark : C.greenDark });
            clickable(cell, option.onTap);
        });
    }
}
