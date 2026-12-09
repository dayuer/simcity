// @vitest-environment jsdom
import { describe, expect, it, beforeEach } from "vitest";
import { setTestDayBundle, testDayView } from "./helpers-calendar";
import type { State } from "../../../games/daijia/web/core/api/gen";
import { buildEveningNews, renderEveningNewsTicker } from "../../../games/daijia/web/hud/eveningNews";
import { preNightHudView, renderPreNightHud } from "../../../games/daijia/web/hud/preNightHud";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";

beforeEach(() => setTestDayBundle());

function makeState(patch: Partial<State> = {}): State {
  const st = JSON.parse(wasm.new_state_json()) as State;
  return { ...st, ...patch };
}

describe("DS-235 江城晚报滚动新闻", () => {
  it("汇总官司判决、对手倒闭、平台补贴与政策变化", () => {
    const st = makeState({
      day: 56,
      platformPhase: "subsidy",
      platformNews: ["第50天：【全城新闻】万象出行正式进军江城代驾！"],
      lawsuitLog: [
        {
          filedDay: 30,
          verdictDay: 45,
          claim: 12000,
          driver: "老张",
          layers: 1,
          strategy: "lawyer",
          won: true,
          cost: 800,
          payout: 0,
        },
      ],
      rivals: [
        {
          id: "jisu",
          name: "极速代驾",
          style: "price",
          farePlan: 0,
          priceCutDays: 0,
          inPriceWar: false,
          priceWarDays: 0,
          priceWarCooldown: 0,
          rating: 42,
          drivers: 0,
          signedZones: [],
          squatZones: [],
          weekOrders: 0,
          share: 0,
          prevShare: 0.2,
          cash: 0,
          allied: false,
          acquired: true,
          retired: false,
          ally: { since: 0, fees: 0, sent: 0, done: 0, failed: 0, complaints: 0, income: 0, lastDay: 0, lastSent: 0, lastDone: 0, lastIncome: 0 },
        },
      ],
    });

    // 政策变化是城市事实（policy_shock 事件）；节庆预告来自下一个节日
    setTestDayBundle(
      { info: { ...testDayView().info, events: ["policy_shock"] } },
      { day: 40, date: "江城三年 正月初三", name: "春节", tip: null },
    );
    const items = buildEveningNews(st);
    const joined = items.join(" | ");
    expect(joined).toContain("老张涉诉案宣判");
    expect(joined).toContain("极速代驾");
    expect(joined).toContain("万象出行");
    expect(joined).toContain("政策变化");
    expect(joined).toContain("节庆·预告");
    expect(joined).toContain("春节");

    const bar = renderEveningNewsTicker(document, items);
    expect(bar.textContent).toContain("江城晚报");
    expect(bar.textContent).toContain("老张涉诉案宣判");
  });

  it("开夜前 HUD 顶部渲染江城晚报新闻条", () => {
    const st = makeState({ day: 8 });
    const tables = {
      ...(JSON.parse(wasm.tables_json()) as Tables),
    };
    const v = preNightHudView(st, tables, {
      companyName: "夜鹰代驾",
      charges: 8,
      unreadReportsCount: 0,
    });
    const top = document.createElement("div");
    const mid = document.createElement("div");
    const bot = document.createElement("div");
    renderPreNightHud(top, mid, bot, v, {
      onOpenCompany: () => {},
      onOpenChapter: () => {},
      onOpenShop: () => {},
      onOpenReports: () => {},
      onStartNight: () => {},
      onBatchNight: () => {},
    });
    expect(top.querySelector(".hud-ticker")?.textContent).toContain("江城晚报");
  });
});
