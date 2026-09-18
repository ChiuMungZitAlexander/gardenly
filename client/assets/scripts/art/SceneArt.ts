// 地块、背景和小图标的占位图，都是用代码画的简单图形。

import { Pen, petal, polygon, shade } from './Pen';

/** 一块地在屏幕上的宽和高（斜 45 度看下去的菱形），以及土的厚度 */
export const TILE_W = 90;
export const TILE_H = 48;
export const TILE_DEPTH = 12;

export type TileKind =
    /** 没浇水的土 */
    | 'dry'
    /** 浇过水的土 */
    | 'wet'
    /** 还没买的地 */
    | 'locked'
    /** 下一块能买的地 */
    | 'next';

function diamond(pen: Pen, w: number, h: number, dy = 0): void {
    polygon(pen, [-w / 2, dy, 0, h / 2 + dy, w / 2, dy, 0, -h / 2 + dy]);
}

/** 一块地，原点在菱形的中心 */
export function drawTile(pen: Pen, kind: TileKind): void {
    const w = TILE_W - 8;
    const h = TILE_H - 5;
    if (kind === 'locked') {
        diamond(pen, w - 6, h - 4);
        pen.fill('#7cc474');
        pen.stroke('#ffffff40', 2);
        return;
    }
    if (kind === 'next') {
        diamond(pen, w - 2, h - 2);
        pen.fill('#b9e5ae');
        pen.stroke('#ffffff', 3);
        return;
    }
    const top = kind === 'wet' ? '#8b5e3b' : '#c69c6d';
    const d = TILE_DEPTH - 3;
    // 左前和右前两个侧面，让土看起来有厚度
    polygon(pen, [-w / 2, 0, 0, -h / 2, 0, -h / 2 - d, -w / 2, -d]);
    pen.fill(shade(top, -0.28));
    polygon(pen, [w / 2, 0, 0, -h / 2, 0, -h / 2 - d, w / 2, -d]);
    pen.fill(shade(top, -0.4));
    diamond(pen, w, h);
    pen.fill(top);
    pen.stroke(shade(top, -0.2), 2);
    // 两道垄沟：和左上那条边平行
    const furrow = shade(top, -0.13);
    for (const t of [0.34, 0.67]) {
        const ax = -w / 2 + (w / 2) * t;
        const ay = (-h / 2) * t;
        const bx = (w / 2) * t;
        const by = h / 2 - (h / 2) * t;
        pen.moveTo(ax + (bx - ax) * 0.2, ay + (by - ay) * 0.2);
        pen.lineTo(ax + (bx - ax) * 0.8, ay + (by - ay) * 0.8);
        pen.stroke(furrow, 3);
    }
}

/** 整个画面的背景：天空、远山、草地。画在屏幕中心为原点、宽 w 高 h 的范围里 */
export function drawBackground(pen: Pen, w: number, h: number, horizon: number): void {
    const left = -w / 2;
    const bottom = -h / 2;
    // 天空：从上到下几条越来越浅的色带
    const sky = ['#8fd3ff', '#a6ddff', '#bfe7ff', '#d8f1ff'];
    const skyHeight = h / 2 - horizon;
    sky.forEach((c, i) => {
        pen.rect(left, horizon + (skyHeight * (sky.length - 1 - i)) / sky.length, w, skyHeight / sky.length + 1);
        pen.fill(c);
    });
    // 云
    for (const [cx, cy, s] of [
        [-220, horizon + skyHeight * 0.62, 1],
        [180, horizon + skyHeight * 0.8, 0.8],
        [310, horizon + skyHeight * 0.45, 0.6],
    ]) {
        pen.ellipse(cx, cy, 70 * s, 22 * s);
        pen.ellipse(cx - 34 * s, cy + 14 * s, 36 * s, 22 * s);
        pen.ellipse(cx + 22 * s, cy + 20 * s, 44 * s, 26 * s);
        pen.fill('#ffffffd0');
    }
    // 远山
    pen.ellipse(-230, horizon - 10, 300, 90);
    pen.ellipse(240, horizon - 20, 340, 110);
    pen.fill('#8ccf8a');
    pen.ellipse(20, horizon - 40, 420, 90);
    pen.fill('#7fc67c');
    // 草地
    pen.rect(left, bottom, w, horizon - 30 - bottom);
    pen.fill('#93d388');
    // 草地上深深浅浅的几块
    for (const [cx, cy, rx, ry, c] of [
        [-250, horizon - 180, 190, 46, '#9fdb93'],
        [260, horizon - 330, 220, 56, '#9fdb93'],
        [-120, horizon - 560, 260, 60, '#89cb7f'],
        [230, horizon - 720, 200, 50, '#9fdb93'],
        [-260, horizon - 860, 180, 44, '#89cb7f'],
    ] as [number, number, number, number, string][]) {
        pen.ellipse(cx, cy, rx, ry);
        pen.fill(c);
    }
}

/** 一棵树，原点在树根 */
export function drawTree(pen: Pen, scale = 1, blossom = false): void {
    const s = scale;
    pen.roundRect(-7 * s, 0, 14 * s, 44 * s, 5 * s);
    pen.fill('#96673f');
    const leaf = blossom ? '#ffb7d2' : '#5fb760';
    pen.circle(0, 70 * s, 40 * s);
    pen.circle(-30 * s, 52 * s, 28 * s);
    pen.circle(30 * s, 52 * s, 28 * s);
    pen.fill(leaf);
    pen.circle(-12 * s, 82 * s, 20 * s);
    pen.circle(20 * s, 66 * s, 16 * s);
    pen.fill(shade(leaf, 0.22));
}

/** 一小丛草，原点在根部 */
export function drawGrass(pen: Pen, scale = 1): void {
    const s = scale;
    petal(pen, 0, 0, Math.PI / 2 + 0.5, 18 * s, 7 * s, 0.9);
    petal(pen, 0, 0, Math.PI / 2, 24 * s, 8 * s, 0.9);
    petal(pen, 0, 0, Math.PI / 2 - 0.5, 18 * s, 7 * s, 0.9);
    pen.fill('#5fb760');
}

/** 一段木栅栏，从 (x1, y1) 到 (x2, y2) */
export function drawFence(pen: Pen, x1: number, y1: number, x2: number, y2: number, posts: number): void {
    const wood = '#e9c79a';
    const dark = '#b98d5c';
    for (const lift of [14, 28]) {
        pen.moveTo(x1, y1 + lift);
        pen.lineTo(x2, y2 + lift);
        pen.stroke(dark, 7);
        pen.moveTo(x1, y1 + lift + 1);
        pen.lineTo(x2, y2 + lift + 1);
        pen.stroke(wood, 4);
    }
    for (let i = 0; i <= posts; i++) {
        const t = i / posts;
        const x = x1 + (x2 - x1) * t;
        const y = y1 + (y2 - y1) * t;
        pen.roundRect(x - 5, y, 10, 40, 4);
        pen.fill(wood);
        pen.stroke(dark, 2);
    }
}

export type IconName =
    | 'water'
    | 'coin'
    | 'flower_coin'
    | 'essence'
    | 'xp'
    | 'star'
    | 'star_empty'
    | 'lock'
    | 'shovel'
    | 'clock'
    | 'gear'
    | 'close'
    | 'bag'
    | 'seed'
    | 'plus'
    | 'forward'
    | 'check'
    | 'vase'
    | 'stall';

/** 一个小图标，圆心在 (cx, cy)，大约占半径 r 的圆 */
export function drawIcon(pen: Pen, name: IconName, cx: number, cy: number, r: number): void {
    const line = Math.max(1.5, r * 0.12);
    switch (name) {
        case 'water': {
            pen.moveTo(cx, cy + r);
            pen.cubicTo(cx + r * 0.25, cy + r * 0.45, cx + r * 0.8, cy, cx + r * 0.8, cy - r * 0.35);
            pen.cubicTo(cx + r * 0.8, cy - r * 1.15, cx - r * 0.8, cy - r * 1.15, cx - r * 0.8, cy - r * 0.35);
            pen.cubicTo(cx - r * 0.8, cy, cx - r * 0.25, cy + r * 0.45, cx, cy + r);
            pen.close();
            pen.fill('#4aa8f0');
            pen.stroke('#2b7fc4', line);
            pen.ellipse(cx - r * 0.3, cy - r * 0.3, r * 0.16, r * 0.28);
            pen.fill('#c9e8ff');
            break;
        }
        case 'coin': {
            pen.circle(cx, cy, r);
            pen.fill('#ffc83d');
            pen.stroke('#c98a12', line);
            pen.circle(cx, cy, r * 0.62);
            pen.fill('#ffe08a');
            pen.stroke('#e0a322', line * 0.8);
            break;
        }
        case 'flower_coin': {
            pen.circle(cx, cy, r);
            pen.fill('#ff8fbd');
            pen.stroke('#d4578c', line);
            for (let i = 0; i < 5; i++) {
                petal(pen, cx, cy, Math.PI / 2 + (i * 2 * Math.PI) / 5, r * 0.68, r * 0.5, 0.1);
            }
            pen.fill('#ffffff');
            pen.circle(cx, cy, r * 0.2);
            pen.fill('#ffd23f');
            break;
        }
        case 'essence': {
            polygon(pen, [cx, cy + r, cx + r * 0.75, cy + r * 0.2, cx + r * 0.45, cy - r, cx - r * 0.45, cy - r, cx - r * 0.75, cy + r * 0.2]);
            pen.fill('#7ad9a0');
            pen.stroke('#3c9c66', line);
            polygon(pen, [cx, cy + r * 0.55, cx + r * 0.3, cy + r * 0.1, cx, cy - r * 0.45, cx - r * 0.3, cy + r * 0.1]);
            pen.fill('#d6f7e2');
            break;
        }
        case 'xp':
        case 'star':
        case 'star_empty': {
            const pts: number[] = [];
            for (let i = 0; i < 10; i++) {
                const a = Math.PI / 2 + (i * Math.PI) / 5;
                const rr = i % 2 === 0 ? r : r * 0.45;
                pts.push(cx + Math.cos(a) * rr, cy + Math.sin(a) * rr);
            }
            polygon(pen, pts);
            pen.fill(name === 'star_empty' ? '#e6dccb' : name === 'xp' ? '#8fd0ff' : '#ffc83d');
            pen.stroke(name === 'star_empty' ? '#c9bca6' : name === 'xp' ? '#3d8fd0' : '#c98a12', line);
            break;
        }
        case 'lock': {
            pen.moveTo(cx - r * 0.45, cy);
            pen.cubicTo(cx - r * 0.45, cy + r * 1.1, cx + r * 0.45, cy + r * 1.1, cx + r * 0.45, cy);
            pen.stroke('#948d83', line * 1.6);
            pen.roundRect(cx - r * 0.75, cy - r * 0.9, r * 1.5, r * 1.1, r * 0.2);
            pen.fill('#b9b2a8');
            pen.stroke('#948d83', line);
            break;
        }
        case 'shovel': {
            pen.moveTo(cx + r * 0.7, cy + r * 0.8);
            pen.lineTo(cx - r * 0.1, cy);
            pen.stroke('#96673f', line * 2);
            pen.moveTo(cx + r * 0.45, cy + r * 0.95);
            pen.lineTo(cx + r * 0.9, cy + r * 0.55);
            pen.stroke('#96673f', line * 2);
            polygon(pen, [cx + r * 0.1, cy + r * 0.35, cx - r * 0.95, cy - r * 0.35, cx - r * 0.7, cy - r * 0.95, cx + r * 0.35, cy - r * 0.05]);
            pen.fill('#c3cbd6');
            pen.stroke('#7d8794', line);
            break;
        }
        case 'clock': {
            pen.circle(cx, cy, r);
            pen.fill('#ffffff');
            pen.stroke('#8a7462', line);
            pen.moveTo(cx, cy + r * 0.6);
            pen.lineTo(cx, cy);
            pen.lineTo(cx + r * 0.45, cy - r * 0.2);
            pen.stroke('#8a7462', line);
            break;
        }
        case 'gear': {
            for (let i = 0; i < 8; i++) {
                const a = (i * Math.PI) / 4;
                pen.moveTo(cx + Math.cos(a) * r * 0.5, cy + Math.sin(a) * r * 0.5);
                pen.lineTo(cx + Math.cos(a) * r, cy + Math.sin(a) * r);
            }
            pen.stroke('#8a7462', r * 0.3);
            pen.circle(cx, cy, r * 0.68);
            pen.fill('#8a7462');
            pen.circle(cx, cy, r * 0.28);
            pen.fill('#fff8ec');
            break;
        }
        case 'close': {
            pen.moveTo(cx - r * 0.6, cy - r * 0.6);
            pen.lineTo(cx + r * 0.6, cy + r * 0.6);
            pen.moveTo(cx - r * 0.6, cy + r * 0.6);
            pen.lineTo(cx + r * 0.6, cy - r * 0.6);
            pen.stroke('#8a7462', r * 0.28);
            break;
        }
        case 'bag': {
            pen.roundRect(cx - r * 0.85, cy - r * 0.9, r * 1.7, r * 1.35, r * 0.25);
            pen.fill('#d99a5b');
            pen.stroke('#a06a35', line);
            polygon(pen, [cx - r, cy + r * 0.35, cx, cy + r, cx + r, cy + r * 0.35]);
            pen.fill('#e8b47a');
            pen.stroke('#a06a35', line);
            pen.rect(cx - r * 0.2, cy - r * 0.35, r * 0.4, r * 0.4);
            pen.fill('#fff0d6');
            break;
        }
        case 'seed': {
            pen.ellipse(cx, cy - r * 0.15, r * 0.6, r * 0.8);
            pen.fill('#c69c6d');
            pen.stroke('#8b5e3b', line);
            petal(pen, cx, cy + r * 0.5, Math.PI / 2 + 0.6, r * 0.7, r * 0.45, 0.5);
            petal(pen, cx, cy + r * 0.5, Math.PI / 2 - 0.6, r * 0.7, r * 0.45, 0.5);
            pen.fill('#66bb6a');
            pen.stroke('#2e7d32', line * 0.8);
            break;
        }
        case 'plus': {
            pen.moveTo(cx - r * 0.7, cy);
            pen.lineTo(cx + r * 0.7, cy);
            pen.moveTo(cx, cy - r * 0.7);
            pen.lineTo(cx, cy + r * 0.7);
            pen.stroke('#ffffff', r * 0.32);
            break;
        }
        case 'forward': {
            polygon(pen, [cx - r * 0.8, cy + r * 0.7, cx, cy, cx - r * 0.8, cy - r * 0.7]);
            polygon(pen, [cx, cy + r * 0.7, cx + r * 0.8, cy, cx, cy - r * 0.7]);
            pen.fill('#ffffff');
            break;
        }
        case 'check': {
            pen.moveTo(cx - r * 0.7, cy);
            pen.lineTo(cx - r * 0.15, cy - r * 0.55);
            pen.lineTo(cx + r * 0.75, cy + r * 0.6);
            pen.stroke('#ffffff', r * 0.3);
            break;
        }
        case 'vase': {
            // 插着一朵花的小花瓶
            pen.moveTo(cx, cy - r * 0.05);
            pen.lineTo(cx, cy + r * 0.5);
            pen.stroke('#4caf50', line);
            for (let i = 0; i < 5; i++) {
                petal(pen, cx, cy + r * 0.62, Math.PI / 2 + (i * 2 * Math.PI) / 5, r * 0.42, r * 0.32, 0.1);
            }
            pen.fill('#ff8fbd');
            pen.stroke('#d4578c', line * 0.6);
            pen.circle(cx, cy + r * 0.62, r * 0.13);
            pen.fill('#ffd23f');
            pen.moveTo(cx - r * 0.3, cy - r * 0.02);
            pen.cubicTo(cx - r * 0.85, cy - r * 0.3, cx - r * 0.7, cy - r, cx - r * 0.3, cy - r);
            pen.lineTo(cx + r * 0.3, cy - r);
            pen.cubicTo(cx + r * 0.7, cy - r, cx + r * 0.85, cy - r * 0.3, cx + r * 0.3, cy - r * 0.02);
            pen.close();
            pen.fill('#7cc6e8');
            pen.stroke('#3f8fb8', line);
            break;
        }
        case 'stall': {
            // 带条纹雨棚的小摊
            pen.rect(cx - r * 0.75, cy - r * 0.9, r * 1.5, r * 0.95);
            pen.fill('#fff0d6');
            pen.stroke('#a06a35', line);
            pen.rect(cx - r * 0.2, cy - r * 0.9, r * 0.5, r * 0.6);
            pen.fill('#d99a5b');
            const w = (r * 2) / 4;
            for (let i = 0; i < 4; i++) {
                const x = cx - r + i * w;
                pen.moveTo(x, cy + r * 0.85);
                pen.lineTo(x + w, cy + r * 0.85);
                pen.lineTo(x + w, cy + r * 0.25);
                pen.quadTo(x + w / 2, cy - r * 0.1, x, cy + r * 0.25);
                pen.close();
                pen.fill(i % 2 === 0 ? '#f0625f' : '#ffffff');
                pen.stroke('#c9433f', line * 0.7);
            }
            break;
        }
    }
}
