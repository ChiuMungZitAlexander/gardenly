// 弹窗、确认框、提示条和能上下滑的列表。

import { Component, Mask, Node, ScrollView, UIOpacity, UITransform, Vec3, _decorator, tween } from 'cc';
import { drawIcon } from '../art/SceneArt';
import { art } from '../art/Sprites';
import { ButtonKind, C, TextButton, blocker, box, clickable, paint, panel, picture, popIn, shape, text } from './Kit';

const { ccclass } = _decorator;

/** 每一帧调一次回调。挂在节点上，节点销毁了就自动停 */
@ccclass('Ticker')
export class Ticker extends Component {
    onTick: ((dt: number) => void) | null = null;

    update(dt: number): void {
        if (this.onTick) {
            this.onTick(dt);
        }
    }
}

/** 弹窗要知道屏幕多大、放在哪一层 */
export interface PopupHost {
    /** 放弹窗的那一层 */
    layer: Node;
    w: number;
    h: number;
}

/** 一个居中的弹窗：后面变暗，点暗的地方或右上角的叉关掉 */
export class Popup {
    readonly node: Node;
    /** 弹窗的底板，内容放在它下面。中心是 (0, 0) */
    readonly body: Node;
    /** 关掉之后调 */
    onClosed: (() => void) | null = null;
    private closed = false;

    constructor(
        host: PopupHost,
        title: string,
        readonly w: number,
        readonly h: number,
        closable = true,
    ) {
        this.node = box(host.layer, 'popup', 0, 0, host.w, host.h);
        const dim = blocker(this.node, host.w, host.h, 0.5);
        if (closable) {
            dim.on(Node.EventType.TOUCH_END, () => this.close());
        }
        this.body = panel(this.node, 0, 0, w, h);
        // 底板也要挡住点击，不然点弹窗里面会被当成点了后面暗的地方
        blocker(this.body, w, h);
        if (title) {
            const header = art('ui/teal');
            const width = Math.min(w - 158, Math.max(214, title.length * 36 + 106));
            if (header) {
                picture(this.body, 'heading', 0, h / 2 - 48, header, width, 72);
            }
            text(this.body, title, header ? -8 : 0, h / 2 - 46, {
                size: 34, bold: true, color: header ? C.cream : C.ink, fit: width - 86,
            });
        }
        if (closable) {
            const x = box(this.body, 'close', w / 2 - 48, h / 2 - 48, 72, 72);
            shape(x, 'icon', 0, 0, (pen) => {
                pen.circle(0, 0, 26);
                pen.fill(C.creamDark);
                pen.stroke(C.line, 2);
                drawIcon(pen, 'close', 0, 0, 16);
            });
            clickable(x, () => this.close());
        }
        popIn(this.body);
    }

    /** 内容区域最上面的 y（标题下面） */
    get top(): number {
        return this.h / 2 - 96;
    }

    close(): void {
        if (this.closed) {
            return;
        }
        this.closed = true;
        this.node.destroy();
        if (this.onClosed) {
            this.onClosed();
        }
    }

    get isOpen(): boolean {
        return !this.closed;
    }
}

/** 问一句「确定吗」。点确定调 onOk。okKind 是确定按钮的颜色：反悔不了的事用红的 */
export function confirm(
    host: PopupHost,
    title: string,
    message: string,
    okText: string,
    onOk: () => void,
    cancelText = '取消',
    okKind: ButtonKind = 'green',
): Popup {
    const p = new Popup(host, title, 600, 380);
    text(p.body, message, 0, 20, { size: 28, color: C.inkSoft, wrap: 520 });
    new TextButton(p.body, cancelText, -140, -126, 230, 84, 'plain', () => p.close());
    new TextButton(p.body, okText, 140, -126, 230, 84, okKind, () => {
        p.close();
        onOk();
    });
    return p;
}

/** 屏幕上方飘一下的提示条 */
export class Toasts {
    private current: Node | null = null;

    constructor(
        private layer: Node,
        private y: () => number,
    ) {}

    show(message: string): void {
        if (this.current && this.current.isValid) {
            this.current.destroy();
        }
        const width = Math.min(680, 80 + message.length * 30);
        const n = box(this.layer, 'toast', 0, this.y(), width, 68);
        paint(n, (pen) => {
            pen.roundRect(-width / 2, -34, width, 68, 34);
            pen.fill('#4a3728e6');
        });
        text(n, message, 0, 0, { size: 28, color: C.white, fit: width - 40 });
        this.current = n;
        const opacity = n.addComponent(UIOpacity);
        popIn(n);
        tween(opacity)
            .delay(1.6)
            .to(0.4, { opacity: 0 })
            .call(() => {
                if (n.isValid) {
                    n.destroy();
                }
            })
            .start();
    }
}

/** 一个能上下滑的列表。往 content 里放东西：content 的 (0, 0) 是列表顶边的中点，往下是负的 */
export class ScrollList {
    readonly node: Node;
    readonly content: Node;
    private scroll: ScrollView;

    constructor(
        parent: Node,
        x: number,
        y: number,
        private w: number,
        private h: number,
    ) {
        // 先在场景外面把列表搭好再挂上去，这样滚动组件启用时内容节点已经在了
        this.node = box(null, 'scroll', x, y, w, h);
        const viewport = box(this.node, 'view', 0, 0, w, h);
        viewport.addComponent(Mask);
        this.content = box(viewport, 'content', 0, h / 2, w, h);
        this.content.getComponent(UITransform)!.setAnchorPoint(0.5, 1);
        this.scroll = this.node.addComponent(ScrollView);
        this.scroll.content = this.content;
        this.scroll.horizontal = false;
        this.scroll.vertical = true;
        this.scroll.inertia = true;
        this.scroll.elastic = true;
        parent.addChild(this.node);
    }

    /** 内容一共多高；不到一屏时按一屏算 */
    setContentHeight(height: number): void {
        this.content.getComponent(UITransform)!.setContentSize(this.w, Math.max(height, this.h));
    }

    /** 清空内容，滑回最上面 */
    clear(): void {
        this.content.destroyAllChildren();
        this.scroll.stopAutoScroll();
        this.content.setPosition(new Vec3(0, this.h / 2, 0));
    }

    /** 现在滑到哪了（重建内容之后用 restore 滑回去） */
    get offset(): number {
        return this.content.position.y - this.h / 2;
    }

    restore(offset: number): void {
        const max = Math.max(0, this.content.getComponent(UITransform)!.height - this.h);
        this.content.setPosition(new Vec3(0, this.h / 2 + Math.max(0, Math.min(max, offset)), 0));
    }
}
