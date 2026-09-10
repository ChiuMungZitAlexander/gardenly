import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, test } from 'vitest';
import { FlowerCatalogError } from './catalog.ts';
import { loadFlowerCatalog } from './load-fs.ts';

const CONTENT_DIR = fileURLToPath(new URL('../../content/flowers', import.meta.url));

// 一朵完全合法的花，测试里按需覆盖字段
const VALID = `
id: rose
name: 玫瑰
description: test
rarity: rare
unlock_level: 3
grow_seconds: 120
seed_cost: 10
sell_price: 30
xp: 5
asset: flowers/rose.png
available_from: 2026-12-01T00:00:00+08:00
essence: 1
stars:
  - { essence: 2, coins: 5 }
  - { essence: 4, coins: 10 }
  - { essence: 8, coins: 20 }
reroll_cost: 3
buffs:
  essence: [1, 2, 3, 4, 5]
  coins: [1, 2, 3, 4, 5]
  grow: [10, 15, 20, 25, 30]
`;

function withField(yaml: string, key: string, value: string | null): string {
  const lines = yaml.split('\n').filter((l) => !l.startsWith(`${key}:`));
  if (value !== null) lines.push(`${key}: ${value}`);
  return lines.join('\n');
}

/** 换掉（或删掉）一个多行字段：去掉这一行和它下面缩进的行 */
function withBlock(yaml: string, key: string, block: string | null): string {
  const out: string[] = [];
  let skipping = false;
  for (const line of yaml.split('\n')) {
    if (line.startsWith(`${key}:`)) skipping = true;
    else if (skipping && !line.startsWith(' ')) skipping = false;
    if (!skipping) out.push(line);
  }
  if (block !== null) out.push(block);
  return out.join('\n');
}

function makeDir(files: Record<string, string>): string {
  const dir = mkdtempSync(join(tmpdir(), 'flowers-'));
  for (const [name, text] of Object.entries(files)) writeFileSync(join(dir, name), text);
  return dir;
}

function problemsOf(dir: string, options?: { assetsDir?: string }): string[] {
  try {
    loadFlowerCatalog(dir, options);
  } catch (err) {
    if (err instanceof FlowerCatalogError) return err.problems;
    throw err;
  }
  throw new Error('expected loadFlowerCatalog to throw');
}

// 在测试里再加载，避免加载失败时整个文件在收集阶段就报错
const realCatalog = () => loadFlowerCatalog(CONTENT_DIR);

describe('loading the real content', () => {
  test('loads every flower file', () => {
    expect(realCatalog().all()).toHaveLength(16);
  });

  test('parses fields with their types', () => {
    const daisy = realCatalog().get('daisy');
    expect(daisy?.name).toBe('雏菊');
    expect(daisy?.grow_seconds).toBe(10);
    expect(daisy?.available_from).toEqual(new Date('2026-11-30T16:00:00Z'));
  });

  test('every flower has star fields', () => {
    const daisy = realCatalog().get('daisy');
    expect(daisy?.essence).toBeGreaterThanOrEqual(1);
    expect(daisy?.stars).toHaveLength(3);
  });

  test('get returns undefined for an unknown id', () => {
    expect(realCatalog().get('no_such_flower')).toBeUndefined();
  });

  test('all() is ordered by unlock level, then grow time', () => {
    expect(realCatalog().all().map((f) => f.id)).toEqual([
      'daisy', 'pansy', 'sunflower', 'tulip', 'cosmos', 'lavender', 'hydrangea', 'evening_primrose',
      'lily', 'peony', 'night_jasmine', 'iris', 'water_lily', 'blue_poppy', 'night_cereus', 'star_orchid',
    ]);
  });
});

describe('listAvailable', () => {
  const ids = (now: string) => realCatalog().listAvailable(new Date(now)).map((f) => f.id);

  test('hides flowers whose release time has not come', () => {
    const now = ids('2026-12-07T12:00:00+08:00');
    expect(now).toHaveLength(14);
    expect(now).not.toContain('night_cereus');
    expect(now).not.toContain('star_orchid');
  });

  test('shows a flower exactly at its release time', () => {
    const now = ids('2026-12-14T00:00:00+08:00');
    expect(now).toContain('night_cereus');
    expect(now).not.toContain('star_orchid');
  });

  test('hides a limited flower once available_until has passed', () => {
    const dir = makeDir({
      'rose.yaml': withField(VALID, 'available_until', '2026-12-10T00:00:00+08:00'),
    });
    const limited = loadFlowerCatalog(dir);
    expect(limited.listAvailable(new Date('2026-12-09T23:59:59+08:00'))).toHaveLength(1);
    expect(limited.listAvailable(new Date('2026-12-10T00:00:00+08:00'))).toHaveLength(0);
  });
});

describe('validation', () => {
  test('accepts a valid file', () => {
    expect(loadFlowerCatalog(makeDir({ 'rose.yaml': VALID })).get('rose')?.sell_price).toBe(30);
  });

  test('unlock_cost defaults to 0 when left out', () => {
    expect(loadFlowerCatalog(makeDir({ 'rose.yaml': VALID })).get('rose')?.unlock_cost).toBe(0);
  });

  test('reads unlock_cost when given', () => {
    const dir = makeDir({ 'rose.yaml': withField(VALID, 'unlock_cost', '500') });
    expect(loadFlowerCatalog(dir).get('rose')?.unlock_cost).toBe(500);
  });

  test('rejects a negative unlock_cost', () => {
    const problems = problemsOf(makeDir({ 'rose.yaml': withField(VALID, 'unlock_cost', '-1') }));
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/^rose\.yaml: unlock_cost:/);
  });

  test('reports bad field values with file and field name', () => {
    let bad = withField(VALID, 'rarity', 'mythic');
    bad = withField(bad, 'grow_seconds', '0');
    const problems = problemsOf(makeDir({ 'rose.yaml': bad }));
    expect(problems).toHaveLength(2);
    expect(problems.some((p) => p.startsWith('rose.yaml: rarity:'))).toBe(true);
    expect(problems.some((p) => p.startsWith('rose.yaml: grow_seconds:'))).toBe(true);
  });

  test('reports a missing required field', () => {
    const problems = problemsOf(makeDir({ 'rose.yaml': withField(VALID, 'sell_price', null) }));
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/^rose\.yaml: sell_price:/);
  });

  test('rejects unknown fields, so typos do not pass silently', () => {
    const typo = withField(withField(VALID, 'grow_seconds', null), 'grow_second', '120');
    const problems = problemsOf(makeDir({ 'rose.yaml': typo }));
    expect(problems.some((p) => p.includes('grow_second') && !p.includes('grow_seconds'))).toBe(true);
  });

  test('rejects a release time without a timezone', () => {
    const problems = problemsOf(
      makeDir({ 'rose.yaml': withField(VALID, 'available_from', '2026-12-01T00:00:00') }),
    );
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/^rose\.yaml: available_from:/);
  });

  test('rejects an id that does not match the file name', () => {
    const problems = problemsOf(makeDir({ 'tulip.yaml': VALID }));
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/^tulip\.yaml: id:/);
  });

  test('rejects a flower that sells for no more than its seed cost', () => {
    const problems = problemsOf(makeDir({ 'rose.yaml': withField(VALID, 'sell_price', '10') }));
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/^rose\.yaml: sell_price:/);
  });

  test('rejects available_until that is not after available_from', () => {
    const problems = problemsOf(
      makeDir({ 'rose.yaml': withField(VALID, 'available_until', '2026-12-01T00:00:00+08:00') }),
    );
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/^rose\.yaml: available_until:/);
  });

  test('reads star fields', () => {
    const rose = loadFlowerCatalog(makeDir({ 'rose.yaml': VALID })).get('rose');
    expect(rose?.stars[2]).toEqual({ essence: 8, coins: 20 });
    expect(rose?.buffs.grow[4]).toBe(30);
  });

  test('reports missing star fields', () => {
    const problems = problemsOf(makeDir({ 'rose.yaml': withBlock(VALID, 'stars', null) }));
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/^rose\.yaml: stars:/);
  });

  test('rejects stars that are not exactly 3 levels', () => {
    const two = 'stars:\n  - { essence: 2, coins: 5 }\n  - { essence: 4, coins: 10 }';
    const problems = problemsOf(makeDir({ 'rose.yaml': withBlock(VALID, 'stars', two) }));
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/^rose\.yaml: stars:/);
  });

  test('rejects buff values that go down', () => {
    const buffs = 'buffs:\n  essence: [1, 2, 3, 4, 5]\n  coins: [1, 2, 1, 4, 5]\n  grow: [10, 15, 20, 25, 30]';
    const problems = problemsOf(makeDir({ 'rose.yaml': withBlock(VALID, 'buffs', buffs) }));
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/^rose\.yaml: buffs\.coins:/);
  });

  test('rejects grow buffs that could add up past 90%', () => {
    const buffs = 'buffs:\n  essence: [1, 2, 3, 4, 5]\n  coins: [1, 2, 3, 4, 5]\n  grow: [10, 15, 20, 25, 31]';
    const problems = problemsOf(makeDir({ 'rose.yaml': withBlock(VALID, 'buffs', buffs) }));
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/^rose\.yaml: buffs\.grow:/);
  });

  test('reports malformed YAML with the file name', () => {
    const problems = problemsOf(makeDir({ 'rose.yaml': 'id: [unclosed' }));
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/^rose\.yaml: /);
  });

  test('collects problems from every file into one error', () => {
    const problems = problemsOf(
      makeDir({
        'rose.yaml': withField(VALID, 'rarity', 'mythic'),
        'tulip.yaml': VALID,
      }),
    );
    expect(problems.some((p) => p.startsWith('rose.yaml:'))).toBe(true);
    expect(problems.some((p) => p.startsWith('tulip.yaml:'))).toBe(true);
  });

  test('rejects a directory with no flower files', () => {
    expect(problemsOf(makeDir({}))).toHaveLength(1);
  });

  test('with assetsDir, reports a missing image', () => {
    const assetsDir = makeDir({});
    const problems = problemsOf(makeDir({ 'rose.yaml': VALID }), { assetsDir });
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/^rose\.yaml: asset:/);
  });

  test('with assetsDir, accepts an image that exists', () => {
    const assetsDir = makeDir({});
    mkdirSync(join(assetsDir, 'flowers'));
    writeFileSync(join(assetsDir, 'flowers', 'rose.png'), '');
    const catalog = loadFlowerCatalog(makeDir({ 'rose.yaml': VALID }), { assetsDir });
    expect(catalog.get('rose')).toBeDefined();
  });
});
