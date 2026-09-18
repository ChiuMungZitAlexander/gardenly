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

/** 花升一级要的本花精华和金币 */
export interface LevelCost {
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
    /** 每次收获几朵（没算花升级多收的） */
    harvest_qty: number;
    harvest_coins: number;
    /** 一朵值多少金币，算进花艺的售价里 */
    value: number;
    xp: number;
    essence: number;
    asset: string;
    available_from: Millis;
    available_until: Millis | null;
    /** 从 1 级升到 2 级、2 级升到 3 级……各要多少 */
    level_costs: LevelCost[];
    reroll_cost: number;
    /** 1 到 5 级 buff 的数值 */
    buffs: Record<BuffType, number[]>;
}

/** 配置里的一个花瓶 */
export interface VaseDef {
    id: string;
    name: string;
    description: string;
    grade: Grade;
    /** 几级才能拿到（或才能用花币买） */
    unlock_level: number;
    /** 到等级后还要多少花币买；0 = 到等级就送 */
    unlock_cost: number;
    /** 花艺售价 = 三朵花的价值之和 × 这个百分比 */
    price_pct: number;
    /** 三个槽位各能插哪三种花 */
    slots: string[][];
    asset: string;
}

/** 一种花艺：哪个花瓶，三个槽位各插哪种花 */
export interface Arrangement {
    vase_id: string;
    flowers: string[];
}

export interface Rules {
    start_coins: number;
    start_flower_coins: number;
    start_plots: number;
    max_plots: number;
    water_max: number;
    water_regen_seconds: number;
    water_per_plot: number;
    /** 玩家几级才能给花升级 */
    flower_upgrade_level: number;
    flower_max_level: number;
    /** 花升到这几级各得一颗星 */
    flower_star_levels: number[];
    /** 花升到这几级，每次收获各多收 1 朵 */
    flower_bonus_levels: number[];
    tier_weights: number[];
    order_cooldown_seconds: number;
    order_kind_weights: number[];
    order_qty_min: number;
    order_qty_max: number;
    order_coins_pct: number;
    order_flower_coins_pct: number;
    order_xp_pct: number;
    order_locked_pct: number;
    /** 市场上一组是几个花艺 */
    market_group_size: number;
    /** 上架后多久卖出（秒） */
    market_sale_seconds: number;
    market_start_slots: number;
    market_slot_costs: number[];
    market_xp_pct: number;
}

/** GET /api/config 的内容 */
export interface GameConfig {
    version: number;
    rules: Rules;
    level_xp: number[];
    plot_costs: Record<string, number>;
    flowers: FlowerDef[];
    vases: VaseDef[];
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
    /** 这种花升到了几级，从 1 级开始 */
    level: number;
    /** 按星位排的 buff，长度就是星数 */
    buffs: Buff[];
}

/** 库存里的一种花艺和个数 */
export interface ArrangementStack extends Arrangement {
    qty: number;
}

/** 一个市场位：空着，或者上架了一组（ready_at 之后算卖出，等玩家收金币） */
export type MarketSlot =
    | { state: 'empty' }
    | { state: 'listed'; arrangement: Arrangement; qty: number; price: number; listed_at: Millis; ready_at: Millis };

/** 订单要的一种花艺和个数 */
export interface OrderItem {
    arrangement: Arrangement;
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
    /** 用花币买下的花瓶（到等级就送的不在这里） */
    vases: string[];
    /** 花艺库存；一个也没有的不在这里 */
    arrangements: ArrangementStack[];
    /** 市场位；长度就是已有的位子数 */
    market: MarketSlot[];
    /** 服务端发出这条消息时的水量 */
    water_now: number;
    /** 下一滴水什么时候到；水满时为 null */
    next_water_at: Millis | null;
    /** 升到下一级要攒到多少经验；最高级时为 null */
    xp_to_next: number | null;
    /** 下一块能买的地；买满时为 null */
    next_plot: { number: number; cost: number } | null;
    /** 下一个能买的市场位；买满时为 null */
    next_market_slot: { number: number; cost: number } | null;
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

/** 花升了一级：升到几级；这一级得了星的话，buff 是新星位上随机到的 */
export interface LevelUpResult {
    level: number;
    buff: Buff | null;
}

/** 收一组卖出的花艺拿到的东西 */
export interface Sale {
    coins: number;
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
