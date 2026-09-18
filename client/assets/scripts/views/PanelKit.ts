// 各个弹窗共用的东西：弹窗怎么找 App 办事，还有花、花瓶、花艺的图标这些小零件。

import { Node } from 'cc';
import { drawFlowerHead } from '../art/FlowerArt';
import { IconName, drawIcon } from '../art/SceneArt';
import { drawArrangement, drawVase } from '../art/VaseArt';
import { GRADE_NAMES, Game } from '../game/Game';
import { Arrangement, Grade, Reply } from '../game/Types';
import { C, shape, text } from '../ui/Kit';
import { Popup, PopupHost } from '../ui/Popup';

export interface PanelHost extends PopupHost {
    game: Game;
    /** 发一个操作；被拒绝时已经提示过玩家了 */
    call<T = unknown>(op: string, params?: Record<string, unknown>): Promise<Reply<T>>;
    toast(message: string): void;
    /** 打开插花的弹窗；want 是一打开就选好的花艺 */
    openArrange(want?: Arrangement): void;
}

/** 打开着的弹窗；状态变了 App 会调 refresh，有倒计时的每秒调一次 tick */
export interface Panel {
    popup: Popup;
    refresh(): void;
    tick?(): void;
}

const GRADE_COLORS: Record<Grade, string> = { ding: '#8fbf6a', bing: '#5aa9e6', yi: '#a880f0', jia: '#ffa23a', te: '#f0625f' };

/** 圆底的花图标 */
export function flowerIcon(parent: Node, flowerId: string, x: number, y: number, r: number, dim = false): Node {
    return shape(parent, 'flower', x, y, (pen) => {
        pen.circle(0, 0, r);
        pen.fill(dim ? '#ece6da' : '#e8f6e4');
        pen.stroke(C.line, 3);
        drawFlowerHead(pen, flowerId, 0, 0, r * 0.66);
    });
}

/** 圆底的花瓶图标 */
export function vaseIcon(parent: Node, vaseId: string, x: number, y: number, r: number, dim = false): Node {
    return shape(parent, 'vase', x, y, (pen) => {
        pen.circle(0, 0, r);
        pen.fill(dim ? '#ece6da' : '#eef3fb');
        pen.stroke(C.line, 3);
        drawVase(pen, vaseId, 0, 0, r * 0.62);
    });
}

/** 圆底的花艺图标：花瓶里插着三朵花 */
export function arrangementIcon(parent: Node, a: Arrangement, x: number, y: number, r: number, edge = C.line): Node {
    return shape(parent, 'arrangement', x, y, (pen) => {
        pen.circle(0, 0, r);
        pen.fill('#fdf3f7');
        pen.stroke(edge, 3);
        drawArrangement(pen, a.vase_id, a.flowers, 0, r * 0.06, r * 0.86);
    });
}

/** 等级的小标签，比如「丁」 */
export function gradeChip(parent: Node, grade: Grade, x: number, y: number): void {
    shape(parent, 'grade', x, y, (pen) => {
        pen.roundRect(-20, -17, 40, 34, 10);
        pen.fill(GRADE_COLORS[grade]);
    });
    text(parent, GRADE_NAMES[grade], x, y + 1, { size: 22, bold: true, color: C.white });
}

/** 一个小图标加一个数 */
export function amount(parent: Node, icon: IconName, value: string, x: number, y: number, tint = C.ink): void {
    shape(parent, 'icon', x, y, (pen) => drawIcon(pen, icon, 0, 0, 13));
    text(parent, value, x + 20, y + 1, { size: 24, bold: true, align: 'left', color: tint });
}

/** 一行、一格的白底 */
export function rowBackground(parent: Node, w: number, h: number, edge = C.line, width = 3): void {
    shape(parent, 'bg', 0, 0, (pen) => {
        pen.roundRect(-w / 2, -h / 2, w, h, 20);
        pen.fill(C.white);
        pen.stroke(edge, width);
    });
}

/** 大弹窗的高度：屏幕矮的时候跟着矮 */
export function panelHeight(host: PopupHost): number {
    return Math.min(1040, host.h - 180);
}
