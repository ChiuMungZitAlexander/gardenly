// 画占位图用的「画笔」。现在的花、地块、图标都是用代码画出来的简单图形，
// 以后换成正式美术的图片时，art/ 这个目录整个可以不要。
//
// 坐标和 Cocos 一样：x 向右，y 向上。颜色写成 '#rrggbb' 或 '#rrggbbaa'。
// fill / stroke 画的是「上一次 fill / stroke 之后新加的那些形状」。

export interface Pen {
    moveTo(x: number, y: number): void;
    lineTo(x: number, y: number): void;
    quadTo(cx: number, cy: number, x: number, y: number): void;
    cubicTo(c1x: number, c1y: number, c2x: number, c2y: number, x: number, y: number): void;
    close(): void;
    circle(cx: number, cy: number, r: number): void;
    ellipse(cx: number, cy: number, rx: number, ry: number): void;
    rect(x: number, y: number, w: number, h: number): void;
    roundRect(x: number, y: number, w: number, h: number, r: number): void;
    fill(color: string): void;
    stroke(color: string, width: number): void;
}

/** 一串点连成的多边形 */
export function polygon(pen: Pen, points: number[]): void {
    pen.moveTo(points[0], points[1]);
    for (let i = 2; i < points.length; i += 2) {
        pen.lineTo(points[i], points[i + 1]);
    }
    pen.close();
}

/**
 * 一片花瓣：从 (x, y) 朝 angle 方向长出去，长 len、最宽处 width。
 * tip 是尖的程度：0 是圆头，1 是尖头。
 */
export function petal(pen: Pen, x: number, y: number, angle: number, len: number, width: number, tip = 0.3): void {
    const cos = Math.cos(angle);
    const sin = Math.sin(angle);
    // 先在「朝右长」的坐标里算，再转过去
    const at = (px: number, py: number): [number, number] => [x + px * cos - py * sin, y + px * sin + py * cos];
    const half = width / 2;
    const bulge = len * (0.55 + 0.25 * (1 - tip));
    const [tx, ty] = at(len, 0);
    const [a1x, a1y] = at(len * 0.1, half * 1.25);
    const [a2x, a2y] = at(bulge, half * (1.25 - 0.9 * tip));
    const [b1x, b1y] = at(bulge, -half * (1.25 - 0.9 * tip));
    const [b2x, b2y] = at(len * 0.1, -half * 1.25);
    pen.moveTo(x, y);
    pen.cubicTo(a1x, a1y, a2x, a2y, tx, ty);
    pen.cubicTo(b1x, b1y, b2x, b2y, x, y);
    pen.close();
}

/** 把颜色调亮（amount > 0）或调暗（amount < 0），amount 在 -1 到 1 之间 */
export function shade(color: string, amount: number): string {
    const [r, g, b, a] = parseColor(color);
    const mix = (c: number) => Math.round(amount >= 0 ? c + (255 - c) * amount : c * (1 + amount));
    return toHex(mix(r), mix(g), mix(b), a);
}

/** 换一个透明度，alpha 在 0 到 1 之间 */
export function fade(color: string, alpha: number): string {
    const [r, g, b] = parseColor(color);
    return toHex(r, g, b, Math.round(alpha * 255));
}

/** '#rrggbb' 或 '#rrggbbaa' → [r, g, b, a]，都是 0 到 255 */
export function parseColor(color: string): [number, number, number, number] {
    const hex = color.charAt(0) === '#' ? color.slice(1) : color;
    const r = parseInt(hex.slice(0, 2), 16);
    const g = parseInt(hex.slice(2, 4), 16);
    const b = parseInt(hex.slice(4, 6), 16);
    const a = hex.length >= 8 ? parseInt(hex.slice(6, 8), 16) : 255;
    return [r, g, b, a];
}

function toHex(r: number, g: number, b: number, a: number): string {
    const two = (n: number) => {
        const s = Math.max(0, Math.min(255, n)).toString(16);
        return s.length < 2 ? '0' + s : s;
    };
    return '#' + two(r) + two(g) + two(b) + (a < 255 ? two(a) : '');
}
