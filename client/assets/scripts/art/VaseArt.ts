// 花瓶和花艺的占位图：和花一样用代码画，以后换成正式图片。

import { drawFlowerHead } from './FlowerArt';
import { Pen, fade, shade } from './Pen';

type VaseKind = 'pot' | 'bottle' | 'round';

/** 一个花瓶长什么样 */
interface VaseLook {
    kind: VaseKind;
    /** 瓶身的颜色 */
    body: string;
    /** 花纹的颜色 */
    band: string;
}

const LOOKS: Record<string, VaseLook> = {
    clay: { kind: 'pot', body: '#cf8556', band: '#a9623a' },
    celadon: { kind: 'bottle', body: '#a9d8c4', band: '#7dbba3' },
    glaze: { kind: 'round', body: '#7c8ff0', band: '#c3a2ff' },
};

const KINDS: VaseKind[] = ['pot', 'bottle', 'round'];
const BODIES = ['#e0b060', '#8fc7e8', '#e89aa8', '#b7d77a', '#c9b3f2'];

/** 没给它画过的新花瓶，按 id 挑一个固定的样子 */
function lookOf(vaseId: string): VaseLook {
    const known = LOOKS[vaseId];
    if (known) {
        return known;
    }
    let h = 0;
    for (let i = 0; i < vaseId.length; i++) {
        h = (h * 31 + vaseId.charCodeAt(i)) >>> 0;
    }
    const body = BODIES[h % BODIES.length];
    return { kind: KINDS[(h >> 4) % KINDS.length], body, band: shade(body, -0.25) };
}

/** 一个花瓶，中心在 (cx, cy)，高 2r，瓶口在最上面 */
export function drawVase(pen: Pen, vaseId: string, cx: number, cy: number, r: number): void {
    const l = lookOf(vaseId);
    const edge = shade(l.body, -0.32);
    const line = Math.max(1, r * 0.07);
    if (l.kind === 'pot') {
        // 上宽下窄的陶盆
        pen.moveTo(cx - 0.62 * r, cy + 0.74 * r);
        pen.cubicTo(cx - 0.7 * r, cy + 0.1 * r, cx - 0.55 * r, cy - 0.7 * r, cx - 0.4 * r, cy - r);
        pen.lineTo(cx + 0.4 * r, cy - r);
        pen.cubicTo(cx + 0.55 * r, cy - 0.7 * r, cx + 0.7 * r, cy + 0.1 * r, cx + 0.62 * r, cy + 0.74 * r);
        pen.close();
        pen.fill(l.body);
        pen.stroke(edge, line);
        pen.moveTo(cx - 0.6 * r, cy + 0.16 * r);
        pen.quadTo(cx, cy + 0.02 * r, cx + 0.6 * r, cy + 0.16 * r);
        pen.stroke(l.band, r * 0.13);
        pen.roundRect(cx - 0.74 * r, cy + 0.72 * r, 1.48 * r, 0.28 * r, 0.1 * r);
        pen.fill(shade(l.body, -0.12));
        pen.stroke(edge, line);
    } else if (l.kind === 'bottle') {
        // 细脖子、圆肚子的瓶
        pen.moveTo(cx - 0.26 * r, cy + 0.94 * r);
        pen.lineTo(cx - 0.22 * r, cy + 0.45 * r);
        pen.cubicTo(cx - 0.82 * r, cy + 0.2 * r, cx - 0.82 * r, cy - 0.85 * r, cx - 0.3 * r, cy - r);
        pen.lineTo(cx + 0.3 * r, cy - r);
        pen.cubicTo(cx + 0.82 * r, cy - 0.85 * r, cx + 0.82 * r, cy + 0.2 * r, cx + 0.22 * r, cy + 0.45 * r);
        pen.lineTo(cx + 0.26 * r, cy + 0.94 * r);
        pen.close();
        pen.fill(l.body);
        pen.stroke(edge, line);
        pen.moveTo(cx - 0.5 * r, cy + 0.02 * r);
        pen.quadTo(cx, cy - 0.1 * r, cx + 0.5 * r, cy + 0.02 * r);
        pen.moveTo(cx - 0.58 * r, cy - 0.2 * r);
        pen.quadTo(cx, cy - 0.34 * r, cx + 0.58 * r, cy - 0.2 * r);
        pen.stroke(l.band, r * 0.07);
        pen.roundRect(cx - 0.36 * r, cy + 0.86 * r, 0.72 * r, 0.14 * r, 0.07 * r);
        pen.fill(shade(l.body, -0.12));
        pen.stroke(edge, line);
    } else {
        // 圆滚滚的琉璃瓶
        pen.roundRect(cx - 0.3 * r, cy + 0.4 * r, 0.6 * r, 0.54 * r, 0.08 * r);
        pen.fill(l.body);
        pen.stroke(edge, line);
        pen.circle(cx, cy - 0.22 * r, 0.78 * r);
        pen.fill(l.body);
        pen.stroke(edge, line);
        pen.moveTo(cx - 0.7 * r, cy - 0.05 * r);
        pen.cubicTo(cx - 0.3 * r, cy - 0.5 * r, cx + 0.2 * r, cy + 0.3 * r, cx + 0.72 * r, cy - 0.12 * r);
        pen.stroke(l.band, r * 0.12);
        pen.roundRect(cx - 0.4 * r, cy + 0.86 * r, 0.8 * r, 0.14 * r, 0.07 * r);
        pen.fill(shade(l.body, -0.12));
        pen.stroke(edge, line);
    }
    // 一点高光
    pen.ellipse(cx - 0.3 * r, cy - 0.35 * r, 0.1 * r, 0.24 * r);
    pen.fill(fade('#ffffff', 0.4));
}

/** 一个花艺：花瓶里插着三朵花。中心在 (cx, cy)，整个大约在半径 r 的圆里 */
export function drawArrangement(pen: Pen, vaseId: string, flowers: string[], cx: number, cy: number, r: number): void {
    const mouthY = cy - 0.06 * r;
    // 左、中、右三朵花头的位置；中间那朵高一点
    const heads: [number, number][] = [
        [cx - 0.54 * r, cy + 0.3 * r],
        [cx, cy + 0.6 * r],
        [cx + 0.54 * r, cy + 0.3 * r],
    ];
    for (const [hx, hy] of heads) {
        pen.moveTo(cx, mouthY - 0.1 * r);
        pen.quadTo(cx + (hx - cx) * 0.3, hy - 0.1 * r, hx, hy);
    }
    pen.stroke('#4caf50', Math.max(1.5, r * 0.07));
    drawVase(pen, vaseId, cx, cy - 0.52 * r, 0.46 * r);
    // 先画两边的，中间那朵压在上面
    for (const i of [0, 2, 1]) {
        const id = flowers[i];
        if (id) {
            drawFlowerHead(pen, id, heads[i][0], heads[i][1], 0.3 * r);
        }
    }
}
