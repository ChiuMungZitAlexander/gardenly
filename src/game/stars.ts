// 升星：每种花用自己的精华 + 金币最多升 3 星，每星随机一个带等级的 buff；buff 可以花金币刷新。
// 纯 TypeScript，不碰页面；随机数由调用方传入（rng 返回 [0,1)），方便测试和模拟固定结果。
import type { FlowerDef } from '../flowers/catalog.ts';
import type { Game, GameState, Result } from './engine.ts';

export type Rng = () => number;
export const BUFF_TYPES = ['essence', 'coins', 'grow'] as const;
export type BuffType = (typeof BUFF_TYPES)[number];
/** tier 是 1–5 级 */
export interface Buff {
  type: BuffType;
  tier: number;
}
/** 刷新出来、等玩家决定换不换的 buff */
export interface PendingReroll {
  flowerId: string;
  /** 第几个星位（从 0 数） */
  slot: number;
  buff: Buff;
}
export type BuffResult = { ok: true; buff: Buff } | { ok: false; reason: string };

export const MAX_STARS = 3;
const TIERS = 5;

const fail = (reason: string) => ({ ok: false as const, reason });

/**
 * 随机一个 buff：第一次取随机数定类型（三种各 1/3），第二次按权重定等级。
 * 只在 ≥ minTier 的等级里抽，权重按比例重新分配（刷新时用：不会刷出更低的等级）。
 */
export function rollBuff(weights: readonly number[], minTier: number, rng: Rng): Buff {
  const type = BUFF_TYPES[Math.min(BUFF_TYPES.length - 1, Math.floor(rng() * BUFF_TYPES.length))]!;
  const allowed = weights.slice(minTier - 1, TIERS);
  let r = rng() * allowed.reduce((a, w) => a + w, 0);
  let tier = minTier;
  for (const w of allowed) {
    if (r < w) break;
    r -= w;
    tier++;
  }
  return { type, tier: Math.min(TIERS, tier) };
}

/** 这种花所有 buff 加起来：多掉几个精华、多拿几个金币、成熟时间缩短百分之几。花已经从配置里删掉就全是 0 */
export function buffTotals(game: Game, state: GameState, flowerId: string) {
  const totals = { essence: 0, coins: 0, growPct: 0 };
  const f = game.catalog.get(flowerId);
  if (!f) return totals;
  for (const b of state.stars[flowerId] ?? []) {
    const value = f.buffs[b.type][b.tier - 1] ?? 0;
    if (b.type === 'grow') totals.growPct += value;
    else totals[b.type] += value;
  }
  return totals;
}

/** 现在种下这种花要长多久（毫秒，已算上时间 buff） */
export function effectiveGrowMs(game: Game, state: GameState, flowerId: string): number {
  const f = game.catalog.get(flowerId);
  if (!f) return 0;
  return Math.round(f.grow_seconds * 1000 * (1 - buffTotals(game, state, flowerId).growPct / 100));
}

/** 收获一次能拿到多少（已算上金币、精华 buff） */
export function harvestYield(game: Game, state: GameState, flowerId: string) {
  const f = game.catalog.get(flowerId);
  if (!f) return { coins: 0, essence: 0, xp: 0 };
  const t = buffTotals(game, state, flowerId);
  return { coins: f.sell_price + t.coins, essence: f.essence + t.essence, xp: f.xp };
}

/** 升下一星要多少；已满星或没有这种花时为 null */
export function nextStarCost(game: Game, state: GameState, flowerId: string) {
  const f = game.catalog.get(flowerId);
  const have = state.stars[flowerId]?.length ?? 0;
  if (!f || have >= MAX_STARS) return null;
  return { ...f.stars[have]! };
}

export function starUp(game: Game, state: GameState, flowerId: string, rng: Rng): BuffResult {
  if (!game.catalog.get(flowerId)) return fail('没有这种花');
  if (state.level < game.rules.starLevel) return fail(`${game.rules.starLevel} 级开放升星`);
  const cost = nextStarCost(game, state, flowerId);
  if (!cost) return fail('已经满星了');
  if ((state.essence[flowerId] ?? 0) < cost.essence) return fail('精华不够');
  if (state.coins < cost.coins) return fail('金币不够');

  state.essence[flowerId] = (state.essence[flowerId] ?? 0) - cost.essence;
  state.coins -= cost.coins;
  const buff = rollBuff(game.rules.tierWeights, 1, rng);
  state.stars[flowerId] = [...(state.stars[flowerId] ?? []), buff];
  return { ok: true, buff };
}

/** 花金币刷新一个星位：刷出来的等级不低于原来的，先放着等玩家决定换不换 */
export function reroll(game: Game, state: GameState, flowerId: string, slot: number, rng: Rng): BuffResult {
  const f = game.catalog.get(flowerId);
  if (!f) return fail('没有这种花');
  if (state.level < game.rules.starLevel) return fail(`${game.rules.starLevel} 级开放升星`);
  if (state.pendingReroll) return fail('先决定上一次刷新的结果');
  const current = state.stars[flowerId]?.[slot];
  if (!current) return fail('这个星位还没有 buff');
  if (state.coins < f.reroll_cost) return fail('金币不够');

  state.coins -= f.reroll_cost;
  const buff = rollBuff(game.rules.tierWeights, current.tier, rng);
  state.pendingReroll = { flowerId, slot, buff };
  return { ok: true, buff };
}

/** 换上刷出来的 buff（replace），或者保留原来的；两种都会清掉候选 */
export function resolveReroll(state: GameState, replace: boolean): Result {
  const p = state.pendingReroll;
  if (!p) return fail('没有待选的 buff');
  const slots = state.stars[p.flowerId];
  if (replace && slots && p.slot < slots.length) slots[p.slot] = p.buff;
  state.pendingReroll = null;
  return { ok: true };
}

/** 「时间 −12%（3 级）」；withTier 为 false 时不带等级 */
export function describeBuff(f: FlowerDef, b: Buff, withTier = true): string {
  const v = f.buffs[b.type][b.tier - 1];
  const text = b.type === 'essence' ? `精华 +${v}` : b.type === 'coins' ? `金币 +${v}` : `时间 −${v}%`;
  return withTier ? `${text}（${b.tier} 级）` : text;
}

/** 可重复的随机数（mulberry32），模拟用 */
export function seededRng(seed: number): Rng {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
