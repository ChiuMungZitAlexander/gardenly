import type { Game, GameState } from '../game/engine.ts';

/** 页面暴露给自动游戏脚本的调试钩子：读状态、快进时间。游戏操作脚本一律靠点按钮。 */
export interface GardenHook {
  game: Game;
  state(): GameState;
  now(): number;
  /** 游戏时间往前跳 ms 毫秒 */
  advance(ms: number): void;
  /** 当前选中的种子 */
  selected(): string;
  /** 最近一条提示（操作失败时的原因） */
  toast(): string;
  render(): void;
}
