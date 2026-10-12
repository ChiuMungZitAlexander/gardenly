// 花园周围常驻的界面：上面的状态栏、下面的三张订单和一排按钮。

import { Label, Node } from 'cc';
import { IconName, drawIcon } from '../art/SceneArt';
import { art } from '../art/Sprites';
import { Game, formatCountdown, formatNumber } from '../game/Game';
import { Arrangement, OrderSlot } from '../game/Types';
import { C, TextButton, box, clickable, paint, picture, shape, text } from '../ui/Kit';
import { arrangementIcon } from './PanelKit';

/** 状态栏的高度 */
export const HUD_HEIGHT = 196;
/** 订单栏的高度 */
export const ORDERS_HEIGHT = 254;
/** 底部按钮栏的高度 */
export const NAV_HEIGHT = 160;

/** 图集和代码绘制的后备图共用同一显示尺寸。 */
function iconAt(parent: Node, icon: IconName, x: number, y: number, size: number): void {
    const frame = art('icons/' + (icon === 'water' ? 'drop' : icon));
    if (frame) {
        picture(parent, icon, x, y, frame, size, size);
    } else {
        shape(parent, icon, x, y, (pen) => drawIcon(pen, icon, 0, 0, size * 0.42));
    }
}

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
    private refill: Label;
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
        // 资源排在同一行，不铺整块顶栏，留出花坊的屋檐。
        this.water = this.pill(-235, 'water', 246);
        this.refill = text(this.node, '', -162, 53, { size: 22, bold: true, color: C.greenDark, fit: 70 });
        this.coins = this.pill(16, 'coin', 212);
        this.flowerCoins = this.pill(252, 'flower_coin', 212);

        const profile = box(this.node, 'profile', -312, -36, 108, 108);
        clickable(profile, () => host.onOpenMe());
        picture(profile, 'frame', 0, 0, art('ui/portrait'), 108, 108);
        picture(profile, 'bird', 5, 3, art('icons/bird'), 82, 82);
        shape(profile, 'level', 34, -34, (pen) => {
            pen.circle(0, 0, 23);
            pen.fill('#9b5228');
            pen.circle(0, 1, 21);
            pen.fill('#ffce60');
            pen.stroke('#fff4bb', 2.5);
        });
        this.level = text(profile, '', 34, -32, { size: 25, bold: true, fit: 35 });
        this.name = text(this.node, '', -242, -14, {
            size: 30, bold: true, align: 'left', fit: 265, color: '#fffde7', outline: '#66351e', outlineWidth: 4,
        });
        this.xpBar = box(this.node, 'xp', -240, -58);
        this.xpText = text(this.node, '', -125, -57, {
            size: 20, bold: true, fit: 210, color: C.white, outline: '#493723', outlineWidth: 2,
        });

        const me = box(this.node, 'me', 321, -34, 84, 84);
        shape(me, 'rim', 0, 0, (pen) => {
            pen.circle(0, -2, 35);
            pen.fill('#623924b0');
            pen.circle(0, 1, 34);
            pen.fill('#fff7dc');
            pen.stroke('#b9743c', 3);
        });
        iconAt(me, 'gear', 0, 1, 56);
        clickable(me, () => host.onOpenMe());
        this.devButton = box(this.node, 'dev', 230, -34, 78, 78);
        shape(this.devButton, 'icon', 0, 0, (pen) => {
            pen.circle(0, 0, 33);
            pen.fill('#6e559a');
            pen.stroke(C.cream, 3);
            drawIcon(pen, 'forward', 0, 0, 17);
        });
        clickable(this.devButton, () => host.onOpenDev());
        this.devButton.active = false;
        this.refresh();
    }

    private pill(x: number, icon: IconName, w: number): Label {
        const n = box(this.node, 'pill', x, 52, w, 56);
        shape(n, 'rim', 0, 0, (pen) => {
            pen.roundRect(-w / 2, -29, w, 52, 26);
            pen.fill('#643720a6');
            pen.roundRect(-w / 2, -24, w, 50, 25);
            pen.fill('#fff3d7');
            pen.stroke('#ad6534', 3);
            pen.roundRect(-w / 2 + 3, -20, w - 6, 43, 21);
            pen.stroke('#fffef0', 3);
        });
        iconAt(n, icon, -w / 2 + 20, 3, 62);
        return text(n, '', 21, 2, { size: 29, bold: true, fit: w - 68 });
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
                pen.roundRect(0, -14, 230, 28, 14);
                pen.fill('#704930');
                pen.stroke('#ffdf94', 3);
                if (step > 0) {
                    const width = Math.max(22, 224 * ratio);
                    pen.roundRect(3, -11, width, 22, 11);
                    pen.fill('#25af8d');
                    pen.roundRect(7, 1, width - 8, 7, 3.5);
                    pen.fill('#85ecd1');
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
        this.water.string = `${this.game.waterNow()}/${config.rules.water_max}`;
        this.water.node.setPosition(next === null ? 21 : -16, 2, 0);
        this.refill.string = next === null ? '' : formatCountdown(next);
    }
}

export interface OrdersHost {
    onOrderComplete(slot: number): void;
    onOrderReject(slot: number): void;
    /** 点了订单上的一种花艺：去插这种 */
    onOrderItem(arrangement: Arrangement): void;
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
    private cardH = ORDERS_HEIGHT - 12;
    private folded = false;
    private tab: Node;
    private arrow: Node;
    private ready: Node;

    constructor(
        parent: Node,
        w: number,
        private game: Game,
        private host: OrdersHost,
    ) {
        this.node = box(parent, 'orders', 0, 0, w, ORDERS_HEIGHT);
        this.cardW = Math.floor((w - 46) / 3);
        for (let i = 0; i < 3; i++) {
            const root = box(this.node, 'order' + i, (i - 1) * (this.cardW + 8), 0, this.cardW, this.cardH);
            this.cards.push({ root, key: '', countdown: null });
        }
        // 收起时留一枚签，订单仍照常刷新。
        this.tab = box(this.node, 'orders-tab', 0, this.cardH / 2 + 20, 190, 60);
        const tabArt = art('ui/teal');
        if (tabArt) {
            picture(this.tab, 'plate', 0, 0, tabArt, 184, 55);
        } else {
            shape(this.tab, 'plate', 0, 0, (pen) => {
                pen.roundRect(-92, -26, 184, 52, 25);
                pen.fill(C.greenDark);
            });
        }
        text(this.tab, '花艺订单', -1, 1, { size: 24, color: C.cream, bold: true });
        this.arrow = shape(this.tab, 'arrow', -65, 0, (pen) => {
            pen.moveTo(-7, 4);
            pen.lineTo(0, -3);
            pen.lineTo(7, 4);
            pen.stroke(C.cream, 4);
        });
        this.ready = shape(this.tab, 'ready', 80, 19, (pen) => {
            pen.circle(0, 0, 11);
            pen.fill(C.red);
            pen.stroke(C.cream, 3);
        });
        this.ready.active = false;
        clickable(this.tab, () => {
            this.folded = !this.folded;
            for (const card of this.cards) {
                card.root.active = !this.folded;
            }
            this.arrow.angle = this.folded ? 180 : 0;
            this.tab.setPosition(0, this.folded ? -this.cardH / 2 + 36 : this.cardH / 2 + 20, 0);
            this.refresh();
        });
        this.refresh();
    }

    refresh(): void {
        const s = this.game.state;
        if (!s) {
            return;
        }
        this.ready.active = this.folded && s.orders.some((slot) => this.game.canComplete(slot));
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
        // 库存变了、花或花瓶解锁了，卡片上的数和小锁都要跟着变
        const have = slot.items.map((it) => Math.min(999, this.game.arrangementStock(it.arrangement)) + (this.game.makeable(it.arrangement) ? '' : 'x')).join(',');
        return 'open:' + slot.created_at + ':' + have;
    }

    private build(card: OrderCard, slot: OrderSlot, index: number): void {
        const { cardW: w, cardH: h } = this;
        card.root.destroyAllChildren();
        card.countdown = null;
        const ticket = art('ui/ticket');
        if (ticket) {
            picture(card.root, 'ticket', 0, 0, ticket, w, h);
        } else {
            shape(card.root, 'paper', 0, 0, (pen) => {
                pen.roundRect(-w / 2, -h / 2, w, h, 24);
                pen.fill(C.cream);
                pen.stroke(C.line, 4);
            });
        }
        if (slot.state === 'cooling') {
            picture(card.root, 'glass', 0, 44, art('icons/speedup'), 74, 74);
            text(card.root, '新订单马上到', 0, -16, { size: 23, color: C.inkSoft });
            card.countdown = text(card.root, '', 0, -56, { size: 32, bold: true });
            return;
        }

        const n = slot.items.length;
        slot.items.forEach((item, k) => {
            const x = (k - (n - 1) / 2) * 94 - 3;
            const have = this.game.arrangementStock(item.arrangement);
            const enough = have >= item.qty;
            const icon = box(card.root, 'item', x, 53, 92, 96);
            arrangementIcon(icon, item.arrangement, 0, 0, n === 1 ? 46 : 41, enough ? C.green : C.line);
            if (!enough && !this.game.makeable(item.arrangement)) {
                shape(icon, 'lock', 31, -24, (pen) => {
                    pen.circle(0, 0, 16);
                    pen.fill(C.cream);
                    pen.stroke(C.line, 2);
                    drawIcon(pen, 'lock', 0, 0, 10);
                });
            }
            clickable(icon, () => this.host.onOrderItem(item.arrangement));
            text(card.root, Math.min(have, 999) + '/' + item.qty, x, 4, {
                size: 23, bold: true, color: enough ? C.greenDark : C.redDark, outline: C.cream, outlineWidth: 3,
            });
        });
        for (const currency of ['coin', 'flower_coin'] as const) {
            const x = currency === 'coin' ? -82 : 11;
            const amount = currency === 'coin' ? slot.reward.coins : slot.reward.flower_coins;
            iconAt(card.root, currency, x, -29, 33);
            text(card.root, formatNumber(amount), x + 20, -28, { size: 22, align: 'left', bold: true, fit: 63 });
        }

        // 缺货时直接打开缺少的花艺，避免点灰色交付按钮发出无效请求。
        const missing = slot.items.find((it) => this.game.arrangementStock(it.arrangement) < it.qty);
        new TextButton(card.root, missing ? '去插花' : '交付', -34, -74, w - 111, 49, missing ? 'plain' : 'green', () => {
            if (missing) {
                this.host.onOrderItem(missing.arrangement);
            } else {
                this.host.onOrderComplete(index);
            }
        }, 25);
        const reject = box(card.root, 'reject', 62, -74, 62, 60);
        shape(reject, 'icon', 0, 0, (pen) => {
            pen.circle(0, 0, 23);
            pen.fill('#f3d8ac');
            pen.stroke('#d6a362', 2);
            drawIcon(pen, 'close', 0, 0, 13);
        });
        clickable(reject, () => this.host.onOrderReject(index));
    }
}

export interface NavHost {
    onOpenSeeds(): void;
    onOpenWarehouse(): void;
    onOpenArrange(): void;
    onOpenMarket(): void;
    onOpenLevels(): void;
}

const NAV_BUTTONS = 5;

/** 最下面的一排按钮：种子、仓库、插花、市场、升级。种花和铲除都是直接点地块，不在这里 */
export class NavBar {
    readonly node: Node;
    private marketDot: Node;
    private buttonW: number;

    constructor(parent: Node, w: number, host: NavHost) {
        this.node = box(parent, 'nav', 0, 0, w, NAV_HEIGHT);
        this.buttonW = Math.floor((w - 20) / NAV_BUTTONS);
        this.button(0, '种子', 'seed', () => host.onOpenSeeds());
        this.button(1, '仓库', 'bag', () => host.onOpenWarehouse());
        this.button(2, '插花', 'vase', () => host.onOpenArrange());
        const market = this.button(3, '市场', 'stall', () => host.onOpenMarket());
        this.marketDot = shape(market, 'dot', 42, 55, (pen) => {
            pen.circle(0, 0, 12);
            pen.fill('#e8424b');
            pen.stroke(C.white, 3);
        });
        this.marketDot.active = false;
        this.button(4, '升级', 'star', () => host.onOpenLevels());
    }

    private button(i: number, label: string, icon: IconName, onClick: () => void): Node {
        const w = this.buttonW;
        const n = box(this.node, 'button', (i - 2) * w, 0, w, NAV_HEIGHT - 12);
        const main = icon === 'vase';
        iconAt(n, icon, 0, main ? 21 : 17, main ? 123 : 104);
        const plate = art(main ? 'ui/teal' : 'ui/label');
        if (plate) {
            picture(n, 'plate', 0, -40, plate, w - 12, 48);
        } else {
            shape(n, 'plate', 0, -40, (pen) => {
                pen.roundRect(-58, -22, 116, 44, 18);
                pen.fill(main ? C.greenDark : C.cream);
                pen.stroke(C.line, 3);
            });
        }
        text(n, label, main ? -5 : 0, -39, { size: 26, bold: true, color: main ? C.cream : C.ink });
        clickable(n, onClick);
        return n;
    }

    /** 市场上有没有卖出了等着收金币的 */
    setMarketDot(on: boolean): void {
        this.marketDot.active = on;
    }
}
