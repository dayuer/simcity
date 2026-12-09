// 买东西前的提醒（网页版 main.ts 的 buyWithConfirm 逻辑，搬成纯函数）：
// 钱刚够买、但买完不够付今晚收工的固定开销时，返回要弹的话；否则 null。

import type { State } from "../api/gen";
import { nightFixedCost, type Tables } from "./tables";

const fmtY = (n: number) => (n < 0 ? "-¥" : "¥") + Math.abs(Math.round(n)).toLocaleString("en-US");

export function lowCashWarning(st: State, tables: Tables, name: string, cost: number, extraNeed = 0): string | null {
  const need = nightFixedCost(st, tables) + extraNeed;
  if (cost > 0 && st.cash >= cost && st.cash - cost < need) {
    return `老板，买「${name}」（${fmtY(cost)}）后账上只剩 ${fmtY(st.cash - cost)}，而今晚收工至少要付 ${fmtY(need)}（开着的运营手段）。万一今晚生意不好会亏空，确定要买吗？`;
  }
  return null;
}
