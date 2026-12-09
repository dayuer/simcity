// 离线存档：localStorage 里放 State 和开局的存档种子（夜晚种子由它派生，可复现）。

import type { State } from "./api/gen";
import { getPlatform } from "../../../../platform/web/src/platform";
import { dayBundle } from "./day/dayInfo";

const KEY = "daijia-client-save-v1";

export interface WeekLog {
  week: number;
  orders: number;
  revenue: number;
  prevOrders: number | null;
  prevRevenue: number | null;
  highlights?: string[];
}

export interface Save {
  state: State;
  saveSeed: number;
  weekLog?: WeekLog;
}

/** 记录一晚的自然周累计单量、营收与本周大事，并返回是否周日收工。 */
export function recordWeekNight(
  s: Save,
  summary: {
    day: number;
    done: number;
    gross: number;
    rivalEvents?: string[];
    platformEvents?: string[];
    quits?: string[];
    lawsuits?: Array<{ won: boolean; driver: string; payout: number }>;
    notes?: string[];
  },
): { isSunday: boolean; report: WeekLog } {
  const week = Math.floor((summary.day - 1) / 7) + 1;
  if (!s.weekLog || s.weekLog.week !== week) {
    s.weekLog = {
      week,
      orders: 0,
      revenue: 0,
      prevOrders: s.weekLog ? s.weekLog.orders : null,
      prevRevenue: s.weekLog ? s.weekLog.revenue : null,
      highlights: [],
    };
  }
  s.weekLog.orders += summary.done;
  s.weekLog.revenue += summary.gross;
  const list = (s.weekLog.highlights ??= []);
  const push = (msg: string) => {
    const clean = msg.trim();
    if (clean && !list.includes(clean) && list.length < 6) {
      list.push(clean);
    }
  };
  for (const e of summary.platformEvents ?? []) push(e);
  for (const e of summary.rivalEvents ?? []) push(e);
  for (const l of summary.lawsuits ?? []) {
    push(l.won ? `官司胜诉/和解：${l.driver}案结案` : `官司败诉：${l.driver}案赔付 ¥${l.payout}`);
  }
  for (const q of summary.quits ?? []) push(`司机「${q}」士气耗尽离职`);
  for (const n of summary.notes ?? []) {
    if (n.startsWith("【")) push(n);
  }
  // 周日收工按真实星期判断（D8）：刚跑完的这一晚是周日（weekday == 6）。
  // 日历包在开夜时用 wasm 的 day_info_json 装好（core/day/dayInfo）。
  return { isSunday: dayBundle().view.info.weekday === 6, report: s.weekLog };
}

/**
 * 在线登录重建 Save 时从服务端 State 推本周 WeekLog（DS-246）：
 * - 单量优先用 `playerWeekOrders`（服务端权威，周日结算份额后清零）；
 * - 营收和「较上周」从 `ledger.days` 按自然周（第 1..7 天为第 1 周）求和；
 * - 推不出（老档没有这两样）时保留本地同周 weekLog，完全没有则返回 undefined，
 *   看板「本周单量」显示「—」，不拿累计单量冒充。
 */
export function weekLogFromState(st: State, local?: WeekLog): WeekLog | undefined {
  const week = Math.floor((st.day - 1) / 7) + 1;
  const days = st.ledger?.days ?? [];
  const inWeek = (w: number) => {
    const lo = (w - 1) * 7 + 1;
    return days.filter((d) => d.day >= lo && d.day <= lo + 6);
  };
  const sum = (ds: typeof days, f: (d: (typeof days)[number]) => number) => ds.reduce((a, d) => a + f(d), 0);
  const sameWeek = local && local.week === week ? local : undefined;
  const hasServerData = typeof st.playerWeekOrders === "number" || inWeek(week).length > 0;
  if (!hasServerData) return sameWeek;
  const prevDays = week > 1 ? inWeek(week - 1) : [];
  return {
    week,
    orders: typeof st.playerWeekOrders === "number" ? st.playerWeekOrders : sum(inWeek(week), (d) => d.book.done),
    revenue: sum(inWeek(week), (d) => d.book.gross),
    prevOrders: prevDays.length > 0 ? sum(prevDays, (d) => d.book.done) : (sameWeek?.prevOrders ?? null),
    prevRevenue: prevDays.length > 0 ? sum(prevDays, (d) => d.book.gross) : (sameWeek?.prevRevenue ?? null),
    highlights: sameWeek?.highlights ?? [],
  };
}

/** 连跑（batchRemaining）中途遇到周日要停下出周报，不静默吞掉（DS-246）。 */
export function batchContinues(
  batchRemaining: number,
  res: { bankrupt: boolean; chDone: boolean },
  week: { isSunday: boolean },
): boolean {
  return batchRemaining > 0 && !week.isSunday && !res.bankrupt && !res.chDone;
}

export function saveGame(s: Save) {
  try {
    getPlatform().storage.setItem(KEY, JSON.stringify(s));
  } catch {
    // 隐私模式等存不进去就算了，这一晚还能玩
  }
}

export function loadGame(): Save | null {
  try {
    const raw = getPlatform().storage.getItem(KEY);
    if (!raw) return null;
    const s = JSON.parse(raw) as Save;
    if (s?.state?.drivers && typeof s.saveSeed === "number") {
      upgradeOfflineSave(s.state as unknown as Record<string, unknown>);
      return s;
    }
  } catch {
    // 坏档当没有
  }
  return null;
}

export function clearGame() {
  try {
    getPlatform().storage.removeItem(KEY);
  } catch {
    // 同上
  }
}

/** 一晚的种子：由存档种子和天数派生（同一天重开结果一致，方便复现）。 */
export function nightSeedOf(saveSeed: number, day: number): number {
  return (saveSeed ^ Math.imul(day, 2654435761)) >>> 0;
}

/**
 * 旧的离线存档升级（服务器存档由迁移 0009 和 /api/me 处理，这里管 localStorage 里的）：
 * - 公司买过的电动车（up.ebike）改成在册司机每人一台（电动车改为司机自购，DS-170）；
 * - 价格三档 price 映射成价格方案 farePlan；
 * - 司机缺 orders 按黄金门槛 22 单补（和 sim 的旧档默认一致），缺 lastEarn / deposit 补 0。
 */
export function upgradeOfflineSave(st: Record<string, unknown>) {
  const drivers = (st.drivers as Record<string, unknown>[] | undefined) ?? [];
  const up = st.up as Record<string, unknown> | undefined;
  if (up && "ebike" in up) {
    if (up.ebike === true) for (const d of drivers) d.ebike = true;
    delete up.ebike;
  }
  if (st.farePlan === undefined && typeof st.price === "number") st.farePlan = st.price;
  for (const d of drivers) {
    if (d.orders === undefined) d.orders = 22;
    if (d.lastEarn === undefined) d.lastEarn = 0;
    if (d.deposit === undefined) d.deposit = 0;
    if (d.ebike === undefined) d.ebike = false;
  }
}
