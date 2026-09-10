// 核心玩法：种花 → 等成熟 → 收获拿金币和经验 → 升级解锁新花 → 买地。
// 纯 TypeScript，不碰页面；时间一律由调用方传入（毫秒），方便测试和快进。
import type { FlowerCatalog } from '../flowers/catalog.ts';
import { effectiveGrowMs, harvestYield, type Buff, type PendingReroll } from './stars.ts';

export interface Rules {
  startCoins: number;
  startPlots: number;
  maxPlots: number;
  /** 第 n 块地（从 1 数）的价格 */
  plotCost: (plotNumber: number) => number;
  /** 第 n 块地要几级才能买 */
  plotLevel: (plotNumber: number) => number;
  /** 从 level 升到 level+1 需要的经验 */
  xpToNext: (level: number) => number;
  /** 几级开放升星 */
  starLevel: number;
  /** buff 1–5 级的出现权重 */
  tierWeights: readonly number[];
}

export interface Game {
  catalog: FlowerCatalog;
  rules: Rules;
}

export interface Plot {
  flowerId: string;
  plantedAt: number;
  /** 种下时算好的成熟时间（毫秒，已算上时间 buff；之后升星、刷新不影响已经在长的花） */
  growMs: number;
}

export interface GameState {
  version: 3;
  coins: number;
  level: number;
  /** 当前等级内已攒的经验 */
  xp: number;
  plots: (Plot | null)[];
  /** 每种花累计收获次数，也就是图鉴 */
  harvested: Record<string, number>;
  /** 花金币解锁过的花（unlock_cost 为 0 的花不用解锁） */
  unlocked: string[];
  startedAt: number;
  /** 每种花攒的精华（只能升这种花自己） */
  essence: Record<string, number>;
  /** 每种花的 buff，按星位排；长度就是星数 */
  stars: Record<string, Buff[]>;
  /** 刷新出来、还没决定换不换的 buff；同一时间最多一个 */
  pendingReroll: PendingReroll | null;
}

export type Result = { ok: true } | { ok: false; reason: string };
/** ok 能种；locked 等级不够；purchasable 等级够了、还要花金币解锁；upcoming 还没上线；ended 已下架 */
export type FlowerStatus = 'ok' | 'locked' | 'purchasable' | 'upcoming' | 'ended' | 'unknown';

const OK: Result = { ok: true };
const fail = (reason: string): Result => ({ ok: false, reason });

const STATUS_REASON: Record<Exclude<FlowerStatus, 'ok'>, string> = {
  locked: '等级不够',
  purchasable: '还没解锁',
  upcoming: '还没上线',
  ended: '已经下架',
  unknown: '没有这种花',
};

export function createState(game: Game, now: number): GameState {
  return {
    version: 3,
    coins: game.rules.startCoins,
    level: 1,
    xp: 0,
    plots: Array.from({ length: game.rules.startPlots }, () => null),
    harvested: {},
    unlocked: [],
    startedAt: now,
    essence: {},
    stars: {},
    pendingReroll: null,
  };
}

/** 读存档：版本 3 原样用；版本 2 补上升星字段，在长的花按原来的成熟时间算。认不出来就返回 null */
export function migrateState(game: Game, raw: unknown): GameState | null {
  if (typeof raw !== 'object' || raw === null) return null;
  const s = raw as Omit<Partial<GameState>, 'version' | 'plots'> & { version?: number; plots?: unknown };
  if ((s.version !== 2 && s.version !== 3) || !Array.isArray(s.plots)) return null;
  const plots = (s.plots as (Partial<Plot> | null)[]).map((p) =>
    p ? { ...p, growMs: p.growMs ?? (game.catalog.get(p.flowerId ?? '')?.grow_seconds ?? 0) * 1000 } as Plot : null,
  );
  const stars = s.stars ?? {};
  // 候选 buff 对应的花已经从配置里删掉（或星位不在了）：页面上没有地方让玩家选，丢掉，免得以后一直不能刷新
  const p = s.pendingReroll;
  const pendingReroll = p && game.catalog.get(p.flowerId) && stars[p.flowerId]?.[p.slot] ? p : null;
  return {
    ...(s as Omit<GameState, 'version' | 'plots'>),
    version: 3,
    plots,
    essence: s.essence ?? {},
    stars,
    pendingReroll,
  };
}

/** 这种花现在能不能种；不能的话是什么原因 */
export function flowerStatus(game: Game, state: GameState, id: string, now: number): FlowerStatus {
  const f = game.catalog.get(id);
  if (!f) return 'unknown';
  if (now < f.available_from.getTime()) return 'upcoming';
  if (f.available_until && now >= f.available_until.getTime()) return 'ended';
  if (state.level < f.unlock_level) return 'locked';
  if (f.unlock_cost > 0 && !state.unlocked.includes(id)) return 'purchasable';
  return 'ok';
}

export function readyAt(_game: Game, plot: Plot): number {
  return plot.plantedAt + plot.growMs;
}

export function plant(game: Game, state: GameState, plotIndex: number, id: string, now: number): Result {
  if (plotIndex < 0 || plotIndex >= state.plots.length) return fail('没有这块地');
  if (state.plots[plotIndex]) return fail('这块地已经种了');
  const status = flowerStatus(game, state, id, now);
  if (status !== 'ok') return fail(STATUS_REASON[status]);
  const f = game.catalog.get(id)!;
  if (state.coins < f.seed_cost) return fail('金币不够');

  state.coins -= f.seed_cost;
  state.plots[plotIndex] = { flowerId: id, plantedAt: now, growMs: effectiveGrowMs(game, state, id) };
  return OK;
}

export function harvest(game: Game, state: GameState, plotIndex: number, now: number): Result {
  const plot = state.plots[plotIndex];
  if (!plot) return fail('这块地是空的');
  const f = game.catalog.get(plot.flowerId);
  if (f && now < readyAt(game, plot)) return fail('还没成熟');

  state.plots[plotIndex] = null;
  if (!f) return OK; // 配置里已经删掉的花：清掉这块地，什么也不给
  const got = harvestYield(game, state, f.id);
  state.coins += got.coins;
  state.essence[f.id] = (state.essence[f.id] ?? 0) + got.essence;
  state.harvested[f.id] = (state.harvested[f.id] ?? 0) + 1;
  state.xp += got.xp;
  while (state.xp >= game.rules.xpToNext(state.level)) {
    state.xp -= game.rules.xpToNext(state.level);
    state.level++;
  }
  return OK;
}

/** 花金币解锁一种花（要先到它的解锁等级） */
export function unlockFlower(game: Game, state: GameState, id: string, now: number): Result {
  const status = flowerStatus(game, state, id, now);
  if (status === 'ok') return fail('已经解锁了');
  if (status !== 'purchasable') return fail(STATUS_REASON[status]);
  const f = game.catalog.get(id)!;
  if (state.coins < f.unlock_cost) return fail('金币不够');
  state.coins -= f.unlock_cost;
  state.unlocked.push(id);
  return OK;
}

export interface NextPlot {
  /** 第几块地（从 1 数） */
  number: number;
  cost: number;
  /** 要几级才能买 */
  level: number;
}

/** 下一块地的价格和等级要求；地已经买满时为 null */
export function nextPlot(game: Game, state: GameState): NextPlot | null {
  if (state.plots.length >= game.rules.maxPlots) return null;
  const n = state.plots.length + 1;
  return { number: n, cost: game.rules.plotCost(n), level: game.rules.plotLevel(n) };
}

export function buyPlot(game: Game, state: GameState): Result {
  const next = nextPlot(game, state);
  if (!next) return fail('土地已经买满了');
  if (state.level < next.level) return fail(`${next.level} 级才能买`);
  if (state.coins < next.cost) return fail('金币不够');
  state.coins -= next.cost;
  state.plots.push(null);
  return OK;
}
