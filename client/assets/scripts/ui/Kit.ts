// 搭界面用的小工具：建节点、画图形、写字、做按钮。整个界面都是用代码搭的，
// 所以编辑器里看场景是空的，点预览才看得到游戏。
//
// 坐标：父节点的中心是 (0, 0)，x 向右，y 向上，单位是设计分辨率的像素（750 × 1334）。

import { BlockInputEvents, Button, Color, Graphics, Label, Layers, Node, Sprite, SpriteFrame, UIOpacity, UITransform, Vec3, tween } from 'cc';
import { Pen, parseColor } from '../art/Pen';

/** 界面上常用的颜色 */
export const C = {
    ink: '#61371f',
    inkSoft: '#845c41',
    white: '#ffffff',
    cream: '#fff6dc',
    creamDark: '#f1d7aa',
    line: '#d6a568',
    green: '#30977b',
    greenDark: '#186854',
    orange: '#e68a2e',
    orangeDark: '#ad551b',
    red: '#d74e50',
    redDark: '#9d3941',
    grey: '#d5c6ad',
    greyDark: '#a89476',
    blue: '#4aa8f0',
    gold: '#ffc83d',
    pink: '#ff7fb2',
    purple: '#a880f0',
};

const colors = new Map<string, Color>();

/** '#rrggbb' / '#rrggbbaa' → cc.Color（同一个颜色只建一次，不要改它） */
export function color(hex: string): Color {
    let c = colors.get(hex);
    if (!c) {
        const [r, g, b, a] = parseColor(hex);
        c = new Color(r, g, b, a);
        colors.set(hex, c);
    }
    return c;
}

/** 建一个节点。w、h 是它的大小，点击范围和子节点的对齐都按这个算 */
export function box(parent: Node | null, name: string, x = 0, y = 0, w = 0, h = 0): Node {
    const n = new Node(name);
    n.layer = Layers.Enum.UI_2D;
    n.addComponent(UITransform).setContentSize(w, h);
    if (parent) {
        parent.addChild(n);
    }
    n.setPosition(x, y, 0);
    return n;
}

/** 把 art/ 里的画笔接到 Cocos 的 Graphics 上 */
class GraphicsPen implements Pen {
    constructor(private g: Graphics) {}
    moveTo(x: number, y: number): void {
        this.g.moveTo(x, y);
    }
    lineTo(x: number, y: number): void {
        this.g.lineTo(x, y);
    }
    quadTo(cx: number, cy: number, x: number, y: number): void {
        this.g.quadraticCurveTo(cx, cy, x, y);
    }
    cubicTo(c1x: number, c1y: number, c2x: number, c2y: number, x: number, y: number): void {
        this.g.bezierCurveTo(c1x, c1y, c2x, c2y, x, y);
    }
    close(): void {
        this.g.close();
    }
    circle(cx: number, cy: number, r: number): void {
        this.g.circle(cx, cy, r);
    }
    ellipse(cx: number, cy: number, rx: number, ry: number): void {
        this.g.ellipse(cx, cy, rx, ry);
    }
    rect(x: number, y: number, w: number, h: number): void {
        this.g.rect(x, y, w, h);
    }
    roundRect(x: number, y: number, w: number, h: number, r: number): void {
        this.g.roundRect(x, y, w, h, r);
    }
    fill(c: string): void {
        this.g.fillColor = color(c);
        this.g.fill();
    }
    stroke(c: string, width: number): void {
        this.g.strokeColor = color(c);
        this.g.lineWidth = width;
        this.g.stroke();
    }
}

/** 在节点上重新画图形：先擦掉原来的，再调 draw。一个节点上图形和文字只能有一样 */
export function paint(n: Node, draw: (pen: Pen) => void): void {
    const g = n.getComponent(Graphics) || n.addComponent(Graphics);
    g.clear();
    g.lineJoin = Graphics.LineJoin.ROUND;
    g.lineCap = Graphics.LineCap.ROUND;
    draw(new GraphicsPen(g));
}

/** 建一个节点并画上图形 */
export function shape(parent: Node | null, name: string, x: number, y: number, draw: (pen: Pen) => void): Node {
    const n = box(parent, name, x, y);
    paint(n, draw);
    return n;
}

/**
 * 放一张图。w、h 是显示出来的大小。anchorY 是 (x, y) 指图的哪里：0.5 是正中，0 是底边中间（植物用）。
 * frame 给 null 就先藏着，之后用 setPicture 换上图
 */
export function picture(parent: Node | null, name: string, x: number, y: number, frame: SpriteFrame | null, w: number, h: number, anchorY = 0.5): Node {
    const n = box(parent, name, x, y, w, h);
    n.getComponent(UITransform)!.setAnchorPoint(0.5, anchorY);
    const sprite = n.addComponent(Sprite);
    sprite.sizeMode = Sprite.SizeMode.CUSTOM;
    sprite.trim = false;
    setPicture(n, frame, w, h);
    return n;
}

/** 给 picture 建的节点换一张图、换个大小；frame 给 null 就藏起来 */
export function setPicture(n: Node, frame: SpriteFrame | null, w: number, h: number): void {
    n.active = !!frame;
    if (frame) {
        n.getComponent(Sprite)!.spriteFrame = frame;
        n.getComponent(UITransform)!.setContentSize(w, h);
    }
}

export interface TextStyle {
    size?: number;
    color?: string;
    bold?: boolean;
    /** 文字靠哪边：也决定 (x, y) 指的是文字的左边、中间还是右边 */
    align?: 'left' | 'center' | 'right';
    /** 描边颜色；不给就不描边 */
    outline?: string;
    outlineWidth?: number;
    /** 给了就在这个宽度自动换行 */
    wrap?: number;
    /** 给了就把一行字缩小到不超过这个宽度 */
    fit?: number;
}

/** 写一段字，返回 Label，之后改内容直接设 label.string */
export function text(parent: Node | null, str: string, x: number, y: number, style: TextStyle = {}): Label {
    const size = style.size || 28;
    const align = style.align || 'center';
    const n = box(parent, 'text', x, y);
    const t = n.getComponent(UITransform)!;
    t.setAnchorPoint(align === 'left' ? 0 : align === 'right' ? 1 : 0.5, 0.5);
    const label = n.addComponent(Label);
    label.useSystemFont = true;
    label.fontSize = size;
    label.lineHeight = Math.round(size * 1.3);
    label.isBold = !!style.bold;
    label.color = color(style.color || C.ink);
    label.horizontalAlign =
        align === 'left' ? Label.HorizontalAlign.LEFT : align === 'right' ? Label.HorizontalAlign.RIGHT : Label.HorizontalAlign.CENTER;
    label.verticalAlign = Label.VerticalAlign.CENTER;
    if (style.wrap) {
        label.overflow = Label.Overflow.RESIZE_HEIGHT;
        label.enableWrapText = true;
        t.setContentSize(style.wrap, label.lineHeight);
    } else if (style.fit) {
        label.overflow = Label.Overflow.SHRINK;
        label.enableWrapText = false;
        t.setContentSize(style.fit, label.lineHeight);
    } else {
        label.overflow = Label.Overflow.NONE;
    }
    if (style.outline) {
        label.enableOutline = true;
        label.outlineColor = color(style.outline);
        label.outlineWidth = style.outlineWidth || 3;
    }
    label.string = str;
    return label;
}

/** 让一个节点能点：按下去缩一点，松手时调 onClick。节点要有大小（box 的 w、h） */
export function clickable(n: Node, onClick: () => void): Button {
    const b = n.addComponent(Button);
    b.transition = Button.Transition.SCALE;
    b.zoomScale = 0.93;
    b.duration = 0.06;
    n.on(Button.EventType.CLICK, onClick);
    return b;
}

export type ButtonKind = 'green' | 'orange' | 'red' | 'grey' | 'plain';

const BUTTON_COLORS: Record<ButtonKind, [string, string, string]> = {
    green: [C.green, C.greenDark, C.white],
    orange: [C.orange, C.orangeDark, C.white],
    red: [C.red, C.redDark, C.white],
    grey: [C.grey, C.greyDark, '#655443'],
    plain: ['#fff3d7', C.line, C.ink],
};

/** 一个带字的圆角按钮 */
export class TextButton {
    readonly node: Node;
    private bg: Node;
    private label: Label;
    private button: Button;
    private kind: ButtonKind;
    private enabled = true;

    constructor(
        parent: Node | null,
        str: string,
        x: number,
        y: number,
        private w: number,
        private h: number,
        kind: ButtonKind,
        onClick: () => void,
        fontSize = 30,
    ) {
        this.kind = kind;
        this.node = box(parent, 'button', x, y, w, h);
        this.bg = box(this.node, 'bg');
        this.label = text(this.node, str, 0, 2, { size: fontSize, bold: true, fit: w - 16 });
        this.button = clickable(this.node, () => {
            if (this.enabled) {
                onClick();
            }
        });
        this.redraw();
    }

    setText(str: string): void {
        this.label.string = str;
    }

    setKind(kind: ButtonKind): void {
        if (kind !== this.kind) {
            this.kind = kind;
            this.redraw();
        }
    }

    /** 不能点的时候变灰 */
    setEnabled(on: boolean): void {
        if (on !== this.enabled) {
            this.enabled = on;
            this.button.interactable = on;
            this.redraw();
        }
    }

    private redraw(): void {
        const [face, edge, ink] = BUTTON_COLORS[this.enabled ? this.kind : 'grey'];
        const { w, h } = this;
        const r = Math.min(h / 2, 22);
        paint(this.bg, (pen) => {
            pen.roundRect(-w / 2, -h / 2 - 3, w, h, r);
            pen.fill(edge);
            pen.roundRect(-w / 2, -h / 2 + 2, w, h - 2, r);
            pen.fill(face);
            pen.stroke(edge, 2.5);
            pen.roundRect(-w / 2 + 3, -h / 2 + 5, w - 6, h - 8, r - 3);
            pen.stroke('#fff9cb86', 2);
            pen.moveTo(-w / 2 + r, h / 2 - 5);
            pen.lineTo(w / 2 - r, h / 2 - 5);
            pen.stroke('#ffffff59', 2);
        });
        this.label.color = color(ink);
    }
}

/** 一块圆角底板（弹窗、卡片用） */
export function panel(parent: Node | null, x: number, y: number, w: number, h: number, fillColor = C.cream, edge = C.line, radius = 28): Node {
    const n = box(parent, 'panel', x, y, w, h);
    paint(n, (pen) => {
        pen.roundRect(-w / 2 - 3, -h / 2 - 10, w + 6, h + 12, radius + 4);
        pen.fill('#66321fe0');
        pen.roundRect(-w / 2, -h / 2, w, h, radius);
        pen.fill(fillColor);
        pen.stroke(edge, 6);
        pen.roundRect(-w / 2 + 5, -h / 2 + 5, w - 10, h - 10, radius - 4);
        pen.stroke('#fffef3', 4);
        pen.roundRect(-w / 2 + 10, -h / 2 + 10, w - 20, h - 20, radius - 7);
        pen.stroke('#dbac6880', 2);
    });
    return n;
}

/** 挡住点击：盖在别的东西上面，下面的就点不到了 */
export function blocker(parent: Node | null, w: number, h: number, dim = 0): Node {
    const n = box(parent, 'blocker', 0, 0, w, h);
    n.addComponent(BlockInputEvents);
    if (dim > 0) {
        const alpha = Math.round(dim * 255).toString(16);
        paint(n, (pen) => {
            pen.rect(-w / 2, -h / 2, w, h);
            pen.fill('#000000' + (alpha.length < 2 ? '0' + alpha : alpha));
        });
    }
    return n;
}

/** 设置透明度，0 到 255 */
export function setOpacity(n: Node, opacity: number): void {
    (n.getComponent(UIOpacity) || n.addComponent(UIOpacity)).opacity = opacity;
}

/** 弹一下：出现时从小变大 */
export function popIn(n: Node): void {
    n.setScale(0.85, 0.85, 1);
    tween(n).to(0.12, { scale: new Vec3(1, 1, 1) }, { easing: 'backOut' }).start();
}

/** 往上飘一段然后消失（收获时的「+1」之类） */
export function floatUp(n: Node, distance = 70, seconds = 0.9): void {
    const opacity = n.getComponent(UIOpacity) || n.addComponent(UIOpacity);
    const p = n.position;
    tween(n).to(seconds, { position: new Vec3(p.x, p.y + distance, 0) }, { easing: 'quadOut' }).start();
    tween(opacity)
        .delay(seconds * 0.5)
        .to(seconds * 0.5, { opacity: 0 })
        .call(() => n.destroy())
        .start();
}
