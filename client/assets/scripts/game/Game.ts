// 客户端手里的游戏数据：配置、服务端发来的最新状态、和服务器的时间差。
// 规则都在服务端，这里只做「显示用」的计算（倒计时、现在有多少水、哪些花能种），
// 算法照着 crates/engine 写，真正算数的是服务端的回复。

import { Account, Arrangement, ArrangementStack, Buff, FlowerDef, GameConfig, Grade, LevelCost, Millis, OrderSlot, PlayerState, VaseDef } from './Types';

/** 一种花现在能不能种 */
export type FlowerStatus =
    | { kind: 'ok' }
    /** 等级不够 */
    | { kind: 'locked'; level: number }
    /** 等级够了，还要花花币解锁 */
    | { kind: 'purchasable'; cost: number }
    /** 能插它的花瓶还没到手；vase 是那个花瓶（配置里哪个花瓶都不收它时为 null） */
    | { kind: 'needs_vase'; vase: VaseDef | null }
    | { kind: 'upcoming' }
    | { kind: 'ended' };

/** 一个花瓶现在能不能用 */
export type VaseStatus =
    | { kind: 'ok' }
    | { kind: 'locked'; level: number }
    /** 等级够了，还要花花币买 */
    | { kind: 'purchasable'; cost: number };

/** 一个市场位现在的样子（卖出与否按服务器时间算好了） */
export type MarketView =
    | { stage: 'empty' }
    | { stage: 'selling'; arrangement: Arrangement; qty: number; price: number; remainMs: number }
    | { stage: 'sold'; arrangement: Arrangement; qty: number; price: number };

/** 一块地现在的样子（成熟与否按服务器时间算好了） */
export type PlotView =
    | { stage: 'empty' }
    | { stage: 'planted'; flowerId: string }
    | { stage: 'growing'; flowerId: string; progress: number; remainMs: number }
    | { stage: 'ripe'; flowerId: string };

export const GRADE_NAMES: Record<Grade, string> = { ding: '丁', bing: '丙', yi: '乙', jia: '甲', te: '特' };
const GRADE_ORDER: Grade[] = ['ding', 'bing', 'yi', 'jia', 'te'];

type Listener = () => void;

export class Game {
    config: GameConfig | null = null;
    state: PlayerState | null = null;
    account: Account | null = null;

    /** 服务器时间 − 本机时间 */
    private offset = 0;
    private byId = new Map<string, FlowerDef>();
    private sorted: FlowerDef[] = [];
    private vaseById = new Map<string, VaseDef>();
    private sortedVases: VaseDef[] = [];
    private listeners: Listener[] = [];

    /** 状态或配置变了就调；返回一个取消监听的函数 */
    onChange(fn: Listener): () => void {
        this.listeners.push(fn);
        return () => {
            this.listeners = this.listeners.filter((l) => l !== fn);
        };
    }

    private emit(): void {
        for (const fn of this.listeners.slice()) {
            fn();
        }
    }

    /** 服务器现在几点。倒计时都用它，不直接用本机时间 */
    now(): Millis {
        return Date.now() + this.offset;
    }

    setConfig(config: GameConfig): void {
        this.config = config;
        this.byId.clear();
        for (const f of config.flowers) {
            this.byId.set(f.id, f);
        }
        this.sorted = config.flowers.slice().sort((a, b) => {
            return (
                a.unlock_level - b.unlock_level ||
                GRADE_ORDER.indexOf(a.grade) - GRADE_ORDER.indexOf(b.grade) ||
                a.value - b.value ||
                (a.id < b.id ? -1 : 1)
            );
        });
        this.vaseById.clear();
        for (const v of config.vases) {
            this.vaseById.set(v.id, v);
        }
        this.sortedVases = config.vases.slice().sort((a, b) => {
            return a.unlock_level - b.unlock_level || a.unlock_cost - b.unlock_cost || (a.id < b.id ? -1 : 1);
        });
        this.emit();
    }

    /** 服务端发来了新状态：整个换掉 */
    applyState(state: PlayerState, serverNow: Millis): void {
        this.state = state;
        this.offset = serverNow - Date.now();
        this.emit();
    }

    /** 退出登录时清掉 */
    clear(): void {
        this.state = null;
        this.account = null;
    }

    flower(id: string): FlowerDef | undefined {
        return this.byId.get(id);
    }

    /** 按解锁等级排好的全部花（包括还没上线和已经下架的） */
    flowers(): FlowerDef[] {
        return this.sorted;
    }

    flowerStatus(id: string): FlowerStatus {
        const f = this.byId.get(id);
        const s = this.state;
        if (!f || !s) {
            return { kind: 'ended' };
        }
        const now = this.now();
        if (now < f.available_from) {
            return { kind: 'upcoming' };
        }
        if (f.available_until !== null && now >= f.available_until) {
            return { kind: 'ended' };
        }
        const vases = this.sortedVases.filter((v) => v.slots.some((slot) => slot.indexOf(id) >= 0));
        if (!vases.some((v) => this.vaseStatus(v.id).kind === 'ok')) {
            return { kind: 'needs_vase', vase: vases[0] || null };
        }
        if (s.level < f.unlock_level) {
            return { kind: 'locked', level: f.unlock_level };
        }
        const mine = s.flowers[id];
        if (f.unlock_cost > 0 && !(mine && mine.unlocked)) {
            return { kind: 'purchasable', cost: f.unlock_cost };
        }
        return { kind: 'ok' };
    }

    vase(id: string): VaseDef | undefined {
        return this.vaseById.get(id);
    }

    /** 按拿到的先后排好的全部花瓶 */
    vases(): VaseDef[] {
        return this.sortedVases;
    }

    /** 配置里没有的花瓶算「等级不够」，反正用不了 */
    vaseStatus(id: string): VaseStatus {
        const v = this.vaseById.get(id);
        const s = this.state;
        if (!v || !s) {
            return { kind: 'locked', level: 0 };
        }
        if (s.vases.indexOf(id) >= 0) {
            return { kind: 'ok' };
        }
        if (s.level < v.unlock_level) {
            return { kind: 'locked', level: v.unlock_level };
        }
        return v.unlock_cost > 0 ? { kind: 'purchasable', cost: v.unlock_cost } : { kind: 'ok' };
    }

    stock(id: string): number {
        const mine = this.state && this.state.flowers[id];
        return mine ? mine.stock : 0;
    }

    essence(id: string): number {
        const mine = this.state && this.state.flowers[id];
        return mine ? mine.essence : 0;
    }

    buffs(id: string): Buff[] {
        const mine = this.state && this.state.flowers[id];
        return mine ? mine.buffs : [];
    }

    /** 这种花现在几级；还没碰过的花是 1 级 */
    flowerLevel(id: string): number {
        const mine = this.state && this.state.flowers[id];
        return mine ? mine.level : 1;
    }

    /** 这种花升下一级要多少；满级时为 null */
    nextLevelCost(id: string): LevelCost | null {
        const f = this.byId.get(id);
        if (!f) {
            return null;
        }
        return f.level_costs[this.flowerLevel(id) - 1] || null;
    }

    /** 现在收获一次这种花得几朵（算上升级多收的） */
    harvestQty(id: string): number {
        const f = this.byId.get(id);
        if (!f || !this.config) {
            return 0;
        }
        const level = this.flowerLevel(id);
        return f.harvest_qty + this.config.rules.flower_bonus_levels.filter((l) => l <= level).length;
    }

    /** 这种花再往上升，最近的一个好处在几级、是什么；没有了为 null */
    nextLevelPerk(id: string): { level: number; star: boolean; bonus: boolean } | null {
        if (!this.config) {
            return null;
        }
        const rules = this.config.rules;
        const level = this.flowerLevel(id);
        const ahead = rules.flower_star_levels.concat(rules.flower_bonus_levels).filter((l) => l > level);
        if (ahead.length === 0) {
            return null;
        }
        const next = Math.min(...ahead);
        return { level: next, star: rules.flower_star_levels.indexOf(next) >= 0, bonus: rules.flower_bonus_levels.indexOf(next) >= 0 };
    }

    /** 一个 buff 的数值（精华和金币是「多几个」，时间是「缩短百分之几」） */
    buffValue(flowerId: string, buff: Buff): number {
        const f = this.byId.get(flowerId);
        return f ? f.buffs[buff.type][buff.tier - 1] : 0;
    }

    /** 现在浇水的话这种花要长多久（毫秒，算上时间 buff） */
    growMs(id: string): number {
        const f = this.byId.get(id);
        if (!f) {
            return 0;
        }
        let pct = 0;
        for (const b of this.buffs(id)) {
            if (b.type === 'grow') {
                pct += f.buffs.grow[b.tier - 1];
            }
        }
        return f.grow_seconds * 10 * (100 - pct);
    }

    /** 现在有几滴水（按恢复速度从上次的状态推算） */
    waterNow(): number {
        const s = this.state;
        if (!s || !this.config) {
            return 0;
        }
        if (s.next_water_at === null) {
            return s.water_now;
        }
        const now = this.now();
        if (now < s.next_water_at) {
            return s.water_now;
        }
        const regen = this.config.rules.water_regen_seconds * 1000;
        const gained = 1 + Math.floor((now - s.next_water_at) / regen);
        const max = Math.max(this.config.rules.water_max, s.water_now);
        return Math.min(max, s.water_now + gained);
    }

    /** 下一滴水还要多少毫秒；水满时为 null */
    nextWaterIn(): number | null {
        const s = this.state;
        if (!s || !this.config || s.next_water_at === null) {
            return null;
        }
        if (this.waterNow() >= this.config.rules.water_max) {
            return null;
        }
        const now = this.now();
        if (now < s.next_water_at) {
            return s.next_water_at - now;
        }
        const regen = this.config.rules.water_regen_seconds * 1000;
        return regen - ((now - s.next_water_at) % regen);
    }

    /** 第 i 块地现在的样子 */
    plotView(i: number): PlotView {
        const p = this.state && this.state.plots[i];
        if (!p || p.stage === 'empty') {
            return { stage: 'empty' };
        }
        if (p.stage === 'planted') {
            return { stage: 'planted', flowerId: p.flower_id };
        }
        const remain = p.watered_at + p.grow_ms - this.now();
        if (remain <= 0) {
            return { stage: 'ripe', flowerId: p.flower_id };
        }
        const progress = p.grow_ms > 0 ? 1 - remain / p.grow_ms : 1;
        return { stage: 'growing', flowerId: p.flower_id, progress: Math.max(0, Math.min(1, progress)), remainMs: remain };
    }

    /** 库存里的花艺，多的排前面 */
    arrangements(): ArrangementStack[] {
        const list = this.state ? this.state.arrangements.slice() : [];
        return list.sort((a, b) => b.qty - a.qty || (arrangementKey(a) < arrangementKey(b) ? -1 : 1));
    }

    /** 库存里这种花艺有几个 */
    arrangementStock(a: Arrangement): number {
        const key = arrangementKey(a);
        const found = this.state && this.state.arrangements.find((x) => arrangementKey(x) === key);
        return found ? found.qty : 0;
    }

    /** 一个花艺值多少金币：三朵花的价值之和 × 花瓶的百分比，四舍五入。花瓶或花对不上时为 0 */
    arrangementPrice(a: Arrangement): number {
        const vase = this.vaseById.get(a.vase_id);
        if (!vase) {
            return 0;
        }
        let sum = 0;
        for (let i = 0; i < vase.slots.length; i++) {
            const f = this.byId.get(a.flowers[i]);
            if (!f || vase.slots[i].indexOf(f.id) < 0) {
                return 0;
            }
            sum += f.value;
        }
        return Math.floor((sum * vase.price_pct + 50) / 100);
    }

    /** 市场上一组几个 */
    groupSize(): number {
        return this.config ? this.config.rules.market_group_size : 12;
    }

    /** 市场上一组的售价 */
    groupPrice(a: Arrangement): number {
        return this.arrangementPrice(a) * this.groupSize();
    }

    /** 仓库里的花现在够插几个这种花艺 */
    canArrange(a: Arrangement): number {
        if (this.vaseStatus(a.vase_id).kind !== 'ok' || this.arrangementPrice(a) === 0) {
            return 0;
        }
        return Math.min(...a.flowers.map((id) => this.stock(id)));
    }

    /** 这种花艺现在自己做不做得出来：花瓶到手了，三种花都能种 */
    makeable(a: Arrangement): boolean {
        return this.vaseStatus(a.vase_id).kind === 'ok' && a.flowers.every((id) => this.flowerStatus(id).kind === 'ok');
    }

    /** 花艺的叫法，比如「陶土瓶：白雏菊、紫三色堇、金向日葵」里冒号后面那段 */
    flowerNames(a: Arrangement): string {
        return a.flowers
            .map((id) => {
                const f = this.byId.get(id);
                return f ? f.name : '?';
            })
            .join('、');
    }

    /** 第 i 个市场位现在的样子 */
    marketView(i: number): MarketView {
        const slot = this.state && this.state.market[i];
        if (!slot || slot.state === 'empty') {
            return { stage: 'empty' };
        }
        const remain = slot.ready_at - this.now();
        if (remain <= 0) {
            return { stage: 'sold', arrangement: slot.arrangement, qty: slot.qty, price: slot.price };
        }
        return { stage: 'selling', arrangement: slot.arrangement, qty: slot.qty, price: slot.price, remainMs: remain };
    }

    /** 市场上有几组卖出了还没收 */
    soldCount(): number {
        const s = this.state;
        if (!s) {
            return 0;
        }
        const now = this.now();
        return s.market.filter((slot) => slot.state === 'listed' && slot.ready_at <= now).length;
    }

    /** 库存里的花艺够不够交这张订单 */
    canComplete(slot: OrderSlot): boolean {
        if (slot.state !== 'open') {
            return false;
        }
        return slot.items.every((item) => this.arrangementStock(item.arrangement) >= item.qty);
    }

    /** 玩家的等级够不够给花升级 */
    upgradesOpen(): boolean {
        return !!this.state && !!this.config && this.state.level >= this.config.rules.flower_upgrade_level;
    }
}

/** 两个花艺是不是同一种，比这个字符串 */
export function arrangementKey(a: Arrangement): string {
    return a.vase_id + ':' + a.flowers.join(',');
}

/** 12345 → 1.2万，够用就行 */
export function formatNumber(n: number): string {
    if (n >= 100000000) {
        return trimZero((n / 100000000).toFixed(1)) + '亿';
    }
    if (n >= 100000) {
        return trimZero((n / 10000).toFixed(1)) + '万';
    }
    return String(n);
}

function trimZero(s: string): string {
    return s.replace(/\.0$/, '');
}

/** 倒计时：59 → 0:59，3700 秒 → 1:01:40 */
export function formatCountdown(ms: number): string {
    const total = Math.max(0, Math.ceil(ms / 1000));
    const h = Math.floor(total / 3600);
    const m = Math.floor((total % 3600) / 60);
    const s = total % 60;
    const two = (n: number) => (n < 10 ? '0' + n : String(n));
    return h > 0 ? `${h}:${two(m)}:${two(s)}` : `${m}:${two(s)}`;
}

/** 时长的说法：60 秒 → 1 分钟，5400 秒 → 1 小时 30 分 */
export function formatDuration(ms: number): string {
    const total = Math.max(0, Math.round(ms / 1000));
    if (total < 60) {
        return `${total} 秒`;
    }
    const h = Math.floor(total / 3600);
    const m = Math.floor((total % 3600) / 60);
    const s = total % 60;
    if (h > 0) {
        return m > 0 ? `${h} 小时 ${m} 分` : `${h} 小时`;
    }
    return s > 0 ? `${m} 分 ${s} 秒` : `${m} 分钟`;
}

/** buff 的说法，比如「精华 +3」「成熟快 12%」 */
export function buffText(type: Buff['type'], value: number): string {
    if (type === 'essence') {
        return `精华 +${value}`;
    }
    if (type === 'coins') {
        return `金币 +${value}`;
    }
    return `成熟快 ${value}%`;
}
