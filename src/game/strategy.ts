// 自动玩的决策：给定当前状态，下一步做什么。网页里的自动游戏和命令行模拟共用这一份。
// 玩法目标：收集齐所有花（已经下架、错过的不算）。
import type { FlowerDef } from '../flowers/catalog.ts';
import { flowerStatus, nextPlot, readyAt, type Game, type GameState } from './engine.ts';
import { effectiveGrowMs, harvestYield, MAX_STARS, nextStarCost, type Buff } from './stars.ts';

export type Move =
  | { type: 'harvest'; plot: number }
  | { type: 'plant'; plot: number; flowerId: string }
  | { type: 'unlock'; flowerId: string }
  | { type: 'buyPlot' }
  | { type: 'starUp'; flowerId: string }
  | { type: 'reroll'; flowerId: string; slot: number }
  | { type: 'resolveReroll'; replace: boolean }
  | { type: 'wait'; until: number }
  | { type: 'done' }
  | { type: 'stuck' };

/** 玩到什么时候算完：collect 收集齐；stars 收集齐且能种的花都满星；endless 一直玩（模拟用，靠时间上限停） */
export type Goal = 'collect' | 'stars' | 'endless';

/** 不是一直在线的玩家：这次玩到什么时候、下次什么时候再来 */
export interface Visit {
  sessionEnd: number;
  nextVisit: number;
}

export const profitPerHour = (f: FlowerDef) => ((f.sell_price - f.seed_cost) * 3600) / f.grow_seconds;

/**
 * 现在种下这朵花，每小时能赚多少。
 * 一直在线：就是成熟时间内的利润率。
 * 会下线：如果下线前长不好，要等下次上线才能收，所以按「到下次上线」的时间算。
 */
/** 现在种下这朵花要多少小时才能收：会下线的话，下线前长不好就要等到下次上线 */
function cycleHours(game: Game, state: GameState, f: FlowerDef, now: number, visit?: Visit): number {
  const grow = effectiveGrowMs(game, state, f.id);
  const cycle = visit && now + grow > visit.sessionEnd ? Math.max(grow, visit.nextVisit - now) : grow;
  return cycle / 3600_000;
}

function valuePerHour(game: Game, state: GameState, f: FlowerDef, now: number, visit?: Visit): number {
  return (harvestYield(game, state, f.id).coins - f.seed_cost) / cycleHours(game, state, f, now, visit);
}

const starsOf = (state: GameState, id: string) => state.stars[id]?.length ?? 0;

/** 能种的花（已经下架、错过的不算）是不是都收过了 */
export function isCollected(game: Game, state: GameState, now: number): boolean {
  return game.catalog.all().every((f) => state.harvested[f.id] || flowerStatus(game, state, f.id, now) === 'ended');
}

/** buff 有多好：一般就是等级；满星花身上的精华 buff 已经没用了，算 0 */
export function buffScore(state: GameState, flowerId: string, b: Buff): number {
  return b.type === 'essence' && starsOf(state, flowerId) >= MAX_STARS ? 0 : b.tier;
}

/** 升到满星还差多少精华 */
function essenceShort(game: Game, state: GameState, f: FlowerDef): number {
  const need = f.stars.slice(starsOf(state, f.id)).reduce((a, s) => a + s.essence, 0);
  return need - (state.essence[f.id] ?? 0);
}

/** 等级已经够、离上新不到这么久的新花，提前给它攒解锁钱 */
const UPCOMING_SAVE_MS = 2 * 24 * 3600_000;

/**
 * 要先留着的钱：能买的下一块地、能解锁的新花、等级已够且快上新的新花，取最贵的一项。
 * 升星、刷新只花这之外的钱；钱不到这个数也不为精华种花，先种最赚钱的（不然钱一来就花掉，新花一直解锁不了）。
 */
function savingFor(game: Game, state: GameState, now: number): number {
  const plot = nextPlot(game, state);
  const plotCost = plot && state.level >= plot.level ? plot.cost : 0;
  const unlocks = game.catalog.all().flatMap((f) => {
    const status = flowerStatus(game, state, f.id, now);
    const soon =
      status === 'upcoming' && state.level >= f.unlock_level && f.available_from.getTime() - now <= UPCOMING_SAVE_MS;
    return f.unlock_cost > 0 && (status === 'purchasable' || soon) ? [f.unlock_cost] : [];
  });
  return Math.max(plotCost, ...unlocks);
}

export function nextMove(game: Game, state: GameState, now: number, visit?: Visit, goal: Goal = 'collect'): Move {
  const { catalog } = game;
  const status = (f: FlowerDef) => flowerStatus(game, state, f.id, now);
  const canStar = state.level >= game.rules.starLevel;
  const saving = savingFor(game, state, now);

  // 1. 刷新出来的 buff 先决定换不换：比原来的好就换
  const pending = state.pendingReroll;
  if (pending) {
    const current = state.stars[pending.flowerId]?.[pending.slot];
    const better = !current || buffScore(state, pending.flowerId, pending.buff) > buffScore(state, pending.flowerId, current);
    return { type: 'resolveReroll', replace: better };
  }

  // 2. 熟了就收
  const ready = state.plots.findIndex((p) => p !== null && readyAt(game, p) <= now);
  if (ready >= 0) return { type: 'harvest', plot: ready };

  // 3. 目标达成就结束
  const collected = isCollected(game, state, now);
  if (goal === 'collect' && collected) return { type: 'done' };
  if (goal === 'stars' && collected && catalog.all().every((f) => status(f) !== 'ok' || starsOf(state, f.id) >= MAX_STARS)) {
    return { type: 'done' };
  }

  // 4. 有空地就种：没收过的花优先（凑图鉴）；到了升星等级、要留的钱也够了，种还差精华的花；否则种现在最赚钱的
  const empty = state.plots.findIndex((p) => p === null);
  if (empty >= 0) {
    const growing = state.plots.flatMap((p) => (p ? [p.flowerId] : []));
    const value = (f: FlowerDef) => valuePerHour(game, state, f, now, visit);
    const plantable = catalog
      .all()
      .filter((f) => status(f) === 'ok' && f.seed_cost <= state.coins)
      .sort((a, b) => value(b) - value(a));
    const newOne = plantable.find((f) => !state.harvested[f.id] && !growing.includes(f.id));
    if (newOne) return { type: 'plant', plot: empty, flowerId: newOne.id };

    if (canStar && state.coins >= saving) {
      // 还差精华、而且地里正在长的还不够补齐的花；挑每小时补得最快的（补齐比例 / 一轮要几小时）
      const progress = (f: FlowerDef) =>
        harvestYield(game, state, f.id).essence / essenceShort(game, state, f) / cycleHours(game, state, f, now, visit);
      const forEssence = plantable
        .filter((f) => {
          const short = essenceShort(game, state, f);
          const inGround = growing.filter((id) => id === f.id).length * harvestYield(game, state, f.id).essence;
          return starsOf(state, f.id) < MAX_STARS && short > inGround;
        })
        .sort((a, b) => progress(b) - progress(a) || value(b) - value(a));
      if (forEssence[0]) return { type: 'plant', plot: empty, flowerId: forEssence[0].id };
    }

    if (plantable[0]) return { type: 'plant', plot: empty, flowerId: plantable[0].id };
  }

  // 5. 地都种满了：先花钱解锁新花，再买地（先种再花钱，免得钱花光了地空着），再升星，最后用闲钱刷新
  if (empty < 0) {
    const unlock = catalog.all().find((f) => status(f) === 'purchasable' && f.unlock_cost <= state.coins);
    if (unlock) return { type: 'unlock', flowerId: unlock.id };
    const plot = nextPlot(game, state);
    if (plot && state.level >= plot.level && state.coins >= plot.cost) return { type: 'buyPlot' };

    if (canStar) {
      const spare = state.coins - saving;
      const star = catalog
        .all()
        .flatMap((f) => {
          const cost = nextStarCost(game, state, f.id);
          return cost && cost.coins <= spare && cost.essence <= (state.essence[f.id] ?? 0) ? [{ f, cost }] : [];
        })
        .sort((a, b) => a.cost.coins - b.cost.coins)[0];
      if (star) return { type: 'starUp', flowerId: star.f.id };

      const target = rerollTarget(game, state);
      if (target && state.coins - rerollReserve(game, state, now, saving) >= target.cost) {
        return { type: 'reroll', flowerId: target.flowerId, slot: target.slot };
      }
    }
  }

  // 6. 等最早的一块地成熟
  const times = state.plots.flatMap((p) => (p ? [readyAt(game, p)] : []));
  if (times.length > 0) return { type: 'wait', until: Math.min(...times) };
  return { type: 'stuck' };
}

/** 最值得刷的星位：分数最低的；已经 5 分（刷不出更好的）的不刷；一样低就挑刷新便宜的 */
function rerollTarget(game: Game, state: GameState) {
  const slots = game.catalog.all().flatMap((f) =>
    (state.stars[f.id] ?? []).flatMap((b, slot) => {
      const score = buffScore(state, f.id, b);
      return score >= 5 ? [] : [{ flowerId: f.id, slot, score, cost: f.reroll_cost }];
    }),
  );
  return slots.sort((a, b) => a.score - b.score || a.cost - b.cost)[0];
}

/** 刷新前要留着的钱：下一个最贵的星和要先留着的钱（解锁、买地）取大的，再加上每块地种一次最贵的种子 */
function rerollReserve(game: Game, state: GameState, now: number, saving: number): number {
  const ok = game.catalog.all().filter((f) => flowerStatus(game, state, f.id, now) === 'ok');
  const nextStar = Math.max(0, ...ok.map((f) => nextStarCost(game, state, f.id)?.coins ?? 0));
  const seed = Math.max(0, ...ok.map((f) => f.seed_cost));
  return Math.max(nextStar, saving) + state.plots.length * seed;
}
