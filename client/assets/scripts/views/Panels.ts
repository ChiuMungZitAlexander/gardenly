// 各个弹窗：选种子（顺带解锁新花）、仓库、升星、我的、开发工具。

import { Node } from 'cc';
import { drawFlowerHead } from '../art/FlowerArt';
import { IconName, drawIcon } from '../art/SceneArt';
import { GRADE_NAMES, Game, buffText, formatDuration, formatNumber } from '../game/Game';
import { Buff, FlowerDef, Grade, Reply } from '../game/Types';
import { C, TextButton, box, shape, text } from '../ui/Kit';
import { Popup, PopupHost, ScrollList, confirm } from '../ui/Popup';

export interface PanelHost extends PopupHost {
    game: Game;
    /** 发一个操作；被拒绝时已经提示过玩家了 */
    call<T = unknown>(op: string, params?: Record<string, unknown>): Promise<Reply<T>>;
    toast(message: string): void;
}

/** 打开着的弹窗；状态变了 App 会调 refresh */
export interface Panel {
    popup: Popup;
    refresh(): void;
}

const GRADE_COLORS: Record<Grade, string> = { ding: '#8fbf6a', bing: '#5aa9e6', yi: '#a880f0', jia: '#ffa23a', te: '#f0625f' };

/** 圆底的花图标 */
function flowerIcon(parent: Node, flowerId: string, x: number, y: number, r: number, dim = false): Node {
    return shape(parent, 'flower', x, y, (pen) => {
        pen.circle(0, 0, r);
        pen.fill(dim ? '#ece6da' : '#e8f6e4');
        pen.stroke(C.line, 3);
        drawFlowerHead(pen, flowerId, 0, 0, r * 0.66);
    });
}

/** 等级的小标签，比如「丁」 */
function gradeChip(parent: Node, grade: Grade, x: number, y: number): void {
    shape(parent, 'grade', x, y, (pen) => {
        pen.roundRect(-20, -17, 40, 34, 10);
        pen.fill(GRADE_COLORS[grade]);
    });
    text(parent, GRADE_NAMES[grade], x, y + 1, { size: 22, bold: true, color: C.white });
}

/** 一个小图标加一个数 */
function amount(parent: Node, icon: IconName, value: string, x: number, y: number, tint = C.ink): void {
    shape(parent, 'icon', x, y, (pen) => drawIcon(pen, icon, 0, 0, 13));
    text(parent, value, x + 20, y + 1, { size: 24, bold: true, align: 'left', color: tint });
}

function rowBackground(parent: Node, w: number, h: number): void {
    shape(parent, 'bg', 0, 0, (pen) => {
        pen.roundRect(-w / 2, -h / 2, w, h, 20);
        pen.fill(C.white);
        pen.stroke(C.line, 3);
    });
}

function panelHeight(host: PopupHost): number {
    return Math.min(1040, host.h - 180);
}

/** 选种子：能种的花点「种这个」；等级够了还没解锁的，在这里用花币解锁 */
export class SeedPanel implements Panel {
    readonly popup: Popup;
    private list: ScrollList;
    private balance: Node;

    constructor(
        private host: PanelHost,
        private current: string | null,
        private onChoose: (flowerId: string) => void,
    ) {
        const h = panelHeight(host);
        this.popup = new Popup(host, '选种子', 700, h);
        this.balance = box(this.popup.body, 'balance', 0, this.popup.top - 14);
        this.list = new ScrollList(this.popup.body, 0, -44, 660, h - 190);
        this.refresh();
    }

    refresh(): void {
        const game = this.host.game;
        const s = game.state;
        if (!s) {
            return;
        }
        this.balance.destroyAllChildren();
        text(this.balance, '种子不要钱，选好以后点空地就能种', -310, 0, { size: 22, color: C.inkSoft, align: 'left' });
        amount(this.balance, 'flower_coin', formatNumber(s.flower_coins), 220, 0);

        const offset = this.list.offset;
        this.list.clear();
        const rowH = 132;
        const flowers = game.flowers().filter((f) => {
            const kind = game.flowerStatus(f.id).kind;
            return kind !== 'upcoming' && kind !== 'ended';
        });
        flowers.forEach((f, i) => this.row(f, -(i * (rowH + 10) + rowH / 2 + 4), rowH));
        this.list.setContentHeight(flowers.length * (rowH + 10) + 8);
        this.list.restore(offset);
    }

    private row(f: FlowerDef, y: number, h: number): void {
        const game = this.host.game;
        const status = game.flowerStatus(f.id);
        const row = box(this.list.content, 'row', 0, y, 650, h);
        rowBackground(row, 650, h);
        if (f.id === this.current && status.kind === 'ok') {
            shape(row, 'current', 0, 0, (pen) => {
                pen.roundRect(-325, -h / 2, 650, h, 20);
                pen.stroke(C.green, 6);
            });
        }
        flowerIcon(row, f.id, -262, 0, 48, status.kind === 'locked');
        text(row, f.name, -200, 28, { size: 30, bold: true, align: 'left' });
        gradeChip(row, f.grade, -200 + f.name.length * 31 + 30, 28);
        const grow = formatDuration(game.growMs(f.id));
        text(row, `成熟 ${grow} · 订单价 ${f.order_price}`, -200, -12, { size: 22, color: C.inkSoft, align: 'left' });
        text(row, `仓库 ${formatNumber(game.stock(f.id))} 朵`, -200, -42, { size: 22, color: C.inkSoft, align: 'left' });
        if (status.kind === 'ok') {
            new TextButton(row, '种这个', 234, 0, 156, 76, 'green', () => {
                this.popup.close();
                this.onChoose(f.id);
            }, 28);
        } else if (status.kind === 'purchasable') {
            const cost = status.cost;
            const enough = game.state!.flower_coins >= cost;
            new TextButton(row, '解锁', 234, 18, 156, 64, enough ? 'orange' : 'grey', () => this.unlock(f, cost), 26);
            amount(row, 'flower_coin', formatNumber(cost), 196, -36, enough ? C.ink : C.red);
        } else if (status.kind === 'locked') {
            shape(row, 'lock', 234, 16, (pen) => drawIcon(pen, 'lock', 0, 0, 16));
            text(row, `${status.level} 级解锁`, 234, -28, { size: 24, color: C.inkSoft });
        }
    }

    private unlock(f: FlowerDef, cost: number): void {
        const s = this.host.game.state;
        if (!s || s.flower_coins < cost) {
            this.host.toast('花币不够，多交几张订单再来');
            return;
        }
        confirm(this.host, `解锁${f.name}`, `花 ${formatNumber(cost)} 花币解锁「${f.name}」，以后可以一直种。`, '解锁', async () => {
            const reply = await this.host.call('unlock_flower', { flower_id: f.id });
            if (reply.ok) {
                this.host.toast(`解锁了${f.name}`);
            }
        });
    }
}

/** 仓库：每种花有几朵、攒了多少精华 */
export class WarehousePanel implements Panel {
    readonly popup: Popup;
    private list: ScrollList;

    constructor(private host: PanelHost) {
        const h = panelHeight(host);
        this.popup = new Popup(host, '仓库', 700, h);
        text(this.popup.body, '收获的花都在这里，交订单时从这里扣', 0, this.popup.top - 14, { size: 22, color: C.inkSoft });
        this.list = new ScrollList(this.popup.body, 0, -44, 660, h - 190);
        this.refresh();
    }

    refresh(): void {
        const game = this.host.game;
        const offset = this.list.offset;
        this.list.clear();
        const flowers = game.flowers().filter((f) => game.flowerStatus(f.id).kind === 'ok' || game.stock(f.id) > 0 || game.essence(f.id) > 0);
        const cellW = 210;
        const cellH = 230;
        flowers.forEach((f, i) => {
            const x = ((i % 3) - 1) * (cellW + 10);
            const y = -(Math.floor(i / 3) * (cellH + 10) + cellH / 2 + 4);
            const cell = box(this.list.content, 'cell', x, y, cellW, cellH);
            rowBackground(cell, cellW, cellH);
            flowerIcon(cell, f.id, 0, 56, 44);
            text(cell, f.name, 0, -10, { size: 26, bold: true, fit: cellW - 16 });
            text(cell, `${formatNumber(game.stock(f.id))} 朵`, 0, -46, { size: 26, bold: true, color: C.greenDark });
            amount(cell, 'essence', formatNumber(game.essence(f.id)), -30, -84, C.inkSoft);
        });
        if (flowers.length === 0) {
            text(this.list.content, '还没有花，先去种几朵吧', 0, -120, { size: 26, color: C.inkSoft });
        }
        this.list.setContentHeight(Math.ceil(flowers.length / 3) * (cellH + 10) + 8);
        this.list.restore(offset);
    }
}

/** 升星：用本花精华和金币给一种花升星，每颗星随机带一个 buff，可以花金币刷新 */
export class StarPanel implements Panel {
    readonly popup: Popup;
    private list: ScrollList;
    private header: Node;
    private resolving: Popup | null = null;

    constructor(private host: PanelHost) {
        const h = panelHeight(host);
        this.popup = new Popup(host, '升星', 700, h);
        this.header = box(this.popup.body, 'header', 0, this.popup.top - 14);
        this.list = new ScrollList(this.popup.body, 0, -44, 660, h - 190);
        this.refresh();
    }

    refresh(): void {
        const game = this.host.game;
        const s = game.state;
        const config = game.config;
        if (!s || !config) {
            return;
        }
        const open = game.starsOpen();
        this.header.destroyAllChildren();
        const hint = open ? '收获会掉这种花的精华，攒够了就能升星' : `${config.rules.star_level} 级开放升星，现在可以先攒精华`;
        text(this.header, hint, -310, 0, { size: 22, color: open ? C.inkSoft : C.red, align: 'left' });
        amount(this.header, 'coin', formatNumber(s.coins), 220, 0);

        const offset = this.list.offset;
        this.list.clear();
        const flowers = game.flowers().filter((f) => game.flowerStatus(f.id).kind === 'ok' || game.essence(f.id) > 0 || game.buffs(f.id).length > 0);
        let y = -4;
        for (const f of flowers) {
            const buffs = game.buffs(f.id);
            const h = buffs.length > 0 ? 226 : 150;
            this.row(f, y - h / 2, h, open);
            y -= h + 10;
        }
        this.list.setContentHeight(-y + 8);
        this.list.restore(offset);

        // 上一次刷新的结果还没决定：先决定
        if (s.pending_reroll && !this.resolving) {
            this.askResolve();
        }
    }

    private row(f: FlowerDef, y: number, h: number, open: boolean): void {
        const game = this.host.game;
        const s = game.state!;
        const buffs = game.buffs(f.id);
        const row = box(this.list.content, 'row', 0, y, 650, h);
        rowBackground(row, 650, h);
        const top = h / 2 - 75;
        flowerIcon(row, f.id, -262, top, 48);
        text(row, f.name, -200, top + 30, { size: 30, bold: true, align: 'left' });
        // 三颗星
        shape(row, 'stars', -200 + f.name.length * 31 + 30, top + 30, (pen) => {
            for (let i = 0; i < f.stars.length; i++) {
                drawIcon(pen, i < buffs.length ? 'star' : 'star_empty', i * 34, 0, 14);
            }
        });
        const cost = game.nextStarCost(f.id);
        const essence = game.essence(f.id);
        if (cost) {
            amount(row, 'essence', `${formatNumber(essence)}/${formatNumber(cost.essence)}`, -186, top - 14, essence >= cost.essence ? C.greenDark : C.inkSoft);
            amount(row, 'coin', formatNumber(cost.coins), 10, top - 14, s.coins >= cost.coins ? C.greenDark : C.inkSoft);
            const can = open && essence >= cost.essence && s.coins >= cost.coins;
            new TextButton(row, '升星', 244, top, 136, 72, can ? 'orange' : 'grey', () => this.starUp(f), 28);
        } else {
            amount(row, 'essence', formatNumber(essence), -186, top - 14, C.inkSoft);
            text(row, '已满星', 244, top, { size: 26, bold: true, color: C.orangeDark });
        }
        // 每颗星的 buff，点一下可以刷新
        buffs.forEach((buff, slot) => {
            const chip = box(row, 'buff', -214 + slot * 214, -h / 2 + 50, 204, 64);
            new TextButton(chip, this.buffLabel(f.id, buff), 0, 0, 204, 60, 'plain', () => this.reroll(f, slot, buff), 22);
        });
    }

    private buffLabel(flowerId: string, buff: Buff): string {
        return `${buffText(buff.type, this.host.game.buffValue(flowerId, buff))} · ${buff.tier}级`;
    }

    private async starUp(f: FlowerDef): Promise<void> {
        const reply = await this.host.call<Buff>('star_up', { flower_id: f.id });
        if (reply.ok && reply.result) {
            this.host.toast(`${f.name}升星了：${this.buffLabel(f.id, reply.result)}`);
        }
    }

    private reroll(f: FlowerDef, slot: number, buff: Buff): void {
        const message = `花 ${formatNumber(f.reroll_cost)} 金币刷新「${this.buffLabel(f.id, buff)}」。刷出来的等级不会比现在低，刷完可以选换不换。`;
        confirm(this.host, '刷新 buff', message, '刷新', async () => {
            await this.host.call('reroll', { flower_id: f.id, slot });
        });
    }

    /** 刷新出了新 buff：换上，还是保留原来的 */
    private askResolve(): void {
        const game = this.host.game;
        const pending = game.state && game.state.pending_reroll;
        if (!pending) {
            return;
        }
        const f = game.flower(pending.flower_id);
        const old = game.buffs(pending.flower_id)[pending.slot];
        const p = new Popup(this.host, '刷新结果', 600, 440, false);
        this.resolving = p;
        p.onClosed = () => {
            this.resolving = null;
        };
        text(p.body, f ? f.name : '', 0, 96, { size: 28, color: C.inkSoft });
        text(p.body, `原来：${old ? this.buffLabel(pending.flower_id, old) : ''}`, 0, 40, { size: 30 });
        text(p.body, `新的：${this.buffLabel(pending.flower_id, pending.buff)}`, 0, -16, { size: 32, bold: true, color: C.orangeDark });
        const decide = async (replace: boolean) => {
            p.close();
            await this.host.call('resolve_reroll', { replace });
        };
        new TextButton(p.body, '保留原来的', -140, -140, 240, 84, 'plain', () => decide(false), 28);
        new TextButton(p.body, '换上新的', 140, -140, 240, 84, 'green', () => decide(true), 28);
    }
}

export interface MeInfo {
    serverName: string;
    clientVersion: string;
    onLogout(): void;
}

/** 我的：账号信息和退出登录 */
export class MePanel implements Panel {
    readonly popup: Popup;

    constructor(host: PanelHost, info: MeInfo) {
        this.popup = new Popup(host, '我的', 620, 620);
        const body = this.popup.body;
        const account = host.game.account;
        const config = host.game.config;
        const lines: [string, string][] = [
            ['昵称', account ? account.nickname : ''],
            ['手机号', account ? account.phone : ''],
            ['服务器', info.serverName],
            ['客户端版本', info.clientVersion],
            ['数值版本', config ? String(config.version) : ''],
        ];
        lines.forEach(([label, value], i) => {
            const y = 170 - i * 64;
            text(body, label, -250, y, { size: 26, color: C.inkSoft, align: 'left' });
            text(body, value, 250, y, { size: 26, bold: true, align: 'right', fit: 330 });
            shape(body, 'line', 0, y - 32, (pen) => {
                pen.moveTo(-250, 0);
                pen.lineTo(250, 0);
                pen.stroke(C.line, 2);
            });
        });
        new TextButton(body, '退出登录', 0, -220, 400, 88, 'red', () => {
            this.popup.close();
            info.onLogout();
        });
    }

    refresh(): void {}
}

/** 开发工具：让服务端时间快进，不用干等花熟。服务端开了 DEV_TOOLS 才有 */
export class DevPanel implements Panel {
    readonly popup: Popup;

    constructor(private host: PanelHost) {
        this.popup = new Popup(host, '时间快进', 620, 560);
        const body = this.popup.body;
        text(body, '只有本地开发时能用。快进对这台服务器上的所有玩家生效，而且不能倒回去。', 0, 150, { size: 24, color: C.inkSoft, wrap: 540 });
        const steps: [string, number][] = [
            ['1 分钟', 60],
            ['10 分钟', 600],
            ['1 小时', 3600],
            ['8 小时', 28800],
        ];
        steps.forEach(([label, seconds], i) => {
            const x = i % 2 === 0 ? -140 : 140;
            const y = 20 - Math.floor(i / 2) * 110;
            new TextButton(body, label, x, y, 250, 88, 'orange', () => this.advance(label, seconds));
        });
        new TextButton(body, '关闭', 0, -210, 250, 80, 'plain', () => this.popup.close(), 28);
    }

    private async advance(label: string, seconds: number): Promise<void> {
        const reply = await this.host.call('dev_advance', { ms: seconds * 1000 });
        if (reply.ok) {
            this.host.toast(`时间快进了 ${label}`);
        }
    }

    refresh(): void {}
}

/** 收获时飘的那行字 */
export function harvestText(game: Game, flowerId: string, got: { qty: number; coins: number; essence: number; xp: number }): string {
    const f = game.flower(flowerId);
    const parts = [`${f ? f.name : '花'} +${got.qty}`];
    if (got.coins > 0) {
        parts.push(`金币 +${got.coins}`);
    }
    if (got.essence > 0) {
        parts.push(`精华 +${got.essence}`);
    }
    return parts.join('  ');
}
