// 服务端发来的数据长什么样。和 README「游戏连接」、crates/engine 里的结构一一对应，
// 服务端改了字段这里也要跟着改。

/** Unix 毫秒 */
export type Millis = number;

/** 花的等级：丁、丙、乙、甲、特等 */
export type Grade = 'ding' | 'bing' | 'yi' | 'jia' | 'te';

export type BuffType = 'essence' | 'coins' | 'grow';

/** 一个星位上的 buff；tier 是 1 到 5 级 */
export interface Buff {
    type: BuffType;
    tier: number;
}

export interface StarCost {
    essence: number;
    coins: number;
}

/** 配置里的一种花 */
export interface FlowerDef {
    id: string;
    name: string;
    description: string;
    grade: Grade;
    /** 几级才能种（或才能用花币解锁） */
    unlock_level: number;
    /** 到等级后还要多少花币解锁；0 = 到等级就能种 */
    unlock_cost: number;
    /** 浇水后多久成熟（秒，没算时间 buff） */
    grow_seconds: number;
    harvest_qty: number;
    harvest_coins: number;
    order_price: number;
    xp: number;
    essence: number;
    asset: string;
    available_from: Millis;
    available_until: Millis | null;
    /** 升到 1、2、3 星各要多少 */
    stars: StarCost[];
    reroll_cost: number;
    /** 1 到 5 级 buff 的数值 */
    buffs: Record<BuffType, number[]>;
}

export interface Rules {
    start_coins: number;
    start_flower_coins: number;
    start_plots: number;
    max_plots: number;
    water_max: number;
    water_regen_seconds: number;
    water_per_plot: number;
    star_level: number;
    tier_weights: number[];
    order_cooldown_seconds: number;
    order_kind_weights: number[];
    order_harvests_min: number;
    order_harvests_max: number;
    order_flower_coins_pct: number;
    order_xp_pct: number;
}

/** GET /api/config 的内容 */
export interface GameConfig {
    version: number;
    rules: Rules;
    level_xp: number[];
    plot_costs: Record<string, number>;
    flowers: FlowerDef[];
}

export type Plot =
    | { stage: 'empty' }
    | { stage: 'planted'; flower_id: string; planted_at: Millis }
    | { stage: 'growing'; flower_id: string; planted_at: Millis; watered_at: Millis; grow_ms: number };

/** 玩家和一种花的关系；没碰过的花不在存档里 */
export interface PlayerFlower {
    unlocked: boolean;
    harvested: number;
    essence: number;
    stock: number;
    buffs: Buff[];
}

export interface OrderItem {
    flower_id: string;
    qty: number;
}

export interface Reward {
    coins: number;
    flower_coins: number;
    xp: number;
}

export type OrderSlot =
    | { state: 'open'; items: OrderItem[]; reward: Reward; created_at: Millis }
    | { state: 'cooling'; ready_at: Millis };

export interface PendingReroll {
    flower_id: string;
    slot: number;
    buff: Buff;
}

/** 服务端每次回复里带的完整状态 */
export interface PlayerState {
    coins: number;
    flower_coins: number;
    water: { amount: number; at: Millis };
    level: number;
    xp: number;
    plots: Plot[];
    flowers: Record<string, PlayerFlower>;
    pending_reroll: PendingReroll | null;
    orders: OrderSlot[];
    /** 服务端发出这条消息时的水量 */
    water_now: number;
    /** 下一滴水什么时候到；水满时为 null */
    next_water_at: Millis | null;
    /** 升到下一级要攒到多少经验；最高级时为 null */
    xp_to_next: number | null;
    /** 下一块能买的地；买满时为 null */
    next_plot: { number: number; cost: number } | null;
}

export interface Account {
    id: number;
    phone: string;
    nickname: string;
    avatar: string | null;
}

/** 收获一次得到的东西 */
export interface HarvestResult {
    qty: number;
    coins: number;
    essence: number;
    xp: number;
}

/** 一个操作的回复。ok 为 false 时 code 给程序看、msg 给玩家看 */
export interface Reply<T = unknown> {
    ok: boolean;
    result?: T;
    code?: string;
    msg?: string;
}

/** 服务端主动推的消息 */
export interface Push {
    push: string;
    server_now?: Millis;
    config_version?: number;
    account?: Account;
    state?: PlayerState;
    plots?: number[];
    slots?: number[];
    code?: string;
    msg?: string;
    min_client_version?: string;
}
