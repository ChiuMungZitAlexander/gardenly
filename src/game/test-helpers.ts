// 测试专用：一套和正式数值无关的小花园，正式数值调整不会影响这些测试
import { parseFlowerCatalog } from '../flowers/catalog.ts';
import type { Game } from './engine.ts';

export const at = (iso: string) => Date.parse(iso);
export const NOW = at('2026-12-07T12:00:00+08:00');

function flower(id: string, f: Record<string, string | number>): { name: string; text: string } {
  const fields = {
    id,
    name: id,
    description: 'test',
    rarity: 'common',
    asset: `flowers/${id}.png`,
    available_from: '2026-12-01T00:00:00+08:00',
    // 升星：所有测试花默认一样，个别测试再覆盖
    essence: 1,
    stars: '[{essence: 2, coins: 5}, {essence: 4, coins: 10}, {essence: 8, coins: 20}]',
    reroll_cost: 3,
    buffs: '{essence: [1, 2, 3, 4, 5], coins: [1, 2, 3, 4, 5], grow: [10, 15, 20, 25, 30]}',
    ...f,
  };
  return { name: `${id}.yaml`, text: Object.entries(fields).map(([k, v]) => `${k}: ${v}`).join('\n') };
}

// 每小时利润：fast 720，mid 1440，slow 1200，future 480，limited 360，sleepy 29
// slow 要 3 级并花 50 金币解锁；sleepy 长一小时，每次赚得最多，适合离线
export function testGame(): Game {
  const catalog = parseFlowerCatalog([
    flower('fast', { unlock_level: 1, grow_seconds: 10, seed_cost: 1, sell_price: 3, xp: 1 }),
    flower('mid', { unlock_level: 1, grow_seconds: 20, seed_cost: 2, sell_price: 10, xp: 2 }),
    flower('slow', { unlock_level: 3, unlock_cost: 50, grow_seconds: 60, seed_cost: 10, sell_price: 30, xp: 5 }),
    flower('future', {
      unlock_level: 1, grow_seconds: 30, seed_cost: 1, sell_price: 5, xp: 1,
      available_from: '2026-12-14T00:00:00+08:00',
    }),
    flower('limited', {
      unlock_level: 1, grow_seconds: 10, seed_cost: 1, sell_price: 2, xp: 1,
      available_until: '2026-12-10T00:00:00+08:00',
    }),
    flower('sleepy', { unlock_level: 1, grow_seconds: 3600, seed_cost: 1, sell_price: 30, xp: 3 }),
  ]);
  return {
    catalog,
    rules: {
      startCoins: 10,
      startPlots: 2,
      maxPlots: 3,
      plotCost: (n) => n * 100,
      plotLevel: (n) => (n <= 2 ? 1 : 2),
      xpToNext: (level) => level * 2,
      starLevel: 5,
      tierWeights: [50, 25, 15, 7, 3],
    },
  };
}

/** 按顺序吐出给定的随机数（用完再从头来），让升星、刷新的结果固定 */
export function rngOf(...xs: number[]): () => number {
  let i = 0;
  return () => xs[i++ % xs.length]!;
}
