// @vitest-environment jsdom
import { describe, expect, it, beforeEach } from "vitest";
import { setTestDayBundle } from "./helpers-calendar";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import type { State } from "../../../games/daijia/web/core/api/gen";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import { dashboardView, renderDashboardPanel } from "../../../games/daijia/web/hud/dashboard";

beforeEach(() => setTestDayBundle());

const tables = JSON.parse(sim.tables_json()) as Tables;

function makeState(): State {
  const base = JSON.parse(sim.new_state_json()) as State;
  return {
    ...base,
    day: 8,
    cash: 5200,
    earned: 3000,
    rating: 46,
    rivals: [
      { id: "jbkp", name: "江北快跑", style: "merchant", farePlan: 1, priceCutDays: 0, inPriceWar: false, priceWarDays: 0, priceWarCooldown: 0, rating: 44, drivers: 6, signedZones: ["food"], squatZones: ["night"], weekOrders: 10, share: 0.27, prevShare: 0.28, cash: 8000, allied: false, acquired: false, retired: false, ally: { since: 0, fees: 0, sent: 0, done: 0, failed: 0, complaints: 0, income: 0, lastDay: 0, lastSent: 0, lastDone: 0, lastIncome: 0 } },
      { id: "jisu", name: "极速代驾", style: "price", farePlan: 1, priceCutDays: 2, inPriceWar: false, priceWarDays: 0, priceWarCooldown: 0, rating: 42, drivers: 5, signedZones: [], squatZones: [], weekOrders: 12, share: 0.25, prevShare: 0.26, cash: 7000, allied: false, acquired: false, retired: false, ally: { since: 0, fees: 0, sent: 0, done: 0, failed: 0, complaints: 0, income: 0, lastDay: 0, lastSent: 0, lastDone: 0, lastIncome: 0 } },
      { id: "xingtu", name: "星途代驾", style: "service", farePlan: 1, priceCutDays: 0, inPriceWar: false, priceWarDays: 0, priceWarCooldown: 0, rating: 47, drivers: 5, signedZones: [], squatZones: [], weekOrders: 8, share: 0.22, prevShare: 0.24, cash: 9000, allied: false, acquired: false, retired: false, ally: { since: 0, fees: 0, sent: 0, done: 0, failed: 0, complaints: 0, income: 0, lastDay: 0, lastSent: 0, lastDone: 0, lastIncome: 0 } },
    ],
    playerWeekOrders: 15,
    playerShare: 0.26,
    playerPrevShare: 0.22,
    rivalNews: [
      "第7晚：极速代驾推出 88 折夜间特惠，抢走部分散客单。",
      "第6晚：江北快跑抢签了「餐饮街」多家商户，该商圈单量承压。",
    ],
  };
}

describe("W5 经营看板全城份额排名与对手动态", () => {
  it("按份额降序渲染全城份额排名，且份额加总为 100%", () => {
    const st = makeState();
    const v = dashboardView(st, tables);
    const rankSec = v.sections.find((s) => s.title === "全城份额排名");
    expect(rankSec).toBeDefined();
    expect(rankSec!.items).toHaveLength(4);
    expect(rankSec!.items[0].name).toContain("#1 江北快跑");
    expect(rankSec!.items[1].name).toContain("#2 本公司");
    expect(rankSec!.items[1].value).toContain("26.0%");
    expect(rankSec!.items[1].value).toContain("+4.0%");

    const newsSec = v.sections.find((s) => s.title === "对手动态");
    expect(newsSec).toBeDefined();
    expect(newsSec!.items).toHaveLength(2);
    expect(newsSec!.items[0].desc).toContain("极速代驾");

    const sheet = document.createElement("div");
    const hdr = document.createElement("div");
    renderDashboardPanel(sheet, v, hdr);
    expect(sheet.textContent).toContain("全城份额排名");
    expect(sheet.textContent).toContain("江北快跑");
    expect(sheet.textContent).toContain("极速代驾");
    expect(sheet.textContent).toContain("星途代驾");
  });
});
