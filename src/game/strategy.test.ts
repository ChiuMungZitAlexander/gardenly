import { describe, expect, test } from 'vitest';
import { createState, flowerStatus, plant, type GameState } from './engine.ts';
import type { Buff } from './stars.ts';
import { nextMove } from './strategy.ts';
import { at, NOW, testGame } from './test-helpers.ts';

const game = testGame();
const flowerStatusOf = (s: GameState, id: string) => flowerStatus(game, s, id, NOW);
const fresh = () => createState(game, NOW);
const ALL_NOW = { fast: 1, mid: 1, limited: 1, sleepy: 1 }; // 现在能种的花都收过了

test('harvests a grown plot before anything else', () => {
  const s = fresh();
  plant(game, s, 1, 'fast', NOW);
  expect(nextMove(game, s, NOW + 10_000)).toEqual({ type: 'harvest', plot: 1 });
});

test('plants a flower it has never harvested before a better known one', () => {
  const s = fresh();
  s.harvested = { mid: 1, limited: 1, sleepy: 1 };
  expect(nextMove(game, s, NOW)).toEqual({ type: 'plant', plot: 0, flowerId: 'fast' });
});

test('does not plant a second copy of an unharvested flower that is already growing', () => {
  const s = fresh();
  s.harvested = { mid: 1, limited: 1, sleepy: 1 };
  plant(game, s, 0, 'fast', NOW);
  expect(nextMove(game, s, NOW)).toEqual({ type: 'plant', plot: 1, flowerId: 'mid' });
});

test('plants the most profitable flower per hour once everything is collected', () => {
  const s = fresh();
  s.harvested = { ...ALL_NOW };
  expect(nextMove(game, s, NOW)).toEqual({ type: 'plant', plot: 0, flowerId: 'mid' });
});

test('skips flowers it cannot afford', () => {
  const s = fresh();
  s.harvested = { ...ALL_NOW };
  s.coins = 1; // mid 要 2
  expect(nextMove(game, s, NOW)).toEqual({ type: 'plant', plot: 0, flowerId: 'fast' });
});

describe('a player who is not always online', () => {
  test('before leaving, plants the flower that earns most by the time they are back', () => {
    const s = fresh();
    s.harvested = { ...ALL_NOW };
    const visit = { sessionEnd: NOW + 5_000, nextVisit: NOW + 2 * 3600_000 };
    expect(nextMove(game, s, NOW, visit)).toEqual({ type: 'plant', plot: 0, flowerId: 'sleepy' });
  });

  test('while still playing, keeps planting quick flowers that finish before leaving', () => {
    const s = fresh();
    s.harvested = { ...ALL_NOW };
    const visit = { sessionEnd: NOW + 600_000, nextVisit: NOW + 2 * 3600_000 };
    expect(nextMove(game, s, NOW, visit)).toEqual({ type: 'plant', plot: 0, flowerId: 'mid' });
  });
});

test('buys a flower unlock when every plot is busy and it can afford it', () => {
  const s = fresh();
  s.level = 3;
  plant(game, s, 0, 'fast', NOW);
  plant(game, s, 1, 'fast', NOW);
  s.coins = 50;
  expect(nextMove(game, s, NOW)).toEqual({ type: 'unlock', flowerId: 'slow' });
});

test('buys a plot when every plot is busy and it can afford one', () => {
  const s = fresh();
  s.level = 2;
  plant(game, s, 0, 'fast', NOW);
  plant(game, s, 1, 'fast', NOW);
  s.coins = 300;
  expect(nextMove(game, s, NOW)).toEqual({ type: 'buyPlot' });
});

test('does not try to buy a plot its level does not allow', () => {
  const s = fresh();
  plant(game, s, 0, 'fast', NOW);
  plant(game, s, 1, 'fast', NOW);
  s.coins = 300;
  expect(nextMove(game, s, NOW)).toEqual({ type: 'wait', until: NOW + 10_000 });
});

test('waits until the first plot is grown when there is nothing else to do', () => {
  const s = fresh();
  plant(game, s, 0, 'mid', NOW);
  plant(game, s, 1, 'fast', NOW);
  expect(nextMove(game, s, NOW + 1_000)).toEqual({ type: 'wait', until: NOW + 10_000 });
});

test('is not done while a flower that will be released later is uncollected', () => {
  const s = fresh();
  s.harvested = { ...ALL_NOW, slow: 1 };
  expect(nextMove(game, s, NOW).type).not.toBe('done');
});

test('is done once every flower is collected, ignoring ones taken down before it got them', () => {
  const s = fresh();
  s.harvested = { fast: 1, mid: 1, slow: 1, future: 1, sleepy: 1 };
  expect(nextMove(game, s, at('2026-12-14T00:00:00+08:00'))).toEqual({ type: 'done' });
});

test('is stuck when nothing is growing and it cannot afford any seed', () => {
  const s = fresh();
  s.coins = 0;
  expect(nextMove(game, s, NOW)).toEqual({ type: 'stuck' });
});

// ---------- 升星和刷新（测试花 5 级开放升星） ----------

const buff = (type: Buff['type'], tier: number): Buff => ({ type, tier });
const maxed = (type: Buff['type'] = 'grow'): Buff[] => [buff(type, 5), buff(type, 5), buff(type, 5)];

test('plants a flower whose coin buffs make it the most profitable', () => {
  const s = fresh();
  s.harvested = { ...ALL_NOW };
  s.stars.fast = maxed('coins');
  expect(nextMove(game, s, NOW)).toEqual({ type: 'plant', plot: 0, flowerId: 'fast' });
});

describe('a waiting reroll', () => {
  test('is decided before anything else, keeping the better buff', () => {
    const s = fresh();
    plant(game, s, 0, 'fast', NOW);
    s.stars.fast = [buff('coins', 1)];
    s.pendingReroll = { flowerId: 'fast', slot: 0, buff: buff('grow', 3) };
    expect(nextMove(game, s, NOW + 10_000)).toEqual({ type: 'resolveReroll', replace: true });
  });

  test('keeps the current buff when the candidate is no better', () => {
    const s = fresh();
    s.stars.fast = [buff('coins', 3)];
    s.pendingReroll = { flowerId: 'fast', slot: 0, buff: buff('essence', 3) };
    expect(nextMove(game, s, NOW)).toEqual({ type: 'resolveReroll', replace: false });
  });

  test('replaces a useless essence buff on a maxed flower', () => {
    const s = fresh();
    s.stars.fast = [buff('essence', 5), buff('coins', 5), buff('grow', 5)];
    s.pendingReroll = { flowerId: 'fast', slot: 0, buff: buff('coins', 5) };
    expect(nextMove(game, s, NOW)).toEqual({ type: 'resolveReroll', replace: true });
  });
});

describe('stars', () => {
  // 3 块地（买满了）都种着 fast；mid 的精华够升 1 星
  const busy = (level: number, now = NOW, g = game) => {
    const s = createState(g, now);
    s.level = level;
    s.plots = [null, null, null];
    for (let i = 0; i < 3; i++) plant(g, s, i, 'fast', now);
    s.coins = 5;
    s.essence = { mid: 2 };
    s.unlocked = ['slow'];
    return s;
  };

  test('stars up an affordable flower once every plot is busy', () => {
    expect(nextMove(game, busy(5), NOW)).toEqual({ type: 'starUp', flowerId: 'mid' });
  });

  test('saves up for a flower waiting to be unlocked instead of starring up', () => {
    const s = busy(5);
    s.unlocked = []; // slow 到 3 级就能花 50 金币解锁：先攒钱解锁新花
    expect(flowerStatusOf(s, 'slow')).toBe('purchasable');
    expect(nextMove(game, s, NOW)).toEqual({ type: 'wait', until: NOW + 10_000 });
  });

  test('does not star up below the open level', () => {
    expect(nextMove(game, busy(4), NOW)).toEqual({ type: 'wait', until: NOW + 10_000 });
  });

  test('saves up for the next plot instead of starring up', () => {
    const s = busy(5);
    s.plots = s.plots.slice(0, 2); // 第 3 块地 2 级就能买，要 300 金币
    expect(nextMove(game, s, NOW)).toEqual({ type: 'wait', until: NOW + 10_000 });
  });

  describe('a costly flower released soon', () => {
    // future 12 月 14 日上新；这里让它要 50 金币解锁
    const g = testGame();
    Object.assign(g.catalog.get('future')!, { unlock_cost: 50 });
    const SOON = at('2026-12-12T12:00:00+08:00'); // 离上新 1.5 天
    const EARLY = at('2026-12-11T00:00:00+08:00'); // 离上新 3 天

    test('within 2 days of release, saves up for its unlock instead of starring up', () => {
      expect(nextMove(g, busy(5, SOON, g), SOON)).toEqual({ type: 'wait', until: SOON + 10_000 });
      expect(nextMove(g, busy(5, EARLY, g), EARLY)).toEqual({ type: 'starUp', flowerId: 'mid' });
    });

    test('stars up with the coins beyond what it saves', () => {
      const s = busy(5, SOON, g);
      s.coins = 55; // 留 50，剩 5 正好够 mid 升 1 星
      expect(nextMove(g, s, SOON)).toEqual({ type: 'starUp', flowerId: 'mid' });
    });
  });

  test('uses every free plot for essence once nothing needs saving', () => {
    const s = fresh();
    s.harvested = { ...ALL_NOW, slow: 1 };
    s.stars.mid = maxed();
    s.level = 5;
    s.unlocked = ['slow'];
    s.plots = [null, null, null];
    plant(game, s, 0, 'fast', NOW); // 已经有 1 块地在给 fast 攒精华，还差很多
    expect(nextMove(game, s, NOW)).toEqual({ type: 'plant', plot: 1, flowerId: 'fast' });
  });

  test('plants for profit, not essence, while saving up for an unlock', () => {
    const s = fresh();
    s.harvested = { ...ALL_NOW };
    s.level = 5; // slow 可以解锁但还没解锁
    expect(nextMove(game, s, NOW)).toEqual({ type: 'plant', plot: 0, flowerId: 'mid' });
  });

  test('after the open level, plants for essence a flower still short of 3 stars', () => {
    const s = fresh();
    s.harvested = { ...ALL_NOW, slow: 1 };
    s.stars.mid = maxed();
    s.level = 5;
    s.unlocked = ['slow'];
    s.plots = [null, null, null]; // 地已经买满，不用攒买地的钱
    expect(nextMove(game, s, NOW)).toEqual({ type: 'plant', plot: 0, flowerId: 'fast' });
    s.level = 4;
    expect(nextMove(game, s, NOW)).toEqual({ type: 'plant', plot: 0, flowerId: 'mid' });
  });
});

describe('rerolling', () => {
  // 地全种满，能种的花都满星、5 级时间 buff，只有 fast 的第 2 个星位是 2 级金币
  const allMaxed = () => {
    const s = fresh();
    s.level = 5;
    s.unlocked = ['slow'];
    s.plots = [null, null, null];
    for (let i = 0; i < 3; i++) plant(game, s, i, 'sleepy', NOW);
    for (const id of ['fast', 'mid', 'slow', 'limited', 'sleepy']) s.stars[id] = maxed();
    s.stars.fast = [buff('grow', 5), buff('coins', 2), buff('grow', 5)];
    s.coins = 1000;
    return s;
  };

  test('rerolls the weakest buff with spare coins', () => {
    expect(nextMove(game, allMaxed(), NOW)).toEqual({ type: 'reroll', flowerId: 'fast', slot: 1 });
  });

  test('does not reroll a buff it cannot improve yet', () => {
    const s = allMaxed();
    // fast 还没满星：5 级精华 buff 还有用，刷不出更好的
    s.stars.fast = [buff('essence', 5), buff('grow', 5)];
    expect(nextMove(game, s, NOW)).toEqual({ type: 'wait', until: NOW + 3600_000 });
  });

  test('keeps a reserve and does not reroll without spare coins', () => {
    const s = allMaxed();
    s.coins = 2;
    expect(nextMove(game, s, NOW)).toEqual({ type: 'wait', until: NOW + 3600_000 });
  });
});

describe('goals', () => {
  const collected = () => {
    const s = fresh();
    s.harvested = { fast: 1, mid: 1, slow: 1, future: 1, sleepy: 1 };
    return s;
  };
  const LATER = at('2026-12-14T00:00:00+08:00');

  test('goal stars is done only when every plantable flower also has 3 stars', () => {
    const s = collected();
    s.level = 5;
    s.unlocked = ['slow'];
    expect(nextMove(game, s, LATER, undefined, 'stars').type).not.toBe('done');
    for (const id of ['fast', 'mid', 'slow', 'future', 'sleepy']) s.stars[id] = maxed();
    expect(nextMove(game, s, LATER, undefined, 'stars')).toEqual({ type: 'done' });
  });

  test('goal endless is never done', () => {
    const s = collected();
    for (const id of ['fast', 'mid', 'slow', 'future', 'sleepy']) s.stars[id] = maxed();
    expect(nextMove(game, s, LATER, undefined, 'endless').type).not.toBe('done');
  });
});
