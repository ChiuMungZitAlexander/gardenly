// 花的定义：校验 + 查询。只依赖文本，不碰文件系统，所以 Node 和浏览器都能用。
// 读文件的部分在 load-fs.ts（Node）和 load-vite.ts（网页）。
import { parse } from 'yaml';
import { z } from 'zod';

// 时间必须带时区，避免服务器和本地时区不同导致上新时间错位
const isoTime = z.iso.datetime({ offset: true }).transform((s) => new Date(s));

/** 1–5 级 buff 的数值：正好 5 个，后一级不能比前一级小（很便宜的花金币 buff 只能是 1，允许几级一样） */
const tiers = (value: z.ZodInt) =>
  z
    .array(value)
    .length(5)
    .refine((xs) => xs.every((x, i) => i === 0 || x >= xs[i - 1]!), {
      message: 'must not go down from one level to the next',
    });

const FlowerSchema = z
  .strictObject({
    id: z.string().regex(/^[a-z][a-z0-9_]*$/, 'must be lower_snake_case'),
    name: z.string().min(1),
    description: z.string(),
    rarity: z.enum(['common', 'uncommon', 'rare', 'epic', 'legendary']),
    unlock_level: z.int().min(1),
    /** 到了等级之后还要花多少金币解锁；0 = 到等级自动解锁 */
    unlock_cost: z.int().nonnegative().default(0),
    grow_seconds: z.int().positive(),
    seed_cost: z.int().nonnegative(),
    sell_price: z.int().positive(),
    xp: z.int().nonnegative(),
    asset: z.string().min(1),
    available_from: isoTime,
    available_until: isoTime.optional(),
    /** 每次收获掉几个本花精华 */
    essence: z.int().positive(),
    /** 升到 1、2、3 星各要多少本花精华和金币 */
    stars: z.array(z.strictObject({ essence: z.int().positive(), coins: z.int().positive() })).length(3),
    /** 刷新一个 buff 要多少金币 */
    reroll_cost: z.int().positive(),
    /** 1–5 级 buff 的数值：多掉几个精华 / 多拿几个金币 / 成熟时间缩短百分之几 */
    buffs: z.strictObject({
      essence: tiers(z.int().positive()),
      coins: tiers(z.int().positive()),
      grow: tiers(z.int().min(1).max(99)),
    }),
  })
  .refine((f) => f.sell_price > f.seed_cost, {
    path: ['sell_price'],
    message: 'must be greater than seed_cost',
  })
  .refine((f) => f.available_until === undefined || f.available_until > f.available_from, {
    path: ['available_until'],
    message: 'must be after available_from',
  })
  // 三个星位都是 5 级时间 buff 时，成熟时间最多缩短 90%
  .refine((f) => 3 * f.buffs.grow[4]! <= 90, {
    path: ['buffs', 'grow'],
    message: 'three level-5 grow buffs must add up to at most 90',
  });

export type FlowerDef = z.output<typeof FlowerSchema>;
export type Rarity = FlowerDef['rarity'];

/** 业务代码只依赖这个接口；以后换成数据库，只要换掉加载的实现 */
export interface FlowerCatalog {
  get(id: string): FlowerDef | undefined;
  /** 按解锁等级、再按成熟时间排序 */
  all(): FlowerDef[];
  /** 在 now 这个时刻已上线、且未下线的花 */
  listAvailable(now: Date): FlowerDef[];
}

export class FlowerCatalogError extends Error {
  readonly problems: string[];

  constructor(problems: string[]) {
    super(`Flower catalog has ${problems.length} problem(s):\n${problems.map((p) => `  - ${p}`).join('\n')}`);
    this.name = 'FlowerCatalogError';
    this.problems = problems;
  }
}

export interface SourceFile {
  /** 文件名，如 daisy.yaml；id 必须和它对上 */
  name: string;
  text: string;
}

export interface ParseOptions {
  /** 给了就检查每朵花的 asset 是否存在 */
  assetExists?: (asset: string) => boolean;
}

/** 校验所有花定义；有任何问题就把所有问题汇总后一起抛出 */
export function parseFlowerCatalog(files: SourceFile[], options: ParseOptions = {}): FlowerCatalog {
  if (files.length === 0) throw new FlowerCatalogError(['no .yaml flower files found']);

  const problems: string[] = [];
  const flowers: FlowerDef[] = [];

  for (const { name: file, text } of [...files].sort((a, b) => a.name.localeCompare(b.name))) {
    let raw: unknown;
    try {
      raw = parse(text);
    } catch (err) {
      problems.push(`${file}: invalid YAML: ${(err as Error).message.split('\n')[0]}`);
      continue;
    }

    const result = FlowerSchema.safeParse(raw);
    if (!result.success) {
      for (const issue of result.error.issues) {
        const path = issue.path.map(String).join('.');
        problems.push(path ? `${file}: ${path}: ${issue.message}` : `${file}: ${issue.message}`);
      }
      continue;
    }

    const flower = result.data;
    const expectedId = file.replace(/\.yaml$/, '');
    if (flower.id !== expectedId) {
      problems.push(`${file}: id: "${flower.id}" must match the file name "${expectedId}"`);
      continue;
    }
    if (options.assetExists && !options.assetExists(flower.asset)) {
      problems.push(`${file}: asset: file not found: ${flower.asset}`);
      continue;
    }
    flowers.push(flower);
  }

  if (problems.length > 0) throw new FlowerCatalogError(problems);
  return createCatalog(flowers);
}

function createCatalog(flowers: FlowerDef[]): FlowerCatalog {
  const sorted = [...flowers].sort(
    (a, b) => a.unlock_level - b.unlock_level || a.grow_seconds - b.grow_seconds || a.id.localeCompare(b.id),
  );
  const byId = new Map(sorted.map((f) => [f.id, f]));

  return {
    get: (id) => byId.get(id),
    all: () => [...sorted],
    listAvailable: (now) =>
      sorted.filter(
        (f) => f.available_from <= now && (f.available_until === undefined || now < f.available_until),
      ),
  };
}
