// @vitest-environment jsdom
import { describe, expect, it, beforeEach } from "vitest";
import { setTestDayBundle, testDayView } from "./helpers-calendar";
import type { State } from "../../../games/daijia/web/core/api/gen";
import { recordWeekNight, type Save } from "../../../games/daijia/web/core/save";
import { renderWeeklyReport, weeklyReportView } from "../../../games/daijia/web/summary/weekly";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";

beforeEach(() => setTestDayBundle());

function makeState(patch: Partial<State> = {}): State {
  const st = JSON.parse(wasm.new_state_json()) as State;
  return { ...st, ...patch };
}

describe("DS-234 周日收工完整周报", () => {
  it("汇总份额变化、本周大事、司机情绪与下周预报（含第8周大平台预警）", () => {
    const st = makeState({
      day: 50,
      playerShare: 0.34,
      playerPrevShare: 0.28,
      weeklyPraises: 3,
      weeklyComplaints: 1,
      rivals: [
        {
          id: "jbkp",
          name: "江北快跑",
          style: "merchant",
          farePlan: 1,
          priceCutDays: 0,
          inPriceWar: false,
          priceWarDays: 0,
          priceWarCooldown: 0,
          rating: 44,
          drivers: 6,
          signedZones: [],
          squatZones: [],
          weekOrders: 0,
          share: 0.26,
          prevShare: 0.28,
          cash: 8000,
          allied: false,
          acquired: false,
          retired: false,
          ally: { since: 0, fees: 0, sent: 0, done: 0, failed: 0, complaints: 0, income: 0, lastDay: 0, lastSent: 0, lastDone: 0, lastIncome: 0 },
        },
      ],
    });
    const save: Save = { state: st, saveSeed: 1 };
    setTestDayBundle({ info: { ...testDayView().info, day: 7, weekday: 6, month: 5, n: 492 }, date: "江城二年 五月八日（四月初五）周日" });
const r = recordWeekNight(save, {
      day: 49,
      done: 42,
      gross: 3680,
      rivalEvents: ["【旧将倒戈】第20天被你开除的「王师傅」转投「江北快跑」"],
      notes: ["【商户续约】聚福楼陈老板记得你帮过忙，续约时主动给返佣优惠 ¥300。"],
    });
    expect(r.isSunday).toBe(true);
    expect(r.report.week).toBe(7);

    const view = weeklyReportView({ ...r.report, state: st });
    const root = document.createElement("div");
    renderWeeklyReport(root, view, () => {});
    const txt = root.textContent ?? "";

    expect(txt).toContain("第 7 周 完整周报");
    expect(txt).toContain("34.0%（+6.0%）");
    expect(txt).toContain("全城第 1 名（同城对手"); // 历史线删夺冠：不再记连续周数
    expect(txt).toContain("本周大事");
    expect(txt).toContain("旧将倒戈");
    expect(txt).toContain("聚福楼陈老板");
    expect(txt).toContain("司机情绪");
    expect(txt).toContain("本周被夸 3 次");
    expect(txt).toContain("下周预报");
    expect(txt).toContain("万象出行大平台下周一正式进城");
  });
});
