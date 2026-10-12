// 各个弹窗共用的东西：弹窗怎么找 App 办事，还有花、花瓶、花艺的图标这些小零件。

import { Node } from 'cc';
import { ART_HEIGHTS } from '../art/ArtHeights';
import { drawFlowerHead } from '../art/FlowerArt';
import { Pen } from '../art/Pen';
import { IconName, drawIcon } from '../art/SceneArt';
import { art } from '../art/Sprites';
import { drawVase } from '../art/VaseArt';
import { GRADE_NAMES, Game } from '../game/Game';
import { Arrangement, Grade, Reply } from '../game/Types';
import { C, picture, setOpacity, shape, text } from '../ui/Kit';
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

const GRADE_COLORS: Record<Grade, string> = { ding: '#408571', bing: '#38779a', yi: '#8460a8', jia: '#ac6323', te: '#be4051' };

/** 釉色底盘，内沿留一圈浅色高光。外沿也表示能否交付或上架。 */
function disc(pen: Pen, r: number, edge = C.line, dim = false): void {
    pen.circle(0, 0, r);
    pen.fill('#fff6dc');
    pen.stroke(edge, edge === C.green ? 4 : 2);
    pen.circle(0, 0, r - 3);
    pen.fill(dim ? '#e5dfd2' : '#d5eddf');
    pen.stroke(dim ? '#ccc2ab' : '#a6cfbc', 1.5);
}

/** 单独画花头或花瓶。拼花艺时也按部件回退，缺一张图不影响其他几张。 */
function bloom(parent: Node, id: string, x: number, y: number, size: number): Node {
    const frame = art('flowers/' + id);
    if (frame) {
        return picture(parent, 'bloom', x, y, frame, size, size);
    }
    return shape(parent, 'bloom', x, y, (pen) => drawFlowerHead(pen, id, 0, 0, size * 0.45));
}

function vessel(parent: Node, id: string, y: number, h: number): Node {
    const path = 'vases/' + id;
    const frame = art(path);
    if (frame) {
        // 花瓶贴在 3:4 画布底边。按主体高度缩放，保证花梗接到瓶口。
        const height = h / (ART_HEIGHTS[path] || 1);
        return picture(parent, 'vessel', 0, y - h / 2, frame, height * 0.75, height, 0);
    }
    return shape(parent, 'vessel', 0, y, (pen) => drawVase(pen, id, 0, 0, h / 2));
}

/** 圆底的花图标 */
export function flowerIcon(parent: Node, flowerId: string, x: number, y: number, r: number, dim = false): Node {
    const n = shape(parent, 'flower', x, y, (pen) => disc(pen, r, C.line, dim));
    const head = bloom(n, flowerId, 0, 0, r * 1.76);
    if (dim) {
        setOpacity(head, 160);
    }
    return n;
}

/** 圆底的花瓶图标 */
export function vaseIcon(parent: Node, vaseId: string, x: number, y: number, r: number, dim = false): Node {
    const n = shape(parent, 'vase', x, y, (pen) => disc(pen, r, C.line, dim));
    const body = vessel(n, vaseId, 0, r * 1.6);
    if (dim) {
        setOpacity(body, 160);
    }
    return n;
}

/** 左、中、右三个花头依次对应插花面板的三个槽位，中间一朵略高。 */
export function arrangementIcon(parent: Node, a: Arrangement, x: number, y: number, r: number, edge = C.line): Node {
    const n = shape(parent, 'arrangement', x, y, (pen) => {
        disc(pen, r, edge);
        pen.ellipse(0, -r * 0.8, r * 0.36, r * 0.074);
        pen.fill('#39785e4a');
        for (const side of [-1, 0, 1]) {
            pen.moveTo(0, -r * 0.08);
            pen.lineTo(side * r * 0.46, side === 0 ? r * 0.54 : r * 0.24);
        }
        pen.stroke('#4d884b', Math.max(1.5, r * 0.06));
    });
    // 借用幼苗两侧的叶片衬花，茎藏在瓶身后。
    const leaves = art('flowers/seedling');
    if (leaves) {
        const height = (r * 0.84) / (ART_HEIGHTS['flowers/seedling'] || 1);
        picture(n, 'leaves', 0, -r * 0.6, leaves, r * 1.52, height, 0);
    }
    vessel(n, a.vase_id, -r * 0.415, r * 0.9);
    for (const i of [0, 2, 1]) {
        const id = a.flowers[i];
        if (id) {
            const head = bloom(n, id, (i - 1) * r * 0.46, i === 1 ? r * 0.54 : r * 0.24, r * 0.82);
            head.angle = (1 - i) * 14;
        }
    }
    return n;
}

/** 市场里的空摊位或还没买下的位子。 */
export function marketSlotIcon(parent: Node, x: number, y: number, r: number, locked: boolean): void {
    const name = locked ? 'lock' : 'stall';
    const frame = art('icons/' + name);
    const n = shape(parent, name, x, y, (pen) => {
        disc(pen, r, C.line, locked);
        if (!frame) {
            drawIcon(pen, name, 0, 0, r * 0.52);
        }
    });
    if (frame) {
        picture(n, 'icon', 0, 0, frame, r * 1.64, r * 1.64);
    }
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
    const frame = art('icons/' + (icon === 'water' ? 'drop' : icon));
    if (frame) {
        picture(parent, 'icon', x, y, frame, 32, 32);
    } else {
        shape(parent, 'icon', x, y, (pen) => drawIcon(pen, icon, 0, 0, 13));
    }
    text(parent, value, x + 20, y + 1, { size: 24, bold: true, align: 'left', color: tint });
}

/** 列表和格子用浅纸色衬底，选中时加青色底，边框以外也能看出选择状态。 */
export function rowBackground(parent: Node, w: number, h: number, edge = C.line, width = 3): void {
    shape(parent, 'bg', 0, 0, (pen) => {
        pen.roundRect(-w / 2, -h / 2, w, h, 20);
        pen.fill(edge === C.green ? '#e7f7e8' : '#fffdf3');
        pen.stroke(edge, width);
    });
}

/** 大弹窗的高度：屏幕矮的时候跟着矮 */
export function panelHeight(host: PopupHost): number {
    return Math.min(1040, host.h - 180);
}
