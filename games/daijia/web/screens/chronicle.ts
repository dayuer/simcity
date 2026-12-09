// 通关大事记页（历史线任务 20）：第 5 章复盘确认后、跳年页前的一页「江城 O2O 大事记」。
// 只看一次：seen 标记是客户端会话内的变量（不进 State，刷新后跳过这页直接看跳年）。
// 正文数据在 config 的 chronicle 组（morningView 读它排卡面）。

import { gameConfig } from "../core/simConfig";

/** config/games/daijia.jsonc 里 chronicle 组的形状（展示层只读这份）。 */
export interface ChronicleCfg {
  title: string;
  lines: string[];
  note: string;
  object: string;
}

/** 装好的剧本配置里的大事记；没装好（演示模式等）返回 null。 */
export function chronicleCfg(): ChronicleCfg | null {
  const c = gameConfig() as { chronicle?: ChronicleCfg } | null;
  return c?.chronicle && Array.isArray(c.chronicle.lines) && c.chronicle.lines.length > 0 ? c.chronicle : null;
}

let seen = false;

/** 大事记页这一局看过没有（会话内）。 */
export const chronicleSeen = (): boolean => seen;

/** 点了「继续」以后标记看过，下一屏就是跳年页。 */
export const markChronicleSeen = (): void => {
  seen = true;
};

/** 新开一局时重置（同一页签里重开还能再看一次）。 */
export const resetChronicleSeen = (): void => {
  seen = false;
};
