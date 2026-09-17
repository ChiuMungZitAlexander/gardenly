// 花园周围常驻的界面：上面的状态栏、下面的三张订单和一排按钮。

import { Label, Node } from 'cc';
import { drawFlowerHead } from '../art/FlowerArt';
import { IconName, drawIcon } from '../art/SceneArt';
import { Game, formatCountdown, formatNumber } from '../game/Game';
import { OrderSlot } from '../game/Types';
import { C, TextButton, box, clickable, color, paint, shape, text } from '../ui/Kit';

/** 状态栏的高度 */
export const HUD_HEIGHT = 190;
/** 订单栏的高度 */
export const ORDERS_HEIGHT = 232;
/** 底部按钮栏的高度 */
export const NAV_HEIGHT = 128;

export interface HudHost {
    onOpenMe(): void;
    onOpenDev(): void;
}

/** 上面的状态栏：等级、经验、水、金币、花币 */
export class Hud {
    readonly node: Node;
    private level: Label;
    private name: Label;
    private xpBar: Node;
    private xpText: Label;
    private water: Label;
    private coins: Label;
    private flowerCoins: Label;
    private devButton: Node;
    private xpDrawn = -1;

    constructor(
        parent: Node,
        w: number,
        private game: Game,
        host: HudHost,
    ) {
        this.node = box(parent, 'hud', 0, 0, w, HUD_HEIGHT);
        paint(box(this.node, 'bg'), (pen) => {
            pen.roundRect(-w / 2 - 20, -HUD_HEIGHT / 2, w + 40, HUD_HEIGHT + 40, 30);
            pen.fill('#fff8eceb');
            pen.stroke(C.line, 4);
        });
        // 等级
        shape(this.node, 'badge', -318, 38, (pen) => {
            pen.circle(0, 0, 40);
            pen.fill(C.gold);
            pen.stroke('#c98a12', 4);
        });
        this.level = text(this.node, '1', -318, 38, { size: 36, bold: true, color: C.white, outline: '#c98a12', outlineWidth: 4 });
        this.name = text(this.node, '', -262, 60, { size: 28, bold: true, align: 'left', fit: 300 });
        this.xpBar = box(this.node, 'xp', -262, 20);
        this.xpText = text(this.node, '', -132, 21, { size: 20, color: C.ink });

        // 右上角：设置；开了开发工具时多一个快进
        const me = box(this.node, 'me', 318, 38, 76, 76);
        shape(me, 'icon', 0, 0, (pen) => {
            pen.circle(0, 0, 36);
            pen.fill(C.white);
            pen.stroke(C.line, 3);
            drawIcon(pen, 'gear', 0, 0, 20);
        });
        clickable(me, () => host.onOpenMe());
        this.devButton = box(this.node, 'dev', 228, 38, 76, 76);
        shape(this.devButton, 'icon', 0, 0, (pen) => {
            pen.circle(0, 0, 36);
            pen.fill(C.purple);
            pen.stroke('#7d58c9', 3);
            drawIcon(pen, 'forward', 0, 0, 18);
        });
        clickable(this.devButton, () => host.onOpenDev());
        this.devButton.active = false;

        // 水、金币、花币
        this.water = this.pill(-246, 'water', 228);
        this.coins = this.pill(2, 'coin', 228);
        this.flowerCoins = this.pill(250, 'flower_coin', 228);
        this.refresh();
    }

    private pill(x: number, icon: IconName, w: number): Label {
        const n = box(this.node, 'pill', x, -52, w, 56);
        paint(box(n, 'bg'), (pen) => {
            pen.roundRect(-w / 2, -28, w, 56, 28);
            pen.fill(C.white);
            pen.stroke(C.line, 3);
            drawIcon(pen, icon, -w / 2 + 30, 0, 19);
        });
        return text(n, '', 22, 1, { size: 26, bold: true, fit: w - 76 });
    }

    /** 服务端开了开发工具才显示快进按钮 */
    setDevTools(on: boolean): void {
        this.devButton.active = on;
    }

    refresh(): void {
        const s = this.game.state;
        if (!s) {
            return;
        }
        this.level.string = String(s.level);
        this.name.string = this.game.account ? this.game.account.nickname : '';
        const need = s.xp_to_next;
        const ratio = need ? Math.min(1, s.xp / need) : 1;
        this.xpText.string = need ? `${formatNumber(s.xp)} / ${formatNumber(need)}` : '已满级';
        const step = Math.round(ratio * 100);
        if (step !== this.xpDrawn) {
            this.xpDrawn = step;
            paint(this.xpBar, (pen) => {
                pen.roundRect(0, -13, 260, 26, 13);
                pen.fill(C.creamDark);
                if (ratio > 0.02) {
                    pen.roundRect(2, -11, Math.max(22, 256 * ratio), 22, 11);
                    pen.fill('#8fd0ff');
                }
            });
        }
        this.coins.string = formatNumber(s.coins);
        this.flowerCoins.string = formatNumber(s.flower_coins);
        this.tick();
    }

    /** 每秒调：水会自己恢复 */
    tick(): void {
        const config = this.game.config;
        if (!this.game.state || !config) {
            return;
        }
        const next = this.game.nextWaterIn();
        const amount = `${this.game.waterNow()}/${config.rules.water_max}`;
        this.water.string = next === null ? amount : `${amount}  ${formatCountdown(next)}`;
    }
}

export interface OrdersHost {
    onOrderComplete(slot: number): void;
    onOrderReject(slot: number): void;
}

interface OrderCard {
    root: Node;
    /** 现在显示的内容，变了才重建 */
    key: string;
    countdown: Label | null;
}

/** 三张订单 */
export class OrdersBar {
    readonly node: Node;
    private cards: OrderCard[] = [];
    private cardW: number;
    private cardH = ORDERS_HEIGHT - 16;

    constructor(
        parent: Node,
        w: number,
        private game: Game,
        private host: OrdersHost,
    ) {
        this.node = box(parent, 'orders', 0, 0, w, ORDERS_HEIGHT);
        this.cardW = Math.floor((w - 40) / 3);
        for (let i = 0; i < 3; i++) {
            const root = box(this.node, 'order' + i, (i - 1) * (this.cardW + 10), 0, this.cardW, this.cardH);
            this.cards.push({ root, key: '', countdown: null });
        }
        this.refresh();
    }

    refresh(): void {
        const s = this.game.state;
        if (!s) {
            return;
        }
        s.orders.forEach((slot, i) => {
            const card = this.cards[i];
            if (!card) {
                return;
            }
            const key = this.keyOf(slot);
            if (key !== card.key) {
                card.key = key;
                this.build(card, slot, i);
            }
        });
        this.tick();
    }

    /** 每秒调：新订单的倒计时 */
    tick(): void {
        const s = this.game.state;
        if (!s) {
            return;
        }
        s.orders.forEach((slot, i) => {
            const card = this.cards[i];
            if (card && card.countdown && slot.state === 'cooling') {
                card.countdown.string = formatCountdown(Math.max(0, slot.ready_at - this.game.now()));
            }
        });
    }

    private keyOf(slot: OrderSlot): string {
        if (slot.state === 'cooling') {
            return 'cooling:' + slot.ready_at;
        }
        const have = slot.items.map((it) => Math.min(999, this.game.stock(it.flower_id))).join(',');
        return 'open:' + slot.created_at + ':' + have;
    }

    private build(card: OrderCard, slot: OrderSlot, index: number): void {
        const { cardW: w, cardH: h } = this;
        card.root.destroyAllChildren();
        card.countdown = null;
        const open = slot.state === 'open';
        paint(box(card.root, 'bg'), (pen) => {
            pen.roundRect(-w / 2, -h / 2, w, h, 24);
            pen.fill(open ? '#fff8ecf5' : '#fff8ecb0');
            pen.stroke(C.line, 4);
        });
        if (slot.state === 'cooling') {
            text(card.root, '新订单马上到', 0, 22, { size: 24, color: C.inkSoft });
            card.countdown = text(card.root, '', 0, -22, { size: 32, bold: true, color: C.inkSoft });
            return;
        }
        // 要的花：图标，下面是「有几朵/要几朵」
        const n = slot.items.length;
        const gap = Math.min(76, (w - 24) / n);
        slot.items.forEach((item, k) => {
            const x = (k - (n - 1) / 2) * gap;
            const have = this.game.stock(item.flower_id);
            shape(card.root, 'item', x, 62, (pen) => {
                pen.circle(0, 0, 30);
                pen.fill(C.white);
                pen.stroke(have >= item.qty ? C.green : C.line, 3);
                drawFlowerHead(pen, item.flower_id, 0, 0, 20);
            });
            text(card.root, `${Math.min(have, 999)}/${item.qty}`, x, 16, {
                size: 22,
                bold: true,
                color: have >= item.qty ? C.greenDark : C.red,
            });
        });
        // 报酬
        const reward = box(card.root, 'reward', 0, -20);
        paint(reward, (pen) => {
            drawIcon(pen, 'coin', -w / 2 + 34, 0, 13);
            drawIcon(pen, 'flower_coin', 14, 0, 13);
        });
        text(card.root, formatNumber(slot.reward.coins), -w / 2 + 54, -19, { size: 22, align: 'left', bold: true });
        text(card.root, formatNumber(slot.reward.flower_coins), 34, -19, { size: 22, align: 'left', bold: true });
        // 交付和拒绝
        const can = this.game.canComplete(slot);
        new TextButton(card.root, '交付', -34, -72, w - 100, 60, can ? 'green' : 'grey', () => this.host.onOrderComplete(index), 26);
        const reject = box(card.root, 'reject', w / 2 - 40, -72, 60, 60);
        shape(reject, 'icon', 0, 0, (pen) => {
            pen.circle(0, 0, 28);
            pen.fill(C.creamDark);
            drawIcon(pen, 'close', 0, 0, 14);
        });
        clickable(reject, () => this.host.onOrderReject(index));
    }
}

export interface NavHost {
    onOpenSeeds(): void;
    onOpenWarehouse(): void;
    onOpenStars(): void;
    onToggleShovel(): void;
}

/** 最下面的一排按钮：种子、仓库、升星、铲除 */
export class NavBar {
    readonly node: Node;
    private seedIcon: Node;
    private seedLabel: Label;
    private shovelBg: Node;
    private shovelLabel: Label;
    private seedDrawn = '?';
    private buttonW: number;

    constructor(parent: Node, w: number, host: NavHost) {
        this.node = box(parent, 'nav', 0, 0, w, NAV_HEIGHT);
        paint(box(this.node, 'bg'), (pen) => {
            pen.roundRect(-w / 2 - 20, -NAV_HEIGHT / 2 - 40, w + 40, NAV_HEIGHT + 40, 30);
            pen.fill('#fff8eceb');
            pen.stroke(C.line, 4);
        });
        this.buttonW = Math.floor((w - 50) / 4);
        const seed = this.button(0, '种子', () => host.onOpenSeeds());
        this.seedIcon = box(seed, 'icon', 0, 16);
        this.seedLabel = seed.getChildByName('label')!.getComponent(Label)!;
        const bag = this.button(1, '仓库', () => host.onOpenWarehouse());
        shape(bag, 'icon', 0, 16, (pen) => drawIcon(pen, 'bag', 0, 0, 24));
        const star = this.button(2, '升星', () => host.onOpenStars());
        shape(star, 'icon', 0, 16, (pen) => drawIcon(pen, 'star', 0, 0, 26));
        const shovel = this.button(3, '铲除', () => host.onToggleShovel());
        shape(shovel, 'icon', 0, 16, (pen) => drawIcon(pen, 'shovel', 0, 0, 24));
        this.shovelBg = shovel.getChildByName('bg')!;
        this.shovelLabel = shovel.getChildByName('label')!.getComponent(Label)!;
        this.setSeed(null, '');
        this.setShovel(false);
    }

    private button(i: number, label: string, onClick: () => void): Node {
        const w = this.buttonW;
        const n = box(this.node, 'button', (i - 1.5) * (w + 10), 0, w, NAV_HEIGHT - 20);
        this.drawButton(box(n, 'bg'), false);
        const l = text(n, label, 0, -34, { size: 24, bold: true, fit: w - 12 });
        l.node.name = 'label';
        clickable(n, onClick);
        return n;
    }

    private drawButton(bg: Node, active: boolean): void {
        const w = this.buttonW;
        const h = NAV_HEIGHT - 20;
        paint(bg, (pen) => {
            pen.roundRect(-w / 2, -h / 2, w, h, 22);
            pen.fill(active ? C.orange : C.white);
            pen.stroke(active ? C.orangeDark : C.line, 3);
        });
    }

    /** 现在选的是哪种种子 */
    setSeed(flowerId: string | null, name: string): void {
        const key = flowerId || '';
        if (key === this.seedDrawn) {
            return;
        }
        this.seedDrawn = key;
        this.seedLabel.string = flowerId ? name : '选种子';
        paint(this.seedIcon, (pen) => {
            if (flowerId) {
                drawFlowerHead(pen, flowerId, 0, 0, 22);
            } else {
                drawIcon(pen, 'seed', 0, 0, 24);
            }
        });
    }

    /** 铲除模式开着的时候按钮变成橙色 */
    setShovel(on: boolean): void {
        this.drawButton(this.shovelBg, on);
        this.shovelLabel.string = on ? '铲除中' : '铲除';
        this.shovelLabel.color = color(on ? C.white : C.ink);
    }
}
