// 插花和市场的弹窗。

import { Label, Node } from 'cc';
import { drawIcon } from '../art/SceneArt';
import { arrangementKey, formatCountdown, formatDuration, formatNumber } from '../game/Game';
import { Arrangement, ArrangementStack, Sale, VaseDef } from '../game/Types';
import { C, TextButton, box, clickable, shape, text } from '../ui/Kit';
import { Popup, ScrollList, confirm } from '../ui/Popup';
import { Panel, PanelHost, amount, arrangementIcon, flowerIcon, panelHeight, rowBackground, vaseIcon } from './PanelKit';

/** 插花：选一个花瓶，三个槽位各选一朵花，插成花艺放进库存。还没到手的花瓶也在这里买 */
export class ArrangePanel implements Panel {
    readonly popup: Popup;
    private tabs: Node;
    private list: ScrollList;
    private bar: Node;
    private vaseId = '';
    /** 三个槽位现在各选了哪朵花 */
    private picks: string[] = [];
    /** 要插几个；0 = 还没动过，按「凑满一组还差几个」来 */
    private qty = 0;

    /** want：一打开就选好这种花艺（从订单点过来的时候） */
    constructor(
        private host: PanelHost,
        want?: Arrangement,
    ) {
        const h = panelHeight(host);
        this.popup = new Popup(host, '插花', 700, h);
        this.tabs = box(this.popup.body, 'tabs', 0, this.popup.top - 54);
        this.list = new ScrollList(this.popup.body, 0, -38, 660, h - 344);
        this.bar = box(this.popup.body, 'bar', 0, -h / 2 + 72);
        if (want && host.game.vase(want.vase_id)) {
            this.vaseId = want.vase_id;
            this.picks = want.flowers.slice();
        }
        this.refresh();
    }

    refresh(): void {
        const game = this.host.game;
        if (!game.state || !game.config) {
            return;
        }
        if (!game.vase(this.vaseId)) {
            const vases = game.vases();
            const first = vases.filter((v) => game.vaseStatus(v.id).kind === 'ok')[0] || vases[0];
            if (!first) {
                return;
            }
            this.choose(first);
        }
        this.drawTabs();
        this.drawBody();
        this.drawBar();
    }

    /** 换一个花瓶：每个槽位先选仓库里最多的那朵 */
    private choose(vase: VaseDef): void {
        const game = this.host.game;
        this.vaseId = vase.id;
        this.picks = vase.slots.map((slot) => slot.slice().sort((a, b) => game.stock(b) - game.stock(a))[0]);
        this.qty = 0;
    }

    private current(): Arrangement {
        return { vase_id: this.vaseId, flowers: this.picks };
    }

    /** 现在最多能插几个，和默认插几个 */
    private limits(): { max: number; qty: number } {
        const game = this.host.game;
        const a = this.current();
        const max = game.canArrange(a);
        const group = game.groupSize();
        const missing = group - (game.arrangementStock(a) % group);
        const qty = Math.max(0, Math.min(max, this.qty > 0 ? this.qty : missing));
        return { max, qty: max > 0 ? Math.max(1, qty) : 0 };
    }

    private drawTabs(): void {
        const game = this.host.game;
        this.tabs.destroyAllChildren();
        const vases = game.vases();
        const n = vases.length;
        const w = Math.floor((660 - 10 * (n - 1)) / n);
        vases.forEach((v, i) => {
            const status = game.vaseStatus(v.id);
            const selected = v.id === this.vaseId;
            const tab = box(this.tabs, 'tab', (i - (n - 1) / 2) * (w + 10), 0, w, 100);
            rowBackground(tab, w, 100, selected ? C.green : C.line, selected ? 6 : 3);
            vaseIcon(tab, v.id, -w / 2 + 48, 0, 36, status.kind !== 'ok');
            text(tab, v.name, -w / 2 + 92, 16, { size: 24, bold: true, align: 'left', fit: w - 100 });
            if (status.kind === 'ok') {
                text(tab, `售价 ${v.price_pct}%`, -w / 2 + 92, -18, { size: 20, color: C.inkSoft, align: 'left', fit: w - 100 });
            } else if (status.kind === 'locked') {
                text(tab, `${status.level} 级`, -w / 2 + 92, -18, { size: 20, color: C.inkSoft, align: 'left', fit: w - 100 });
            } else {
                text(tab, `${formatNumber(status.cost)} 花币`, -w / 2 + 92, -18, { size: 20, bold: true, color: C.orangeDark, align: 'left', fit: w - 100 });
            }
            clickable(tab, () => {
                if (v.id !== this.vaseId) {
                    this.choose(v);
                    this.refresh();
                }
            });
        });
    }

    private drawBody(): void {
        const game = this.host.game;
        const vase = game.vase(this.vaseId);
        if (!vase) {
            return;
        }
        const offset = this.list.offset;
        this.list.clear();
        const a = this.current();
        const group = game.groupSize();
        const stock = game.arrangementStock(a);

        // 上面：现在选的花艺长什么样、值多少
        const preview = box(this.list.content, 'preview', 0, -114, 650, 220);
        rowBackground(preview, 650, 220);
        arrangementIcon(preview, a, -215, 0, 96);
        text(preview, vase.name, -100, 70, { size: 30, bold: true, align: 'left' });
        text(preview, game.flowerNames(a), -100, 32, { size: 22, color: C.inkSoft, align: 'left', fit: 410 });
        const price = game.arrangementPrice(a);
        text(preview, `每个值 ${formatNumber(price)} 金币`, -100, -6, { size: 24, align: 'left' });
        text(preview, `一组 ${group} 个卖 ${formatNumber(game.groupPrice(a))} 金币`, -100, -40, { size: 24, align: 'left' });
        text(preview, `库存 ${formatNumber(stock)} 个`, -100, -76, { size: 24, bold: true, color: stock >= group ? C.greenDark : C.ink, align: 'left' });

        // 下面：三个槽位，每个槽位三朵花里选一朵
        vase.slots.forEach((slot, k) => {
            slot.forEach((id, j) => {
                const f = game.flower(id);
                const have = game.stock(id);
                const status = game.flowerStatus(id);
                const selected = this.picks[k] === id;
                const cell = box(this.list.content, 'cell', (j - 1) * 220, -240 - k * 150 - 70, 210, 140);
                rowBackground(cell, 210, 140, selected ? C.green : C.line, selected ? 6 : 3);
                flowerIcon(cell, id, 0, 30, 36, have === 0 && status.kind !== 'ok');
                text(cell, f ? f.name : id, 0, -22, { size: 22, bold: true, fit: 194 });
                let note = `有 ${formatNumber(have)} 朵`;
                let tint = have > 0 ? C.greenDark : C.red;
                if (have === 0 && status.kind === 'locked') {
                    note = `${status.level} 级解锁`;
                    tint = C.inkSoft;
                } else if (have === 0 && status.kind === 'purchasable') {
                    note = `${formatNumber(status.cost)} 花币解锁`;
                    tint = C.orangeDark;
                } else if (have === 0 && status.kind === 'needs_vase' && f && game.state) {
                    // 花瓶还没到手：先说清楚有了花瓶以后这朵花还要什么
                    tint = C.inkSoft;
                    if (game.state.level < f.unlock_level) {
                        note = `${f.unlock_level} 级解锁`;
                    } else if (f.unlock_cost > 0) {
                        note = `${formatNumber(f.unlock_cost)} 花币解锁`;
                    } else {
                        note = '有花瓶就能种';
                    }
                } else if (have === 0 && status.kind !== 'ok') {
                    note = '暂时种不了';
                    tint = C.inkSoft;
                }
                text(cell, note, 0, -50, { size: 20, color: tint, fit: 194 });
                clickable(cell, () => {
                    if (this.picks[k] !== id) {
                        this.picks[k] = id;
                        this.qty = 0;
                        this.refresh();
                    }
                });
            });
        });
        this.list.setContentHeight(240 + vase.slots.length * 150 + 8);
        this.list.restore(offset);
    }

    private drawBar(): void {
        const game = this.host.game;
        const s = game.state;
        const vase = game.vase(this.vaseId);
        this.bar.destroyAllChildren();
        if (!s || !vase) {
            return;
        }
        const status = game.vaseStatus(vase.id);
        if (status.kind === 'locked') {
            text(this.bar, `${status.level} 级才能拿到${vase.name}`, 0, 0, { size: 26, color: C.inkSoft });
            return;
        }
        if (status.kind === 'purchasable') {
            const cost = status.cost;
            const enough = s.flower_coins >= cost;
            amount(this.bar, 'flower_coin', `${formatNumber(s.flower_coins)}/${formatNumber(cost)}`, -300, 0, enough ? C.greenDark : C.red);
            new TextButton(this.bar, `买下${vase.name}`, 170, 0, 290, 84, enough ? 'orange' : 'grey', () => this.buy(vase, cost), 28);
            return;
        }
        const { max, qty } = this.limits();
        const step = (delta: number) => {
            if (max > 0) {
                this.qty = Math.max(1, Math.min(max, qty + delta));
                this.drawBar();
            }
        };
        new TextButton(this.bar, '−', -290, 0, 70, 76, 'plain', () => step(-1), 34);
        text(this.bar, String(qty), -215, 1, { size: 34, bold: true, fit: 76 });
        new TextButton(this.bar, '+', -140, 0, 70, 76, 'plain', () => step(1), 34);
        new TextButton(this.bar, '最多', -45, 0, 100, 76, 'plain', () => step(max), 26);
        new TextButton(this.bar, max > 0 ? `插 ${qty} 个` : '花不够', 190, 0, 250, 84, max > 0 ? 'green' : 'grey', () => this.arrange(qty), 30);
    }

    private async arrange(qty: number): Promise<void> {
        if (qty < 1) {
            this.host.toast('三个槽位选的花都要有，才能插');
            return;
        }
        const a = this.current();
        const reply = await this.host.call('arrange', { vase_id: a.vase_id, flowers: a.flowers, qty });
        if (reply.ok) {
            this.host.toast(`插好了 ${qty} 个，库存 ${formatNumber(this.host.game.arrangementStock(a))} 个`);
            this.qty = 0;
            if (this.popup.isOpen) {
                this.drawBar();
            }
        }
    }

    private buy(vase: VaseDef, cost: number): void {
        const s = this.host.game.state;
        if (!s || s.flower_coins < cost) {
            this.host.toast('花币不够，多交几张订单再来');
            return;
        }
        const message = `花 ${formatNumber(cost)} 花币买下「${vase.name}」。买了以后一直能用，它的花艺卖 ${vase.price_pct}% 的价钱。`;
        confirm(this.host, `买${vase.name}`, message, '买下', async () => {
            const reply = await this.host.call('unlock_vase', { vase_id: vase.id });
            if (reply.ok) {
                this.host.toast(`有${vase.name}了`);
            }
        });
    }
}

/** 市场：一个位子卖一组一样的花艺，过一段时间卖出，回来收金币。位子不够用金币买 */
export class MarketPanel implements Panel {
    readonly popup: Popup;
    private header: Node;
    private list: ScrollList;
    private countdowns: { slot: number; label: Label }[] = [];
    /** 上次画的时候每个位子是什么样；每秒比一次，变了（卖出了）就重画 */
    private drawn = '';

    constructor(private host: PanelHost) {
        const h = panelHeight(host);
        this.popup = new Popup(host, '市场', 700, h);
        this.header = box(this.popup.body, 'header', 0, this.popup.top - 30);
        this.list = new ScrollList(this.popup.body, 0, -60, 660, h - 222);
        this.refresh();
    }

    private stages(): string {
        const game = this.host.game;
        const s = game.state;
        return s ? s.market.map((_, i) => game.marketView(i).stage).join(',') : '';
    }

    refresh(): void {
        const game = this.host.game;
        const s = game.state;
        const config = game.config;
        if (!s || !config) {
            return;
        }
        const group = game.groupSize();
        const takes = formatDuration(config.rules.market_sale_seconds * 1000);
        this.header.destroyAllChildren();
        const hint = `${group} 个一样的花艺凑成一组上架\n${takes}后卖出，卖出了回来收金币`;
        text(this.header, hint, -310, 0, { size: 22, color: C.inkSoft, align: 'left' });
        amount(this.header, 'coin', formatNumber(s.coins), 210, 0);

        const offset = this.list.offset;
        this.list.clear();
        this.countdowns = [];
        this.drawn = this.stages();
        const rowH = 150;
        let y = -4;
        s.market.forEach((_, i) => {
            this.slotRow(i, y - rowH / 2, rowH);
            y -= rowH + 10;
        });
        if (s.next_market_slot) {
            const { number, cost } = s.next_market_slot;
            const enough = s.coins >= cost;
            const row = box(this.list.content, 'row', 0, y - rowH / 2, 650, rowH);
            rowBackground(row, 650, rowH);
            shape(row, 'icon', -262, 0, (pen) => {
                pen.circle(0, 0, 48);
                pen.fill('#ece6da');
                pen.stroke(C.line, 3);
                drawIcon(pen, 'lock', 0, 0, 20);
            });
            text(row, `第 ${number} 个市场位`, -200, 22, { size: 28, bold: true, align: 'left' });
            amount(row, 'coin', formatNumber(cost), -186, -22, enough ? C.greenDark : C.red);
            new TextButton(row, '买下', 244, 0, 136, 72, enough ? 'orange' : 'grey', () => this.buySlot(number, cost), 28);
            y -= rowH + 10;
        }
        this.list.setContentHeight(-y + 8);
        this.list.restore(offset);
        this.tick();
    }

    /** 每秒调：倒计时往下走；有一组刚卖出就重画 */
    tick(): void {
        if (this.stages() !== this.drawn) {
            this.refresh();
            return;
        }
        const game = this.host.game;
        for (const c of this.countdowns) {
            const v = game.marketView(c.slot);
            if (v.stage === 'selling') {
                c.label.string = `还要 ${formatCountdown(v.remainMs)}`;
            }
        }
    }

    private slotRow(i: number, y: number, h: number): void {
        const game = this.host.game;
        const v = game.marketView(i);
        const row = box(this.list.content, 'row', 0, y, 650, h);
        rowBackground(row, 650, h, v.stage === 'sold' ? C.green : C.line, v.stage === 'sold' ? 5 : 3);
        if (v.stage === 'empty') {
            shape(row, 'icon', -262, 0, (pen) => {
                pen.circle(0, 0, 48);
                pen.fill('#fdf3e3');
                pen.stroke(C.line, 3);
                drawIcon(pen, 'stall', 0, 0, 26);
            });
            text(row, `${i + 1} 号位 · 空着`, -200, 22, { size: 28, bold: true, align: 'left' });
            text(row, `放一组花艺（${game.groupSize()} 个）来卖`, -200, -22, { size: 22, color: C.inkSoft, align: 'left' });
            const ready = game.arrangements().some((a) => a.qty >= game.groupSize());
            new TextButton(row, '上架', 244, 0, 136, 72, ready ? 'green' : 'plain', () => this.pick(i), 28);
            return;
        }
        const vase = game.vase(v.arrangement.vase_id);
        arrangementIcon(row, v.arrangement, -262, 0, 54, v.stage === 'sold' ? C.green : C.line);
        text(row, `${vase ? vase.name : '花艺'} ×${v.qty}`, -196, 40, { size: 28, bold: true, align: 'left', fit: 330 });
        text(row, game.flowerNames(v.arrangement), -196, 4, { size: 20, color: C.inkSoft, align: 'left', fit: 330 });
        amount(row, 'coin', formatNumber(v.price), -182, -38);
        if (v.stage === 'sold') {
            text(row, '卖出了', -60, -37, { size: 24, bold: true, color: C.greenDark, align: 'left' });
            new TextButton(row, '收金币', 234, 0, 156, 76, 'green', () => this.collect(i), 28);
        } else {
            const label = text(row, '', -60, -37, { size: 24, color: C.inkSoft, align: 'left' });
            this.countdowns.push({ slot: i, label });
            new TextButton(row, '下架', 254, 0, 116, 64, 'plain', () => this.cancel(i, v.qty), 26);
        }
    }

    private pick(slot: number): void {
        pickArrangement(this.host, async (a) => {
            const reply = await this.host.call<{ price: number }>('market_list', { slot, vase_id: a.vase_id, flowers: a.flowers });
            if (reply.ok && reply.result) {
                const config = this.host.game.config;
                const takes = config ? formatDuration(config.rules.market_sale_seconds * 1000) : '';
                this.host.toast(`上架了，${takes}后卖出，能收 ${formatNumber(reply.result.price)} 金币`);
            }
        });
    }

    private async collect(slot: number): Promise<void> {
        const reply = await this.host.call<Sale>('market_collect', { slot });
        if (reply.ok && reply.result) {
            this.host.toast(`收到 ${formatNumber(reply.result.coins)} 金币，经验 +${formatNumber(reply.result.xp)}`);
        }
    }

    private cancel(slot: number, qty: number): void {
        const message = `还没卖出就下架的话，这 ${qty} 个花艺就作废了，一个金币也拿不到。`;
        confirm(
            this.host,
            '下架这一组',
            message,
            '下架',
            () => {
                this.host.call('market_cancel', { slot });
            },
            '再等等',
            'red',
        );
    }

    private buySlot(number: number, cost: number): void {
        const s = this.host.game.state;
        if (!s || s.coins < cost) {
            this.host.toast(`买第 ${number} 个市场位要 ${formatNumber(cost)} 金币，还差 ${formatNumber(cost - (s ? s.coins : 0))}`);
            return;
        }
        confirm(this.host, `买第 ${number} 个市场位`, `花 ${formatNumber(cost)} 金币多开一个市场位，可以同时多卖一组。`, '买下', () => {
            this.host.call('buy_market_slot');
        });
    }
}

/** 从库存里选一种花艺上架：够一组的排前面，贵的排前面 */
function pickArrangement(host: PanelHost, onPick: (a: ArrangementStack) => void): Popup {
    const game = host.game;
    const group = game.groupSize();
    const h = Math.min(900, panelHeight(host));
    const p = new Popup(host, '选一组上架', 680, h);
    const list = new ScrollList(p.body, 0, -40, 640, h - 150);
    const stacks = game.arrangements().sort((a, b) => {
        const ready = Number(b.qty >= group) - Number(a.qty >= group);
        return ready || game.groupPrice(b) - game.groupPrice(a) || (arrangementKey(a) < arrangementKey(b) ? -1 : 1);
    });
    const rowH = 140;
    stacks.forEach((a, i) => {
        const vase = game.vase(a.vase_id);
        const ready = a.qty >= group;
        const row = box(list.content, 'row', 0, -(i * (rowH + 10) + rowH / 2 + 4), 630, rowH);
        rowBackground(row, 630, rowH);
        arrangementIcon(row, a, -252, 0, 52, ready ? C.green : C.line);
        text(row, vase ? vase.name : '花艺', -188, 38, { size: 28, bold: true, align: 'left' });
        text(row, game.flowerNames(a), -188, 2, { size: 20, color: C.inkSoft, align: 'left', fit: 300 });
        text(row, `有 ${formatNumber(a.qty)} 个 · 一组卖 ${formatNumber(game.groupPrice(a))}`, -188, -36, { size: 22, align: 'left', fit: 300 });
        if (ready) {
            new TextButton(row, '上架', 236, 0, 130, 72, 'green', () => {
                p.close();
                onPick(a);
            }, 28);
        } else {
            text(row, `还差 ${group - a.qty} 个`, 236, 0, { size: 24, color: C.red });
        }
    });
    if (stacks.length === 0) {
        text(list.content, `还没有花艺。先去插花，攒够 ${group} 个一样的再来。`, 0, -110, { size: 26, color: C.inkSoft, wrap: 520 });
        new TextButton(list.content, '去插花', 0, -230, 240, 84, 'green', () => {
            p.close();
            host.openArrange();
        });
    }
    list.setContentHeight(stacks.length * (rowH + 10) + 8);
    return p;
}
