// 花以外的数值都在这里。花本身的数值在 content/flowers/*.yaml。
import type { Rules } from './engine.ts';

export const RULES: Rules = {
  startCoins: 20,
  startPlots: 3,
  maxPlots: 12,
  // 第 4 块地 100，之后每块翻倍（第 12 块 25,600）
  plotCost: (n) => 100 * 2 ** (n - 4),
  // 开局 3 块；第 4 块起每 2 级开放一块（第 4 块 2 级 … 第 12 块 18 级）
  plotLevel: (n) => (n <= 3 ? 1 : 2 * (n - 3)),
  // 1→2 级 10 经验，之后每级 ×1.47。
  // 目标（bun run sim）：白天每 2 小时上线一次的玩家第 7–10 天到 20 级，一直在线的玩家约第 3 天
  xpToNext: (level) => Math.round(10 * 1.47 ** (level - 1)),
  // 20 级开放升星：再早的话便宜的低级花很早就有 buff，会打乱前期节奏
  starLevel: 20,
  // buff 1–5 级的出现概率（%）；刷新时只在不低于原等级的几级里按比例抽
  tierWeights: [50, 25, 15, 7, 3],
};
