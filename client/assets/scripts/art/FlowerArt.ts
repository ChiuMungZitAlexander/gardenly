// 花的占位图：每种花给一套「长相」参数，用代码画出来。都是自己画的简单图形。
// 以后服务端给了正式图片（配置里的 asset），这里就只剩下加载图片。

import { Pen, petal, shade } from './Pen';

type HeadKind = 'radial' | 'cup' | 'spike' | 'ball';

/** 一种花长什么样 */
export interface FlowerLook {
    kind: HeadKind;
    /** 花瓣的颜色 */
    petal: string;
    /** 里层花瓣、点缀的颜色 */
    petal2: string;
    /** 花心的颜色 */
    center: string;
    /** 一圈几片花瓣 */
    petals: number;
    /** 花瓣长度（1 = 花头半径） */
    len: number;
    /** 花瓣宽度（1 = 花头半径） */
    width: number;
    /** 花瓣尖不尖：0 圆头，1 尖头 */
    tip: number;
    /** 几层花瓣 */
    layers: number;
    /** 花心大小（1 = 花头半径） */
    centerR: number;
    /** 花茎高矮（1 = 一般高） */
    stem: number;
    /** 花头大小（1 = 一般大） */
    size: number;
    /** 脚下有一片浮叶（睡莲） */
    pad?: boolean;
    /** 周围有小星星 */
    sparkle?: boolean;
}

const BASE: FlowerLook = {
    kind: 'radial',
    petal: '#ff8ac2',
    petal2: '#ffc2de',
    center: '#ffd23f',
    petals: 6,
    len: 1,
    width: 0.6,
    tip: 0.2,
    layers: 1,
    centerR: 0.3,
    stem: 1,
    size: 1,
};

function look(over: Partial<FlowerLook>): FlowerLook {
    return { ...BASE, ...over };
}

/** 每种花的形状。同一种花的几个颜色形状一样，颜色在 TINTS 里 */
const SHAPES: Record<string, FlowerLook> = {
    daisy: look({ petal: '#ffffff', petal2: '#eef0fa', center: '#ffc93c', petals: 12, width: 0.36, tip: 0.1, centerR: 0.34, stem: 0.8, size: 0.9 }),
    pansy: look({ petal: '#7d4fd0', petal2: '#ffd84d', center: '#33205c', petals: 5, width: 1.0, len: 0.95, tip: 0, layers: 2, centerR: 0.2, stem: 0.7 }),
    sunflower: look({ petal: '#ffc21f', petal2: '#ffa800', center: '#6b3f1d', petals: 14, width: 0.34, tip: 0.7, layers: 2, centerR: 0.5, stem: 1.35, size: 1.2 }),
    tulip: look({ kind: 'cup', petal: '#ff5d73', petal2: '#ff93a3', stem: 1.05 }),
    cosmos: look({ petal: '#ff8ac2', petal2: '#ffb8da', center: '#ffd23f', petals: 8, width: 0.6, tip: 0.05, centerR: 0.24, stem: 1.1 }),
    lavender: look({ kind: 'spike', petal: '#9b7be0', petal2: '#7a59c9', stem: 0.9 }),
    hydrangea: look({ kind: 'ball', petal: '#7fa8f5', petal2: '#a58cf0', center: '#f4f0ff', stem: 0.85, size: 1.15 }),
    lily: look({ petal: '#ffffff', petal2: '#ffc9dc', center: '#ff9a3c', petals: 6, len: 1.12, width: 0.52, tip: 0.8, layers: 2, centerR: 0.18, stem: 1.15, size: 1.1 }),
    peony: look({ petal: '#ff7eb0', petal2: '#ffb3d1', center: '#ffe08a', petals: 9, width: 0.72, tip: 0, layers: 3, centerR: 0.2, stem: 0.95, size: 1.2 }),
    // 下面几种现在没放进花瓶，配置里暂时没有；回来的时候还用这套长相
    evening_primrose: look({ petal: '#fff1a0', petal2: '#ffe066', center: '#ffae00', petals: 4, width: 1.05, tip: 0, centerR: 0.22, stem: 0.9 }),
    iris: look({ petal: '#6a5ae0', petal2: '#b3a5ff', center: '#ffd23f', petals: 3, len: 1.1, width: 0.75, tip: 0.5, layers: 2, centerR: 0.18, stem: 1.2 }),
    night_jasmine: look({ kind: 'spike', petal: '#fdfdf0', petal2: '#d6ecb0', stem: 1.0 }),
    water_lily: look({ petal: '#ffb7d5', petal2: '#fff0f6', center: '#ffd23f', petals: 9, len: 1.05, width: 0.46, tip: 0.75, layers: 2, centerR: 0.22, stem: 0.25, size: 1.1, pad: true }),
    blue_poppy: look({ petal: '#58b8ff', petal2: '#9ad6ff', center: '#ffd23f', petals: 5, width: 1.0, tip: 0, centerR: 0.26, stem: 1.1, size: 1.1 }),
    night_cereus: look({ petal: '#ffffff', petal2: '#efe6ff', center: '#fff3b0', petals: 13, len: 1.18, width: 0.3, tip: 0.85, layers: 2, centerR: 0.2, stem: 0.9, size: 1.2 }),
    star_orchid: look({ petal: '#b78cff', petal2: '#e6d5ff', center: '#fff7c2', petals: 5, len: 1.12, width: 0.5, tip: 0.9, layers: 2, centerR: 0.2, stem: 1.1, sparkle: true }),
};

/** 每朵花的颜色：[花瓣, 里层或点缀, 花心]。id 是「花_颜色」，形状按前半截去 SHAPES 里找 */
const TINTS: Record<string, [string, string, string?]> = {
    daisy_white: ['#ffffff', '#eef0fa', '#ffc93c'],
    daisy_pink: ['#ffb3d1', '#ffd9e8', '#ffc93c'],
    daisy_yellow: ['#ffe45c', '#fff2a8', '#f29a1f'],
    pansy_purple: ['#7d4fd0', '#ffd84d', '#33205c'],
    pansy_yellow: ['#ffd23f', '#8a4fd0', '#4a2a12'],
    pansy_blue: ['#4f7fe0', '#ffffff', '#1f2f6b'],
    sunflower_gold: ['#ffc21f', '#ffa800', '#6b3f1d'],
    sunflower_orange: ['#ff9a2e', '#f57a10', '#5a3216'],
    sunflower_red: ['#d9482b', '#f08a3c', '#3f2210'],
    tulip_red: ['#ff5d73', '#ff93a3'],
    tulip_yellow: ['#ffd23f', '#ffe98a'],
    tulip_purple: ['#a56be0', '#cfa8f5'],
    cosmos_pink: ['#ff8ac2', '#ffb8da', '#ffd23f'],
    cosmos_white: ['#ffffff', '#f3ecf7', '#ffd23f'],
    cosmos_orange: ['#ff9c3a', '#ffc27a', '#c9571a'],
    lavender_purple: ['#9b7be0', '#7a59c9'],
    lavender_blue: ['#6f9bf0', '#4f78d6'],
    lavender_white: ['#f4f0ff', '#d9d0f0'],
    hydrangea_blue: ['#7fa8f5', '#a58cf0', '#f4f0ff'],
    hydrangea_pink: ['#ff9fc6', '#ffc4dc', '#fff4f8'],
    hydrangea_purple: ['#a880f0', '#c9a8ff', '#f4f0ff'],
    lily_white: ['#ffffff', '#ffc9dc', '#ff9a3c'],
    lily_pink: ['#ff9fc0', '#ffd0e0', '#ffb347'],
    lily_orange: ['#ff9a3c', '#ffc27a', '#a6431a'],
    peony_pink: ['#ff7eb0', '#ffb3d1', '#ffe08a'],
    peony_red: ['#e0405f', '#f57a94', '#ffe08a'],
    peony_white: ['#fff7f2', '#ffe3ea', '#ffe08a'],
};

/** 算过的长相记下来，一朵花只算一次 */
const looks = new Map<string, FlowerLook>();

const STEM = '#4caf50';
const STEM_DARK = '#2e7d32';
const LEAF = '#66bb6a';

/** 这种花的长相；没给它画过的新花，按 id 算一个固定的样子，至少颜色各不相同 */
export function lookOf(flowerId: string): FlowerLook {
    let found = looks.get(flowerId);
    if (!found) {
        found = makeLook(flowerId);
        looks.set(flowerId, found);
    }
    return found;
}

function makeLook(flowerId: string): FlowerLook {
    const cut = flowerId.lastIndexOf('_');
    const shape = SHAPES[flowerId] || (cut > 0 ? SHAPES[flowerId.slice(0, cut)] : undefined);
    const tint = TINTS[flowerId];
    if (shape && tint) {
        return { ...shape, petal: tint[0], petal2: tint[1], center: tint[2] || shape.center };
    }
    let h = 0;
    for (let i = 0; i < flowerId.length; i++) {
        h = (h * 31 + flowerId.charCodeAt(i)) >>> 0;
    }
    const hue = h % 360;
    // 认得形状、不认得颜色（同一种花出了新颜色）：形状照旧，颜色按 id 算
    return look({
        ...(shape || {}),
        petal: hsl(hue, 0.75, 0.68),
        petal2: hsl(hue, 0.8, 0.82),
        ...(shape ? {} : { petals: 5 + (h % 4), tip: ((h >> 3) % 10) / 10, layers: 1 + ((h >> 5) % 2) }),
    });
}

/** 花头（开好的样子），圆心在 (cx, cy)，r 是花头半径。图标和成熟的花都用它 */
export function drawFlowerHead(pen: Pen, flowerId: string, cx: number, cy: number, r: number): void {
    const l = lookOf(flowerId);
    if (l.kind === 'cup') {
        drawCup(pen, l, cx, cy, r);
    } else if (l.kind === 'spike') {
        drawSpike(pen, l, cx, cy, r);
    } else if (l.kind === 'ball') {
        drawBall(pen, l, cx, cy, r);
    } else {
        drawRadial(pen, l, cx, cy, r);
    }
    if (l.sparkle) {
        sparkle(pen, cx + r * 1.05, cy + r * 0.75, r * 0.3, '#fff7c2');
        sparkle(pen, cx - r * 1.1, cy + r * 0.2, r * 0.22, '#ffffff');
    }
}

function drawRadial(pen: Pen, l: FlowerLook, cx: number, cy: number, r: number): void {
    const outline = Math.max(1, r * 0.06);
    for (let layer = 0; layer < l.layers; layer++) {
        // 外层大、颜色深一点，里层小、颜色浅一点，每层错开半片
        const t = l.layers === 1 ? 0 : layer / (l.layers - 1);
        const len = r * l.len * (1 - 0.32 * layer);
        const width = r * l.width * (1 - 0.2 * layer);
        const color = layer === 0 ? l.petal : layer === l.layers - 1 ? l.petal2 : shade(l.petal, 0.3 * t);
        const offset = Math.PI / 2 + (layer * Math.PI) / l.petals;
        for (let i = 0; i < l.petals; i++) {
            petal(pen, cx, cy, offset + (i * 2 * Math.PI) / l.petals, len, width, l.tip);
        }
        pen.fill(color);
        pen.stroke(shade(color, -0.22), outline);
    }
    pen.circle(cx, cy, r * l.centerR);
    pen.fill(l.center);
    pen.stroke(shade(l.center, -0.25), outline);
    pen.circle(cx - r * l.centerR * 0.3, cy + r * l.centerR * 0.3, r * l.centerR * 0.35);
    pen.fill(shade(l.center, 0.45));
}

function drawCup(pen: Pen, l: FlowerLook, cx: number, cy: number, r: number): void {
    const outline = Math.max(1, r * 0.06);
    const base = cy - r * 0.85;
    const up = Math.PI / 2;
    petal(pen, cx, base, up, r * 1.9, r * 1.05, 0.55);
    pen.fill(shade(l.petal, -0.12));
    pen.stroke(shade(l.petal, -0.3), outline);
    petal(pen, cx - r * 0.1, base, up + 0.42, r * 1.75, r * 0.95, 0.5);
    petal(pen, cx + r * 0.1, base, up - 0.42, r * 1.75, r * 0.95, 0.5);
    pen.fill(l.petal);
    pen.stroke(shade(l.petal, -0.3), outline);
    petal(pen, cx, base, up, r * 1.45, r * 0.6, 0.45);
    pen.fill(l.petal2);
}

function drawSpike(pen: Pen, l: FlowerLook, cx: number, cy: number, r: number): void {
    const outline = Math.max(1, r * 0.05);
    const bottom = cy - r * 0.85;
    const top = cy + r * 0.8;
    pen.moveTo(cx, bottom - r * 0.2);
    pen.lineTo(cx, top);
    pen.stroke(STEM, Math.max(1.5, r * 0.12));
    const rows = 6;
    for (let i = 0; i < rows; i++) {
        const t = i / (rows - 1);
        const y = bottom + (top - bottom) * t;
        const size = r * (0.36 - 0.18 * t);
        const dx = r * (0.3 - 0.18 * t);
        pen.circle(cx - dx, y, size);
        pen.circle(cx + dx, y + size * 0.5, size);
        pen.fill(i % 2 === 0 ? l.petal : l.petal2);
        pen.stroke(shade(l.petal, -0.25), outline);
    }
    pen.circle(cx, top + r * 0.08, r * 0.17);
    pen.fill(l.petal);
    pen.stroke(shade(l.petal, -0.25), outline);
}

function drawBall(pen: Pen, l: FlowerLook, cx: number, cy: number, r: number): void {
    const outline = Math.max(1, r * 0.05);
    pen.circle(cx, cy, r);
    pen.fill(shade(l.petal, -0.18));
    // 一圈一圈的小花
    const spots: [number, number, number][] = [[0, 0, 0]];
    for (let i = 0; i < 6; i++) {
        const a = (i * Math.PI) / 3 + 0.3;
        spots.push([Math.cos(a) * 0.62, Math.sin(a) * 0.62, i + 1]);
    }
    for (const [dx, dy, i] of spots) {
        const color = i % 2 === 0 ? l.petal : l.petal2;
        const sx = cx + dx * r;
        const sy = cy + dy * r;
        for (let k = 0; k < 4; k++) {
            petal(pen, sx, sy, (k * Math.PI) / 2 + i, r * 0.36, r * 0.34, 0.1);
        }
        pen.fill(color);
        pen.stroke(shade(color, -0.22), outline);
        pen.circle(sx, sy, r * 0.07);
        pen.fill(l.center);
    }
}

function sparkle(pen: Pen, x: number, y: number, r: number, color: string): void {
    const k = r * 0.28;
    pen.moveTo(x, y + r);
    pen.lineTo(x + k, y + k);
    pen.lineTo(x + r, y);
    pen.lineTo(x + k, y - k);
    pen.lineTo(x, y - r);
    pen.lineTo(x - k, y - k);
    pen.lineTo(x - r, y);
    pen.lineTo(x - k, y + k);
    pen.close();
    pen.fill(color);
}

/** 地里的植物长到哪一步了 */
export type PlantStage = 'seed' | 'sprout' | 'young' | 'bud' | 'ripe';

/** 按生长进度（0 到 1）算长到哪一步 */
export function growingStage(progress: number): PlantStage {
    if (progress < 0.3) {
        return 'sprout';
    }
    return progress < 0.65 ? 'young' : 'bud';
}

/**
 * 地里的一株植物。原点是它扎根的地方（地块的中心），往上长。
 * scale 为 1 时，开好的花大约高 60、宽 36。
 */
export function drawPlant(pen: Pen, flowerId: string, stage: PlantStage, scale = 1): void {
    const l = lookOf(flowerId);
    const s = scale;
    if (stage === 'seed') {
        pen.ellipse(0, 2 * s, 13 * s, 6 * s);
        pen.fill('#8a5a35');
        pen.ellipse(-4 * s, 4 * s, 2.4 * s, 1.8 * s);
        pen.ellipse(3 * s, 3 * s, 2.4 * s, 1.8 * s);
        pen.ellipse(0, 6 * s, 2.4 * s, 1.8 * s);
        pen.fill('#f3e2b8');
        return;
    }
    if (l.pad) {
        pen.ellipse(0, 1 * s, 19 * s, 8 * s);
        pen.fill('#4f9d57');
        pen.stroke(STEM_DARK, 1.2 * s);
    }
    if (stage === 'sprout') {
        pen.moveTo(0, 0);
        pen.quadTo(1 * s, 6 * s, 0, 11 * s);
        pen.stroke(STEM, 2.4 * s);
        petal(pen, 0, 10 * s, 0.6, 9 * s, 6 * s, 0.4);
        petal(pen, 0, 10 * s, Math.PI - 0.6, 9 * s, 6 * s, 0.4);
        pen.fill(LEAF);
        pen.stroke(STEM_DARK, 1 * s);
        return;
    }
    const full = 38 * l.stem * s;
    const height = stage === 'young' ? full * 0.6 : stage === 'bud' ? full * 0.85 : full;
    const lean = 2 * s;
    // 茎
    pen.moveTo(0, 0);
    pen.quadTo(-lean, height * 0.5, lean * 0.5, height);
    pen.stroke(STEM, 3 * s);
    // 叶子
    if (!l.pad) {
        const leaf = (stage === 'young' ? 10 : 13) * s;
        petal(pen, -lean * 0.4, height * 0.3, Math.PI - 0.5, leaf, leaf * 0.55, 0.5);
        petal(pen, -lean * 0.2, height * 0.45, 0.5, leaf, leaf * 0.55, 0.5);
        pen.fill(LEAF);
        pen.stroke(STEM_DARK, 1 * s);
    }
    const hx = lean * 0.5;
    if (stage === 'ripe') {
        const r = 15 * l.size * s;
        drawFlowerHead(pen, flowerId, hx, height + r * 0.35, r);
        return;
    }
    // 花苞：绿色的萼片包着一点花瓣的颜色，越大露得越多
    const bud = (stage === 'young' ? 6 : 9) * l.size * s;
    petal(pen, hx, height - bud * 0.3, Math.PI / 2, bud * 2.2, bud * 1.5, 0.6);
    pen.fill(stage === 'young' ? shade(l.petal, -0.1) : l.petal);
    pen.stroke(shade(l.petal, -0.3), 1 * s);
    petal(pen, hx, height - bud * 0.3, Math.PI / 2 + 0.45, bud * 1.5, bud * 0.9, 0.7);
    petal(pen, hx, height - bud * 0.3, Math.PI / 2 - 0.45, bud * 1.5, bud * 0.9, 0.7);
    pen.fill(LEAF);
    pen.stroke(STEM_DARK, 1 * s);
}

function hsl(h: number, s: number, l: number): string {
    const k = (n: number) => (n + h / 30) % 12;
    const a = s * Math.min(l, 1 - l);
    const f = (n: number) => l - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)));
    const two = (v: number) => {
        const x = Math.round(v * 255).toString(16);
        return x.length < 2 ? '0' + x : x;
    };
    return '#' + two(f(0)) + two(f(8)) + two(f(4));
}
