// @vitest-environment jsdom
// DS-246：在线登录/刷新后 weekLog 不丢——周报单量、「较上周」、看板「本周单量」、连跑跨周日。
import { describe, expect, it, beforeEach } from "vitest";
import { setTestDayBundle, testDayView } from "./helpers-calendar";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import type { DaySnap, State } from "../../../games/daijia/web/core/api/gen";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import { dashboardView } from "../../../games/daijia/web/hud/dashboard";
import { batchContinues, recordWeekNight, weekLogFromState, type Save } from "../../../games/daijia/web/core/save";
import { weeklyReportView } from "../../../games/daijia/web/summary/weekly";

beforeEach(() => setTestDayBundle());

const tables = JSON.parse(sim.tables_json()) as Tables;

function makeState(over: Partial<State> = {}): State {
  const base = JSON.parse(sim.new_state_json()) as State;
  return { ...base, ...over };
}

function snap(day: number, done: number, gross: number): DaySnap {
  return { day, book: { done, gross } } as unknown as DaySnap;
}

function week2State(): State {
  // 第 2 周周中（day 10）：第 1 周跑满 7 晚，第 2 周已跑 2 晚
  const days = [
    snap(1, 8, 800), snap(2, 9, 900), snap(3, 10, 1000), snap(4, 11, 1100),
    snap(5, 10, 1000), snap(6, 11, 1100), snap(7, 11, 1100),
    snap(8, 12, 1200), snap(9, 13, 1300),
  ];
  return makeState({
    day: 10,
    playerWeekOrders: 25,
    ledger: { ...(makeState().ledger ?? ({} as State["ledger"])), days },
  });
}

describe("DS-246 在线登录重建 Save 保留 weekLog", () => {
  it("weekLogFromState 优先用服务端 playerWeekOrders 推本周、ledger.days 推上周", () => {
    const wl = weekLogFromState(week2State());
    expect(wl).toBeDefined();
    expect(wl!.week).toBe(2);
    expect(wl!.orders).toBe(25); // playerWeekOrders（8+9 两晚 12+13）
    expect(wl!.revenue).toBe(2500); // 1200 + 1300
    expect(wl!.prevOrders).toBe(70); // 第 1 周 7 晚合计
    expect(wl!.prevRevenue).toBe(7000);
  });

  it("playerWeekOrders 缺失时退回 ledger.days 本周求和", () => {
    const st = week2State();
    delete (st as Partial<State>).playerWeekOrders;
    const wl = weekLogFromState(st)!;
    expect(wl.orders).toBe(25);
  });

  it("推不出时保留本地同周 weekLog；完全没有则返回 undefined，看板显示「—」", () => {
    const bare = makeState({ day: 10 });
    delete (bare as Partial<State>).playerWeekOrders;
    if (bare.ledger) bare.ledger.days = [];

    const local = { week: 2, orders: 25, revenue: 2500, prevOrders: 70, prevRevenue: 7000 };
    expect(weekLogFromState(bare, local)).toEqual(local);

    expect(weekLogFromState(bare)).toBeUndefined();
    const dv = dashboardView(bare, tables, undefined);
    const item = dv.sections.find((s) => s.title === "规模")!.items.find((m) => m.key === "weekOrders")!;
    expect(item.value).toBe("—");
  });

  it("重建后继续跑到周日：周报单量与「较上周」仍正确", () => {
    const save: Save = { state: week2State(), saveSeed: 1, weekLog: weekLogFromState(week2State()) };
    // 第 2 周剩余 4 晚（day 10..13）各 5 单，周日（day 14）30 单
    for (const [done, gross] of [[5, 500], [5, 500], [5, 500], [5, 500]] as const) {
      recordWeekNight(save, { day: save.state.day++, done, gross });
    }
    // day 14 = 2011-05-15，真实日历的周日：周报按 DayInfo.weekday == 6 判断（D8）
    setTestDayBundle({ info: { ...testDayView().info, day: 14, weekday: 6, month: 5, n: 499 }, date: "江城二年 五月十五日（四月十二）周日" });
    const r = recordWeekNight(save, { day: 14, done: 30, gross: 3000 });
    expect(r.isSunday).toBe(true);
    expect(r.report.week).toBe(2);
    expect(r.report.orders).toBe(75); // 25 + 4×5 + 30
    expect(r.report.prevOrders).toBe(70);

    const view = weeklyReportView({ ...r.report, state: save.state });
    expect(view.rows[0]).toEqual(["本周完成单量", "75 单（较上周 +5）", ""]);
    expect(view.rows[1]![1]).toContain("¥7,500");
    expect(view.rows[1]![1]).toContain("较上周 +¥500");
  });
});

describe("DS-246 连跑跨过周日要出周报", () => {
  it("周日收工中断连跑，其余情况照常继续", () => {
    const ok = { bankrupt: false, chDone: false };
    expect(batchContinues(2, ok, { isSunday: false })).toBe(true);
    expect(batchContinues(2, ok, { isSunday: true })).toBe(false);
    expect(batchContinues(0, ok, { isSunday: false })).toBe(false);
    expect(batchContinues(2, { bankrupt: true, chDone: false }, { isSunday: false })).toBe(false);
    expect(batchContinues(2, { bankrupt: false, chDone: true }, { isSunday: false })).toBe(false);
  });
});
