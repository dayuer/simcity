// @vitest-environment jsdom
import { describe, expect, it, beforeEach } from "vitest";
import { setTestDayBundle, testDayView, type DayView } from "./helpers-calendar";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import type { State } from "../../../games/daijia/web/core/api/gen";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import { GAMEPLAY } from "./gameplay";
import { dashboardView } from "../../../games/daijia/web/hud/dashboard";
import { renderOpsPanel } from "../../../games/daijia/web/hud/panels";
import { preNightHudView, renderPreNightHud } from "../../../games/daijia/web/hud/preNightHud";
import { recordWeekNight, type Save } from "../../../games/daijia/web/core/save";
import { renderWeeklyReport, weeklyReportView } from "../../../games/daijia/web/summary/weekly";

beforeEach(() => setTestDayBundle());

const tables = JSON.parse(sim.tables_json()) as Tables;

function makeState(over: Partial<State> = {}): State {
  const base = JSON.parse(sim.new_state_json()) as State;
  return {
    ...base,
    day: 5,
    cash: 2500,
    rating: 45,
    opened: true,
    ...over,
  };
}

describe("DS-204 W1 前端展示", () => {
  it("开工前 HUD 显示真实日期，档期提示和天气在旁边", () => {
    // 周五（demandDow 4）：日期来自 wasm 的 day_info_json；「本周最忙的一晚」挪进天气胶囊
    setTestDayBundle({ info: { ...testDayView().info, day: 5, weekday: 4, month: 5, n: 504 }, demandDow: 4, date: "江城二年 五月六日（四月初三）周五" });
    const st = makeState({ day: 5 });
    const v = preNightHudView(st, tables, {
      companyName: "夜鹰代驾",
      charges: 4,
      unreadReportsCount: 0,
    });
    expect(v.dowText).toBe("江城二年 五月六日（四月初三）周五");
    expect(v.weatherText).toContain("本周最忙的一晚");

    const top = document.createElement("div");
    const mid = document.createElement("div");
    const bottom = document.createElement("div");
    renderPreNightHud(top, mid, bottom, v, {
      onOpenCompany: () => {},
      onOpenChapter: () => {},
      onOpenShop: () => {},
      onOpenReports: () => {},
      onOpenDashboard: () => {},
      onStartNight: () => {},
      onBatchNight: () => {},
    });
    // 日期胶囊：真实日期 + 档期提示（Milestone 验收格式「江城二年 五月二日（三月三十）周一 · 劳动节」同源）
    expect(top.querySelector(".hud-wx-pill")?.textContent).toContain("江城二年 五月六日（四月初三）周五");
    expect(top.querySelector(".hud-wx-pill")?.textContent).toContain("本周最忙的一晚");
  });

  it("经营看板显示本周单量 vs 上周", () => {
    const st = makeState({ day: 10 });
    const dv = dashboardView(st, tables, null, { orders: 86, prevOrders: 72 });
    const scale = dv.sections.find((s) => s.title === "规模")!;
    const item = scale.items.find((m) => m.key === "weekOrders")!;
    expect(item.name).toBe("本周单量");
    expect(item.value).toBe("86 单（上周 72）");
  });

  it("运营面板展示四档起步价 ¥39 / 59 / 79 / 99", () => {
    const sh = document.createElement("div");
    renderOpsPanel(
      sh,
      makeState({ farePlan: 1 }),
      { ...tables, farePlans: GAMEPLAY.farePlans, tiers: GAMEPLAY.tiers },
      { onToggleOp: () => {}, onClose: () => {} },
    );
    expect(sh.textContent).toContain("¥39 / 59 / 79 / 99");
  });

  it("周日收工累计周报并渲染简版周报（单量、营收、份额占位）", () => {
    // 第 7 晚是周日（2011-05-08）：周报按 DayInfo.weekday == 6 判断（D8）
    setTestDayBundle({ info: { ...testDayView().info, day: 7, weekday: 6, month: 5, n: 492 } as DayView["info"], date: "江城二年 五月八日（四月初五）周日" });
    const save: Save = { state: makeState({ day: 7 }), saveSeed: 1 };
    const r = recordWeekNight(save, { day: 7, done: 18, gross: 1420 });
    expect(r.isSunday).toBe(true);
    expect(r.report.week).toBe(1);
    const view = weeklyReportView(r.report);
    const root = document.createElement("div");
    renderWeeklyReport(root, view, () => {});
    expect(root.textContent).toContain("第 1 周 周报");
    expect(root.textContent).toContain("18 单");
    expect(root.textContent).toContain("¥1,420");
    expect(root.textContent).toContain("占位");
  });
});
