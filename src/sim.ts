// 用法：bun run sim -- [开局时间]，例如 bun run sim -- 2026-12-07T20:00:00+08:00
// 同时模拟两种玩家，对比他们什么时候收到每种花、每天结束时到几级：
//   A：一直在线
//   B：8:00–24:00 每 2 小时上线一次、每次玩 10 分钟（第一次玩 30 分钟），0–8 点睡觉
// 收集齐之后继续玩到第 30 天：20 级开放升星，看升星、刷新的进度和金币有没有被花掉。
import { fileURLToPath } from 'node:url';
import { loadFlowerCatalog } from './flowers/load-fs.ts';
import { RULES } from './game/config.ts';
import { simulate, type SimResult } from './game/simulate.ts';

const start = Date.parse(process.argv[2] ?? '2026-12-07T20:00:00+08:00');
const catalog = loadFlowerCatalog(fileURLToPath(new URL('../content/flowers', import.meta.url)));
const game = { catalog, rules: RULES };

const DAYS = 30;
const A = simulate(game, start, { goal: 'endless', maxMs: DAYS * 86400_000 });
const B = simulate(game, start, {
  goal: 'endless',
  maxMs: DAYS * 86400_000,
  schedule: { everyMin: 120, sessionMin: 10, firstSessionMin: 30, wakeHour: 8, sleepHour: 24, tzHours: 8 },
});

const TZ = 8 * 3600_000;
const dayNo = (t: number) => Math.floor((t + TZ) / 86400_000) - Math.floor((start + TZ) / 86400_000) + 1;
const clock = (t: number) => new Date(t + TZ).toISOString().slice(11, 16);
const when = (t: number | undefined) => (t === undefined ? '—' : `第${dayNo(t)}天 ${clock(t)}`);
const fmt = (n: number) => Math.floor(n).toLocaleString('zh-CN');
const dur = (s: number) => (s < 60 ? `${s}s` : s < 3600 || s % 3600 ? `${s / 60}min` : `${s / 3600}h`);
/** 中文字符按两格算宽度，表格才能对齐 */
const width = (s: string) => [...s].reduce((w, c) => w + (c.charCodeAt(0) > 0x2e80 ? 2 : 1), 0);
const pad = (s: string | number, n: number) => String(s) + ' '.repeat(Math.max(0, n - width(String(s))));
const row = (cols: [string | number, number][]) => console.log(cols.map(([s, n]) => pad(s, n)).join(''));

const first = (r: SimResult, id: string) => r.milestones.find((m) => m.kind === 'flower' && m.flowerId === id)?.at;
const levelAt = (r: SimResult, l: number) => r.milestones.find((m) => m.kind === 'level' && m.level === l)?.at;
const lastPlot = (r: SimResult) => r.milestones.filter((m) => m.kind === 'plot').at(-1);
const starAt = (r: SimResult, id: string, n: number) =>
  r.milestones.find((m) => m.kind === 'star' && m.flowerId === id && m.stars === n)?.at;
const maxed = (r: SimResult, id: string) => starAt(r, id, 3);
/** 升到 1/2/3 星分别在第几天，例如「8/12/20」 */
const starDays = (r: SimResult, id: string) =>
  [1, 2, 3].map((n) => {
    const t = starAt(r, id, n);
    return t === undefined ? '—' : dayNo(t);
  }).join('/');
const collectedAt = (r: SimResult) => r.milestones.find((m) => m.kind === 'collected')?.at;
/** 所有花都满星的时间（有花没满就是 undefined） */
const allMaxed = (r: SimResult) => {
  const times = catalog.all().map((f) => maxed(r, f.id));
  return times.every((t) => t !== undefined) ? Math.max(...(times as number[])) : undefined;
};
/** 最后手上的 buff：各类型几个、5 级几个 */
function buffMix(r: SimResult): string {
  const all = Object.values(r.state.stars).flat();
  const n = (type: string) => all.filter((b) => b.type === type).length;
  return `精华 ${n('essence')} · 金币 ${n('coins')} · 时间 ${n('grow')}；5 级 ${all.filter((b) => b.tier === 5).length} 个；共刷新 ${fmt(r.rerolls)} 次`;
}

console.log(`A = 一直在线；B = 8:00–24:00 每 2 小时上线、每次 10 分钟（第一次 30 分钟），0–8 点睡觉；都玩到第 ${DAYS} 天`);
console.log(`开局 ${new Date(start + TZ).toISOString().slice(5, 16).replace('T', ' ')}\n`);

row([['花', 10], ['等级', 6], ['解锁金币', 10], ['成熟', 8], ['A 首次收获', 16], ['B 首次收获', 16], ['A 1/2/3 星(天)', 16], ['B 1/2/3 星(天)', 16]]);
for (const f of catalog.all()) {
  row([
    [f.name, 10], [f.unlock_level, 6], [fmt(f.unlock_cost), 10], [dur(f.grow_seconds), 8],
    [when(first(A, f.id)), 16], [when(first(B, f.id)), 16], [starDays(A, f.id), 16], [starDays(B, f.id), 16],
  ]);
}

console.log();
row([['', 16], ['A', 16], ['B', 16]]);
for (const l of [5, 10, 15, 20, 25]) row([[`升到 ${l} 级`, 16], [when(levelAt(A, l)), 16], [when(levelAt(B, l)), 16]]);
row([[`买满 ${RULES.maxPlots} 块地`, 16], [when(lastPlot(A)?.at), 16], [when(lastPlot(B)?.at), 16]]);
row([['收集齐', 16], [when(collectedAt(A)), 16], [when(collectedAt(B)), 16]]);
row([['全部满星', 16], [when(allMaxed(A)), 16], [when(allMaxed(B)), 16]]);

console.log('\n每天结束时（等级 / 地 / 金币 / 总星数 / 当天刷新次数）');
for (let i = 0; i < Math.max(A.days.length, B.days.length); i++) {
  const a = A.days[i];
  const b = B.days[i];
  const cell = (d: typeof a) => (d ? `Lv.${d.level} / ${d.plots} / ${fmt(d.coins)} / ★${d.stars} / ${fmt(d.rerolls)}` : '');
  row([[`第${i + 1}天`, 8], [cell(a), 40], [cell(b), 40]]);
}

console.log(`\n第 ${DAYS} 天手上的 buff`);
console.log(`A：${buffMix(A)}`);
console.log(`B：${buffMix(B)}`);
