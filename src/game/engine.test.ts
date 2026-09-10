import { describe, expect, test } from 'vitest';
import { buyPlot, createState, flowerStatus, harvest, nextPlot, plant, unlockFlower } from './engine.ts';
import { at, NOW, testGame } from './test-helpers.ts';

const game = testGame();
const fresh = () => createState(game, NOW);

test('a new game starts with the starting coins and empty plots', () => {
  const s = fresh();
  expect(s.coins).toBe(10);
  expect(s.level).toBe(1);
  expect(s.xp).toBe(0);
  expect(s.plots).toEqual([null, null]);
  expect(s.version).toBe(3);
  expect(s.essence).toEqual({});
  expect(s.stars).toEqual({});
  expect(s.pendingReroll).toBeNull();
});

describe('plant', () => {
  test('pays the seed cost and occupies the plot', () => {
    const s = fresh();
    expect(plant(game, s, 0, 'fast', NOW).ok).toBe(true);
    expect(s.coins).toBe(9);
    expect(s.plots[0]).toEqual({ flowerId: 'fast', plantedAt: NOW, growMs: 10_000 });
  });

  test('refuses a plot that is already growing', () => {
    const s = fresh();
    plant(game, s, 0, 'fast', NOW);
    expect(plant(game, s, 0, 'mid', NOW).ok).toBe(false);
    expect(s.coins).toBe(9);
    expect(s.plots[0]?.flowerId).toBe('fast');
  });

  test('refuses a flower above the player level', () => {
    const s = fresh();
    s.coins = 100;
    expect(plant(game, s, 0, 'slow', NOW).ok).toBe(false);
    expect(s.coins).toBe(100);
    expect(s.plots[0]).toBeNull();
  });

  test('refuses a flower before its release time, allows it from then on', () => {
    const s = fresh();
    expect(plant(game, s, 0, 'future', at('2026-12-13T23:59:59+08:00')).ok).toBe(false);
    expect(plant(game, s, 0, 'future', at('2026-12-14T00:00:00+08:00')).ok).toBe(true);
  });

  test('refuses a flower after it has been taken down', () => {
    expect(plant(game, fresh(), 0, 'limited', at('2026-12-10T00:00:00+08:00')).ok).toBe(false);
  });

  test('refuses when the player cannot afford the seed', () => {
    const s = fresh();
    s.coins = 0;
    expect(plant(game, s, 0, 'fast', NOW).ok).toBe(false);
    expect(s.plots[0]).toBeNull();
  });

  test('refuses a plot the player does not own', () => {
    const s = fresh();
    expect(plant(game, s, 2, 'fast', NOW).ok).toBe(false);
    expect(s.plots).toHaveLength(2);
  });

  test('refuses an unknown flower', () => {
    expect(plant(game, fresh(), 0, 'no_such_flower', NOW).ok).toBe(false);
  });
});

describe('harvest', () => {
  test('refuses before the flower is grown', () => {
    const s = fresh();
    plant(game, s, 0, 'fast', NOW);
    expect(harvest(game, s, 0, NOW + 9_999).ok).toBe(false);
    expect(s.plots[0]?.flowerId).toBe('fast');
    expect(s.coins).toBe(9);
  });

  test('pays the sell price and xp, empties the plot and records the flower', () => {
    const s = fresh();
    plant(game, s, 0, 'fast', NOW);
    expect(harvest(game, s, 0, NOW + 10_000).ok).toBe(true);
    expect(s.coins).toBe(12);
    expect(s.xp).toBe(1);
    expect(s.plots[0]).toBeNull();
    expect(s.harvested).toEqual({ fast: 1 });
  });

  test('levels up through several levels and keeps the leftover xp', () => {
    const s = fresh();
    s.xp = 5; // 1→2 要 2，2→3 要 4
    plant(game, s, 0, 'mid', NOW);
    harvest(game, s, 0, NOW + 20_000);
    expect(s.level).toBe(3);
    expect(s.xp).toBe(1);
  });

  test('still works after the flower has been taken down', () => {
    const s = fresh();
    plant(game, s, 0, 'limited', at('2026-12-09T23:59:55+08:00'));
    expect(harvest(game, s, 0, at('2026-12-10T00:00:05+08:00')).ok).toBe(true);
  });

  test('refuses an empty plot', () => {
    expect(harvest(game, fresh(), 0, NOW).ok).toBe(false);
  });
});

describe('buying plots', () => {
  test('the next plot has the price and required level for its number', () => {
    expect(nextPlot(game, fresh())).toEqual({ number: 3, cost: 300, level: 2 });
  });

  test('pays for and adds an empty plot', () => {
    const s = fresh();
    s.level = 2;
    s.coins = 300;
    expect(buyPlot(game, s).ok).toBe(true);
    expect(s.coins).toBe(0);
    expect(s.plots).toEqual([null, null, null]);
  });

  test('refuses when the player cannot afford it', () => {
    const s = fresh();
    s.level = 2;
    s.coins = 299;
    expect(buyPlot(game, s).ok).toBe(false);
    expect(s.plots).toHaveLength(2);
  });

  test('refuses a plot above the player level', () => {
    const s = fresh();
    s.coins = 300;
    expect(buyPlot(game, s).ok).toBe(false);
    expect(s.coins).toBe(300);
    expect(s.plots).toHaveLength(2);
  });

  test('refuses beyond the maximum number of plots', () => {
    const s = fresh();
    s.level = 2;
    s.coins = 10_000;
    buyPlot(game, s);
    expect(nextPlot(game, s)).toBeNull();
    expect(buyPlot(game, s).ok).toBe(false);
    expect(s.coins).toBe(9_700);
  });
});

describe('unlocking a flower with coins', () => {
  const ready = () => {
    const s = fresh();
    s.level = 3;
    s.coins = 60;
    return s;
  };

  test('cannot plant it before buying it', () => {
    const s = ready();
    expect(plant(game, s, 0, 'slow', NOW).ok).toBe(false);
    expect(s.coins).toBe(60);
  });

  test('buying it pays the unlock cost, then it can be planted', () => {
    const s = ready();
    expect(unlockFlower(game, s, 'slow', NOW).ok).toBe(true);
    expect(s.coins).toBe(10);
    expect(plant(game, s, 0, 'slow', NOW).ok).toBe(true);
  });

  test('refuses when the player cannot afford it', () => {
    const s = ready();
    s.coins = 49;
    expect(unlockFlower(game, s, 'slow', NOW).ok).toBe(false);
    expect(s.coins).toBe(49);
    expect(flowerStatus(game, s, 'slow', NOW)).toBe('purchasable');
  });

  test('refuses below the flower unlock level', () => {
    const s = ready();
    s.level = 2;
    expect(unlockFlower(game, s, 'slow', NOW).ok).toBe(false);
    expect(s.coins).toBe(60);
  });

  test('refuses a flower that is free or already bought', () => {
    const s = ready();
    expect(unlockFlower(game, s, 'fast', NOW).ok).toBe(false);
    unlockFlower(game, s, 'slow', NOW);
    expect(unlockFlower(game, s, 'slow', NOW).ok).toBe(false);
    expect(s.coins).toBe(10);
  });
});

test('flowerStatus explains why a flower cannot be planted', () => {
  const s = fresh();
  expect(flowerStatus(game, s, 'fast', NOW)).toBe('ok');
  expect(flowerStatus(game, s, 'slow', NOW)).toBe('locked');
  expect(flowerStatus(game, s, 'future', NOW)).toBe('upcoming');
  expect(flowerStatus(game, s, 'limited', at('2026-12-10T00:00:00+08:00'))).toBe('ended');
  s.level = 3;
  expect(flowerStatus(game, s, 'slow', NOW)).toBe('purchasable');
});
