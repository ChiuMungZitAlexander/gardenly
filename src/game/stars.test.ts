import { describe, expect, test } from 'vitest';
import { createState, harvest, migrateState, plant, readyAt } from './engine.ts';
import {
  buffTotals, harvestYield, nextStarCost, reroll, resolveReroll, rollBuff, starUp, type Buff,
} from './stars.ts';
import { NOW, rngOf, testGame } from './test-helpers.ts';

// 测试花的升星数值都一样：升星 2/5、4/10、8/20（精华/金币），刷新 3 金币，
// buff：精华、金币 1–5，时间 10/15/20/25/30%。升星 5 级开放。
const game = testGame();
const fresh = () => createState(game, NOW);
const WEIGHTS = [50, 25, 15, 7, 3];
const b = (type: Buff['type'], tier: number): Buff => ({ type, tier });

/** 到了升星等级、手里有钱有精华的存档 */
function starter() {
  const s = fresh();
  s.level = 5;
  s.coins = 100;
  s.essence = { fast: 100 };
  return s;
}

test('harvest drops the flower\'s own essence', () => {
  const s = fresh();
  plant(game, s, 0, 'fast', NOW);
  harvest(game, s, 0, NOW + 10_000);
  expect(s.essence).toEqual({ fast: 1 });
});

describe('rollBuff', () => {
  test('picks the type from the first roll', () => {
    expect(rollBuff(WEIGHTS, 1, rngOf(0, 0)).type).toBe('essence');
    expect(rollBuff(WEIGHTS, 1, rngOf(0.34, 0)).type).toBe('coins');
    expect(rollBuff(WEIGHTS, 1, rngOf(0.999999, 0)).type).toBe('grow');
  });

  test('picks the tier by weight', () => {
    const tier = (min: number, r: number) => rollBuff(WEIGHTS, min, rngOf(0, r)).tier;
    expect(tier(1, 0.49)).toBe(1);
    expect(tier(1, 0.5)).toBe(2);
    expect(tier(1, 0.9699)).toBe(4);
    expect(tier(1, 0.97)).toBe(5);
    expect(tier(4, 0.69)).toBe(4);
    expect(tier(4, 0.7)).toBe(5);
    expect(tier(5, 0)).toBe(5);
    expect(tier(5, 0.999999)).toBe(5);
  });
});

describe('star up', () => {
  test('is refused below the open level and charges nothing', () => {
    const s = starter();
    s.level = 4;
    expect(starUp(game, s, 'fast', rngOf(0))).toEqual({ ok: false, reason: '5 级开放升星' });
    expect(s.coins).toBe(100);
    expect(s.essence.fast).toBe(100);
    expect(s.stars.fast ?? []).toEqual([]);
  });

  test('works with exactly enough essence and coins', () => {
    const s = starter();
    s.essence.fast = 2;
    s.coins = 5;
    expect(starUp(game, s, 'fast', rngOf(0.5, 0))).toEqual({ ok: true, buff: b('coins', 1) });
    expect(s.essence.fast).toBe(0);
    expect(s.coins).toBe(0);
    expect(s.stars.fast).toEqual([b('coins', 1)]);
  });

  test('is refused without enough essence or coins and charges nothing', () => {
    const s = starter();
    s.essence.fast = 1;
    expect(starUp(game, s, 'fast', rngOf(0)).ok).toBe(false);
    s.essence.fast = 2;
    s.coins = 4;
    expect(starUp(game, s, 'fast', rngOf(0)).ok).toBe(false);
    expect(s.essence.fast).toBe(2);
    expect(s.coins).toBe(4);
    expect(s.stars.fast ?? []).toEqual([]);
  });

  test('costs the next star\'s price and stops at 3 stars', () => {
    const s = starter();
    expect(nextStarCost(game, s, 'fast')).toEqual({ essence: 2, coins: 5 });
    starUp(game, s, 'fast', rngOf(0));
    expect(nextStarCost(game, s, 'fast')).toEqual({ essence: 4, coins: 10 });
    starUp(game, s, 'fast', rngOf(0));
    starUp(game, s, 'fast', rngOf(0));
    expect(s.stars.fast).toHaveLength(3);
    expect(nextStarCost(game, s, 'fast')).toBeNull();
    expect(starUp(game, s, 'fast', rngOf(0))).toEqual({ ok: false, reason: '已经满星了' });
    expect(s.coins).toBe(100 - 5 - 10 - 20);
  });

  test('is refused for a flower that is not in the catalog', () => {
    expect(starUp(game, starter(), 'gone', rngOf(0))).toEqual({ ok: false, reason: '没有这种花' });
  });
});

describe('buff effects', () => {
  test('coin and essence buffs change what a harvest pays', () => {
    const s = fresh();
    s.stars.fast = [b('coins', 2), b('coins', 1), b('essence', 3)];
    expect(harvestYield(game, s, 'fast')).toEqual({ coins: 6, essence: 4, xp: 1 });
    plant(game, s, 0, 'fast', NOW);
    harvest(game, s, 0, NOW + 10_000);
    expect(s.coins).toBe(10 - 1 + 6);
    expect(s.essence.fast).toBe(4);
  });

  test('grow buffs shorten new plantings only', () => {
    const s = fresh();
    plant(game, s, 0, 'fast', NOW);
    s.stars.fast = [b('grow', 3)];
    expect(readyAt(game, s.plots[0]!)).toBe(NOW + 10_000);
    plant(game, s, 1, 'fast', NOW);
    expect(s.plots[1]?.growMs).toBe(8_000);
    expect(readyAt(game, s.plots[1]!)).toBe(NOW + 8_000);
  });

  test('buffTotals ignores a flower that is no longer in the catalog', () => {
    const s = fresh();
    s.stars.gone = [b('coins', 5)];
    expect(buffTotals(game, s, 'gone')).toEqual({ essence: 0, coins: 0, growPct: 0 });
  });
});

describe('reroll', () => {
  const withBuff = () => {
    const s = starter();
    s.stars.fast = [b('essence', 2)];
    s.coins = 3;
    return s;
  };

  test('charges coins and waits for a decision', () => {
    const s = withBuff();
    expect(reroll(game, s, 'fast', 0, rngOf(0.99, 0))).toEqual({ ok: true, buff: b('grow', 2) });
    expect(s.coins).toBe(0);
    expect(s.pendingReroll).toEqual({ flowerId: 'fast', slot: 0, buff: b('grow', 2) });
    expect(s.stars.fast).toEqual([b('essence', 2)]);
  });

  test('is refused for an empty slot without charging', () => {
    const s = withBuff();
    expect(reroll(game, s, 'fast', 1, rngOf(0))).toEqual({ ok: false, reason: '这个星位还没有 buff' });
    expect(s.coins).toBe(3);
  });

  test('is refused without enough coins', () => {
    const s = withBuff();
    s.coins = 2;
    expect(reroll(game, s, 'fast', 0, rngOf(0)).ok).toBe(false);
    expect(s.coins).toBe(2);
    expect(s.pendingReroll).toBeNull();
  });

  test('is refused while another candidate is waiting, without charging', () => {
    const s = withBuff();
    s.coins = 100;
    reroll(game, s, 'fast', 0, rngOf(0.99, 0));
    expect(reroll(game, s, 'fast', 0, rngOf(0))).toEqual({ ok: false, reason: '先决定上一次刷新的结果' });
    expect(s.coins).toBe(97);
    expect(s.pendingReroll?.buff).toEqual(b('grow', 2));
  });

  test('replacing puts the candidate in the slot', () => {
    const s = withBuff();
    reroll(game, s, 'fast', 0, rngOf(0.99, 0));
    expect(resolveReroll(s, true).ok).toBe(true);
    expect(s.stars.fast).toEqual([b('grow', 2)]);
    expect(s.pendingReroll).toBeNull();
  });

  test('keeping drops the candidate', () => {
    const s = withBuff();
    reroll(game, s, 'fast', 0, rngOf(0.99, 0));
    expect(resolveReroll(s, false).ok).toBe(true);
    expect(s.stars.fast).toEqual([b('essence', 2)]);
    expect(s.pendingReroll).toBeNull();
  });

  test('there is nothing to decide without a candidate', () => {
    expect(resolveReroll(fresh(), true)).toEqual({ ok: false, reason: '没有待选的 buff' });
  });
});

describe('saves', () => {
  test('a v2 save gets the new fields and keeps its growing flowers', () => {
    const v2 = {
      version: 2, coins: 50, level: 3, xp: 1,
      plots: [{ flowerId: 'fast', plantedAt: NOW }, null, { flowerId: 'gone', plantedAt: NOW }],
      harvested: { fast: 2 }, unlocked: [], startedAt: NOW,
    };
    const s = migrateState(game, JSON.parse(JSON.stringify(v2)));
    expect(s).toEqual({
      ...v2,
      version: 3,
      plots: [{ flowerId: 'fast', plantedAt: NOW, growMs: 10_000 }, null, { flowerId: 'gone', plantedAt: NOW, growMs: 0 }],
      essence: {},
      stars: {},
      pendingReroll: null,
    });
  });

  test('a waiting reroll candidate survives saving and loading', () => {
    const s = starter();
    s.stars.fast = [b('essence', 2)];
    reroll(game, s, 'fast', 0, rngOf(0.99, 0));
    expect(migrateState(game, JSON.parse(JSON.stringify(s)))).toEqual(s);
  });

  test('a candidate for a flower that was removed from the yaml is dropped on load', () => {
    const s = starter();
    s.stars.gone = [b('coins', 1)];
    s.pendingReroll = { flowerId: 'gone', slot: 0, buff: b('coins', 2) };
    expect(migrateState(game, JSON.parse(JSON.stringify(s)))?.pendingReroll).toBeNull();
  });

  test('a candidate for a slot that does not exist is dropped on load', () => {
    const s = starter();
    s.stars.fast = [b('coins', 1)];
    s.pendingReroll = { flowerId: 'fast', slot: 2, buff: b('coins', 2) };
    expect(migrateState(game, JSON.parse(JSON.stringify(s)))?.pendingReroll).toBeNull();
  });

  test('anything else is not a save', () => {
    expect(migrateState(game, { version: 1 })).toBeNull();
    expect(migrateState(game, null)).toBeNull();
  });
});
