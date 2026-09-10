// 不开网页，直接让自动玩的决策从头玩到收集齐，记录每个里程碑发生在什么时候。
import { buyPlot, createState, harvest, plant, unlockFlower, type Game, type GameState } from './engine.ts';
import { describeBuff, reroll, resolveReroll, seededRng, starUp } from './stars.ts';
import { isCollected, nextMove, type Goal, type Visit } from './strategy.ts';

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

/** 不是一直在线的玩家：白天每隔一段时间上线玩一会儿，晚上睡觉 */
export interface Schedule {
  /** 每隔多少分钟上线一次（从起床时间开始算） */
  everyMin: number;
  /** 每次玩几分钟 */
  sessionMin: number;
  /** 开局第一次玩几分钟 */
  firstSessionMin: number;
  /** 几点起床、几点睡（当地时间，小时；24 = 午夜） */
  wakeHour: number;
  sleepHour: number;
  /** 当地时区，用来算几点 */
  tzHours: number;
}

export interface Milestone {
  /** 游戏时间（绝对毫秒） */
  at: number;
  kind: 'level' | 'flower' | 'plot' | 'unlock' | 'star' | 'collected';
  text: string;
  level?: number;
  flowerId?: string;
  /** kind 为 star 时：升到了几星 */
  stars?: number;
}

export interface DaySnapshot {
  /** 第几天（开局那天是第 1 天），记录的是这天结束时的状态 */
  day: number;
  level: number;
  coins: number;
  plots: number;
  collected: number;
  /** 所有花的星数加起来 */
  stars: number;
  /** 这一天刷新了几次 */
  rerolls: number;
}

export interface SimResult {
  state: GameState;
  end: number;
  outcome: 'done' | 'stuck' | 'timeout';
  milestones: Milestone[];
  days: DaySnapshot[];
  /** 每次操作（收获、种、解锁、买地）发生的时间 */
  actionTimes: number[];
  harvests: number;
  rerolls: number;
}

export interface SimOptions {
  /** 不给就是一直在线 */
  schedule?: Schedule;
  maxMs?: number;
  tzHours?: number;
  /** 玩到什么时候：默认收集齐就停；endless 一直玩到 maxMs */
  goal?: Goal;
  /** 升星、刷新的随机数种子，同一个种子每次结果一样 */
  seed?: number;
}

/** t 之后（不含 t）下一次上线的时间 */
export function nextVisitAfter(t: number, s: Schedule): number {
  const tz = s.tzHours * HOUR;
  const midnight = Math.floor((t + tz) / DAY) * DAY - tz;
  for (let d = 0; d <= 1; d++) {
    for (let m = s.wakeHour * 60; m < s.sleepHour * 60; m += s.everyMin) {
      const v = midnight + d * DAY + m * MIN;
      if (v > t) return v;
    }
  }
  throw new Error('schedule has no visit times');
}

export function simulate(game: Game, start: number, options: SimOptions = {}): SimResult {
  const { schedule, maxMs = 60 * DAY, goal = 'collect', seed = 1 } = options;
  const rng = seededRng(seed);
  const tz = (schedule?.tzHours ?? options.tzHours ?? 8) * HOUR;
  const dayOf = (t: number) => Math.floor((t + tz) / DAY) - Math.floor((start + tz) / DAY) + 1;

  const state = createState(game, start);
  const r: SimResult = {
    state, end: start, outcome: 'timeout', milestones: [], days: [], actionTimes: [], harvests: 0, rerolls: 0,
  };
  let rerollsToday = 0;
  let collectedAt: number | undefined;
  const name = (id: string) => game.catalog.get(id)?.name ?? id;
  let now = start;
  let sessionEnd = schedule ? start + schedule.firstSessionMin * MIN : Infinity;
  let day = 1;

  const snapshot = (d: number) =>
    r.days.push({
      day: d,
      level: state.level,
      coins: state.coins,
      plots: state.plots.length,
      collected: Object.keys(state.harvested).length,
      stars: Object.values(state.stars).reduce((a, b) => a + b.length, 0),
      rerolls: rerollsToday,
    });

  for (let step = 0; step < 2_000_000; step++) {
    while (dayOf(now) > day) {
      snapshot(day++);
      rerollsToday = 0;
    }
    if (now - start > maxMs) break;

    const visit: Visit | undefined = schedule ? { sessionEnd, nextVisit: nextVisitAfter(sessionEnd, schedule) } : undefined;
    const move = nextMove(game, state, now, visit, goal);
    if (move.type !== 'wait' && move.type !== 'done' && move.type !== 'stuck') r.actionTimes.push(now);

    switch (move.type) {
      case 'harvest': {
        const id = state.plots[move.plot]!.flowerId;
        const level = state.level;
        harvest(game, state, move.plot, now);
        r.harvests++;
        if (state.harvested[id] === 1) r.milestones.push({ at: now, kind: 'flower', text: `首次收获 ${name(id)}`, flowerId: id });
        for (let l = level + 1; l <= state.level; l++) r.milestones.push({ at: now, kind: 'level', text: `升到 ${l} 级`, level: l });
        if (collectedAt === undefined && isCollected(game, state, now)) {
          collectedAt = now;
          r.milestones.push({ at: now, kind: 'collected', text: '收集齐' });
        }
        break;
      }
      case 'plant':
        plant(game, state, move.plot, move.flowerId, now);
        break;
      case 'unlock':
        unlockFlower(game, state, move.flowerId, now);
        r.milestones.push({ at: now, kind: 'unlock', text: `解锁 ${name(move.flowerId)}`, flowerId: move.flowerId });
        break;
      case 'starUp': {
        const got = starUp(game, state, move.flowerId, rng);
        if (!got.ok) throw new Error(`升星失败：${move.flowerId} ${got.reason}`);
        const n = state.stars[move.flowerId]!.length;
        const f = game.catalog.get(move.flowerId)!;
        r.milestones.push({
          at: now, kind: 'star', text: `${f.name} 升到 ${n} 星：${describeBuff(f, got.buff)}`, flowerId: f.id, stars: n,
        });
        break;
      }
      case 'reroll': {
        const got = reroll(game, state, move.flowerId, move.slot, rng);
        if (!got.ok) throw new Error(`刷新失败：${move.flowerId} ${got.reason}`);
        r.rerolls++;
        rerollsToday++;
        break;
      }
      case 'resolveReroll':
        resolveReroll(state, move.replace);
        break;
      case 'buyPlot':
        buyPlot(game, state);
        r.milestones.push({ at: now, kind: 'plot', text: `买第 ${state.plots.length} 块地` });
        break;
      case 'wait':
        if (schedule && move.until > sessionEnd) {
          now = nextVisitAfter(sessionEnd, schedule);
          sessionEnd = now + schedule.sessionMin * MIN;
        } else {
          now = move.until;
        }
        break;
      case 'done':
      case 'stuck':
        r.outcome = move.type;
        r.end = now;
        snapshot(day);
        return r;
    }
  }
  r.end = now;
  return r;
}
