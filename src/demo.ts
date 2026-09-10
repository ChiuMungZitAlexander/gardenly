// 用法：bun run demo -- [时间]，例如 bun run demo -- 2026-12-14T00:00:00+08:00
import { fileURLToPath } from 'node:url';
import { FlowerCatalogError } from './flowers/catalog.ts';
import { loadFlowerCatalog } from './flowers/load-fs.ts';

const contentDir = fileURLToPath(new URL('../content/flowers', import.meta.url));
const now = process.argv[2] ? new Date(process.argv[2]) : new Date();
if (Number.isNaN(now.getTime())) {
  console.error(`时间格式不对：${process.argv[2]}`);
  process.exit(1);
}

let catalog;
try {
  catalog = loadFlowerCatalog(contentDir);
} catch (err) {
  if (err instanceof FlowerCatalogError) {
    console.error(err.message);
    process.exit(1);
  }
  throw err;
}

const available = catalog.listAvailable(now);
const formatTime = (s: number) => (s < 60 ? `${s}s` : `${s / 60}min`);

console.log(`${now.toLocaleString('zh-CN')} 可种的花：${available.length} / ${catalog.all().length}`);
console.table(
  available.map((f) => ({
    id: f.id,
    name: f.name,
    rarity: f.rarity,
    level: f.unlock_level,
    grow: formatTime(f.grow_seconds),
    profit: f.sell_price - f.seed_cost,
  })),
);
