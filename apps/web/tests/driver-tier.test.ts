// @vitest-environment jsdom
import { describe, expect, it, vi, beforeEach } from "vitest";
import { setTestDayBundle } from "./helpers-calendar";
import type { Command, State } from "../../../games/daijia/web/core/api/gen";
import { BoardDom, boardView } from "../../../games/daijia/web/day/board";
import { procureView } from "../../../games/daijia/web/day/procure";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import { renderShopPanel } from "../../../games/daijia/web/hud/panels";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";

beforeEach(() => setTestDayBundle());

function makeState(): State {
  const st = JSON.parse(wasm.new_state_json()) as State;
  st.drivers = [
    { id: 1, name: "老张", skill: 1, morale: 75, stars: 4.7, nights: 1, shiftOff: false, ebike: false, lastEarn: 0, orders: 0, deposit: 0, training: false, lowOrderStreak: 0, discontent: 0, unresolvedNights: 0, praiseCount: 0, lastTrips: 0, complainedDay: 0, complainedStreak: 0, complainedDiscontent: 0, temper: "steady", incomeEma: 0, idleEma: 0, noRemote: false, screened: false },
    { id: 2, name: "小李", skill: 1, morale: 75, stars: 4.7, nights: 3, shiftOff: false, ebike: false, lastEarn: 0, orders: 12, deposit: 0, training: false, lowOrderStreak: 0, discontent: 0, unresolvedNights: 0, praiseCount: 0, lastTrips: 0, complainedDay: 0, complainedStreak: 0, complainedDiscontent: 0, temper: "sharp", incomeEma: 0, idleEma: 0, noRemote: false, screened: false },
    { id: 3, name: "王师傅", skill: 1.05, morale: 80, stars: 4.85, nights: 8, shiftOff: false, ebike: true, lastEarn: 200, orders: 35, deposit: 0, training: false, lowOrderStreak: 0, discontent: 0, unresolvedNights: 0, praiseCount: 0, lastTrips: 0, complainedDay: 0, complainedStreak: 0, complainedDiscontent: 0, temper: "hothead", incomeEma: 0, idleEma: 0, noRemote: false, screened: false },
    { id: 4, name: "刘哥", skill: 1.08, morale: 85, stars: 4.95, nights: 20, shiftOff: false, ebike: true, lastEarn: 280, orders: 80, deposit: 0, training: false, lowOrderStreak: 0, discontent: 0, unresolvedNights: 0, praiseCount: 0, lastTrips: 0, complainedDay: 0, complainedStreak: 0, complainedDiscontent: 0, temper: "warm", incomeEma: 0, idleEma: 0, noRemote: false, screened: false },
  ];
  return st;
}

describe("DS-177 车行司机页等级与看板等级分布", () => {
  const tables = JSON.parse(wasm.tables_json()) as Tables;

  it("等级徽章、新手/老手合并人头与距下一级提示正确", () => {
    const st = makeState();
    const v = procureView(st, tables);
    expect(v.tierCounts).toEqual({
      bronze: 1,
      silver: 1,
      gold: 1,
      king: 1,
      novice: 2,
      veteran: 2,
    });
    expect(v.tierSummary).toContain("新手 2（青铜 1 · 白银 1）");
    expect(v.tierSummary).toContain("老手 2（黄金 1 · 王者 1）");
    expect(v.driverCount).toBe(4);

    const sheet = document.createElement("div");
    renderShopPanel(sheet, v, st, "driver", {
      onTab: () => {},
      onBuyUpgrade: () => {},
      onHire: () => {},
      onHireSenior: () => {},
      onTrain: () => {},
      onSetShift: () => {}, onSetNoRemote: () => {},
      onClose: () => {},
    });
    expect(sheet.querySelector(".shop-tier-sum")?.textContent).toContain("新手 2");
    // 司机页只数人头，不列名单（老板要求）：没有逐人行，也不出现司机名字
    expect(sheet.querySelectorAll(".shop-driver-row")).toHaveLength(0);
    for (const d of st.drivers) expect(sheet.textContent).not.toContain(d.name);
  });

  it("按等级抽成按钮触发对应 setTierTake Command", () => {
    const st = makeState();
    const sent: Command[] = [];
    const sheet = document.createElement("div");
    renderShopPanel(sheet, procureView(st, tables), st, "driver", {
      onTab: () => {},
      onBuyUpgrade: () => {},
      onHire: () => {},
      onHireSenior: () => {},
      onTrain: () => {},
      onSetShift: () => {}, onSetNoRemote: () => {},
      onSetTierTake: (tier, i) => sent.push({ type: "setTierTake", tier, i }),
      onClose: () => {},
    });

    const bronze20 = sheet.querySelector<HTMLButtonElement>(
      'button[data-action="set-tier-take"][data-tier="bronze"][data-take="3"]',
    );
    const gold10 = sheet.querySelector<HTMLButtonElement>(
      'button[data-action="set-tier-take"][data-tier="gold"][data-take="1"]',
    );
    expect(bronze20).not.toBeNull();
    expect(gold10).not.toBeNull();
    bronze20!.click();
    gold10!.click();
    expect(sent).toEqual([
      { type: "setTierTake", tier: "bronze", i: 3 },
      { type: "setTierTake", tier: "gold", i: 1 },
    ]);
  });

  it("看板显示司机等级分布与一句说明", () => {
    const st = makeState();
    const bv = boardView(st, tables, {
      companyName: "夜鹰代驾",
      charges: 3,
      stolenReports: [],
    });
    expect(bv.tierDist.summary).toContain("新手 2（青铜 1 · 白银 1）");
    expect(bv.tierDist.summary).toContain("老手 2（黄金 1 · 王者 1）");

    const root = document.createElement("div");
    const dom = new BoardDom({
      onSettings: vi.fn(),
      onCounterAttack: vi.fn(),
      onCardChoice: vi.fn(),
      onToggleOp: vi.fn(),
      onSetPrice: vi.fn(),
      onSetTake: vi.fn(),
      onGoProcure: vi.fn(),
      onStartNight: vi.fn(),
      onBatchNight: vi.fn(),
    });
    dom.render(root, bv);
    expect(root.querySelector(".board-tier-dist")?.textContent).toBe(bv.tierDist.summary);
    expect(root.querySelector(".board-tier-note")?.textContent).toContain("VIP");
  });
});
