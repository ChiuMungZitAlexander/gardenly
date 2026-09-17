// 客户端手里的游戏数据：配置、服务端发来的最新状态、和服务器的时间差。
// 规则都在服务端，这里只做「显示用」的计算（倒计时、现在有多少水、哪些花能种），
// 算法照着 crates/engine 写，真正算数的是服务端的回复。

import { Account, Buff, FlowerDef, GameConfig, Grade, Millis, OrderSlot, PlayerState, StarCost } from './Types';

/** 一种花现在能不能种 */
export type FlowerStatus =
    | { kind: 'ok' }
    /** 等级不够 */
    | { kind: 'locked'; level: number }
    /** 等级够了，还要花花币解锁 */
    | { kind: 'purchasable'; cost: number }
    | { kind: 'upcoming' }
    | { kind: 'ended' };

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
                a.order_price - b.order_price ||
                (a.id < b.id ? -1 : 1)
            );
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
        if (s.level < f.unlock_level) {
            return { kind: 'locked', level: f.unlock_level };
        }
        const mine = s.flowers[id];
        if (f.unlock_cost > 0 && !(mine && mine.unlocked)) {
            return { kind: 'purchasable', cost: f.unlock_cost };
        }
        return { kind: 'ok' };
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

    /** 升下一星要多少；满星时为 null */
    nextStarCost(id: string): StarCost | null {
        const f = this.byId.get(id);
        if (!f) {
            return null;
        }
        return f.stars[this.buffs(id).length] || null;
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

    /** 仓库里的花够不够交这张订单 */
    canComplete(slot: OrderSlot): boolean {
        if (slot.state !== 'open') {
            return false;
        }
        return slot.items.every((item) => this.stock(item.flower_id) >= item.qty);
    }

    /** 开了升星没有 */
    starsOpen(): boolean {
        return !!this.state && !!this.config && this.state.level >= this.config.rules.star_level;
    }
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
