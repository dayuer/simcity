// 白天流程：由存档算出现在该显示哪一屏（纯函数，测试直接喂 State）。
// 历史线顺序：倒闭屏（三选一）→ 复盘卡（评级）→ 大事记页（只第 5 章通关）→ 跳年页（白描+结转明细）→ BUFF 三选一 → 章节开场 → 晨间卡 → 经营页。

import type { State } from "../api/gen";

export type DayScreen =
  | { k: "bankrupt" } // 倒闭：回到本章第一天 / 接受倒闭 / 全部重开
  | { k: "review" } // 章末复盘卡（评级；确认后跳年）
  | { k: "chronicle" } // 通关大事记（历史线任务 20）：第 5 章结束后、跳年页前的特刊页
  | { k: "jump" } // 跳年页：白描 + 结转明细（确认后进新章）
  | { k: "buff" } // BUFF 三选一
  | { k: "chapterIntro" } // 章首旁白
  | { k: "card" } // 晨间经营卡
  | { k: "manage" }; // 经营页

/** `chronicleSeen` 是客户端会话内的标记（不进 State，刷新后跳过大事记页，历史线任务 20）。 */
export function screenFor(st: State, chronicleSeen = false): DayScreen {
  if (st.bankrupt && !st.chDone) return { k: "bankrupt" };
  if (st.chDone) return { k: "review" };
  if (st.jumpReport) {
    if (!chronicleSeen && st.ch === 5 && st.jumpReport.fromCh === 4) return { k: "chronicle" };
    return { k: "jump" };
  }
  if (st.buffOffer) return { k: "buff" };
  if (st.chSeen <= st.ch) return { k: "chapterIntro" };
  if (st.morningQ.length > 0) return { k: "card" };
  return { k: "manage" };
}
