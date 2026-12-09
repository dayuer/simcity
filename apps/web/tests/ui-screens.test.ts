// @vitest-environment jsdom
import { describe, expect, it, vi, beforeEach } from "vitest";
import { setTestDayBundle } from "./helpers-calendar";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import type { State } from "../../../games/daijia/web/core/api/gen";
import { BoardDom, boardView } from "../../../games/daijia/web/day/board";
import { ProcureDom, procureView } from "../../../games/daijia/web/day/procure";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import { renderMapTurfOverlay } from "../../../games/daijia/web/district/overlay";
import type { DistrictResp } from "../../../games/daijia/web/core/district/types";

beforeEach(() => setTestDayBundle());

const tables = JSON.parse(sim.tables_json()) as Tables;

function makeState(over: Partial<State> = {}): State {
  const base = JSON.parse(sim.new_state_json()) as State;
  return {
    ...base,
    day: 5,
    cash: 4200,
    earned: 3000,
    rating: 46,
    ch: 2,
    chSeen: 3,
    opened: true,
    up: { heat: false, station: true, manager: false, dashcam: false },
    ops: { coupon: true },
    ...over,
  };
}

describe("DS-127 经营看板与采购视图", () => {

  it("经营页不渲染购买/招人/培训按钮，包含要处理/运营活动/判断与开始今晚", () => {
    const root = document.createElement("div");
    const st = makeState();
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
    dom.render(
      root,
      boardView(st, tables, {
        companyName: "星夜代驾",
        charges: 6,
        stolenReports: [
          {
            id: 1,
            districtId: 1,
            slot: 2,
            slotName: "酒吧街·东段",
            attackerId: 99,
            attackerName: "快马代驾",
            won: true,
            createdAt: 1,
          },
        ],
      }),
    );

    expect(root.textContent).toContain("要处理");
    expect(root.textContent).toContain("酒吧街·东段被快马代驾抢走了");
    expect(root.textContent).toContain("运营活动");
    expect(root.textContent).toContain("今晚固定开销");
    expect(root.textContent).toContain("判断");
    expect(root.querySelector(".start-night")?.textContent).toContain("开始今晚");

    // 严禁在经营页渲染购买系统/装备或培训按钮
    const btnTexts = Array.from(root.querySelectorAll("button")).map((b) => b.textContent ?? "");
    expect(btnTexts.some((t) => t.includes("招一个司机") || t.includes("培训") || t.includes("锂电折叠车"))).toBe(false);
  });

  it("采购页包含车队系统/装备/司机，已有显示已有，未开放标第 N 章开放", () => {
    const root = document.createElement("div");
    const st = makeState({ ch: 0, up: { heat: false, station: false, manager: false, dashcam: false } });
    const dom = new ProcureDom({
      onBuyUpgrade: vi.fn(),
      onHire: vi.fn(),
      onHireSenior: vi.fn(),
      onSetShift: vi.fn(), onSetNoRemote: vi.fn(),
      onTrain: vi.fn(),
    });
    dom.render(root, procureView(st, tables));
    expect(root.textContent).toContain("车队系统");
    expect(root.textContent).toContain("装备");
    expect(root.textContent).toContain("司机");
    expect(root.textContent).not.toMatch(/天开放|章开放/); // 装备第 1 天就能买

    // 第 3 章已买 auto/ebike
    dom.render(root, procureView(makeState(), tables));
    expect(root.textContent).toContain("✓ 已有");
  });

  it("地盘叠加层第 10 天前不显示并提示第 10 天开放，之后显示三种线型与角标", () => {
    const overlay = document.createElement("div");
    renderMapTurfOverlay(overlay, {
      unlocked: false,
      data: null,
      myPlayerId: 10,
      onSelectTurf: vi.fn(),
    });
    expect(overlay.querySelector(".turf-grid-overlay")).toBeNull();
    expect(overlay.querySelector(".turf-corner")?.textContent).toContain("第 10 天开放");

    const data: DistrictResp = {
      district: { id: 1, name: "江城·1区", city: "jiangcheng", cityName: "江城", isMerged: false },
      turfs: Array.from({ length: 12 }, (_, i) => ({
        slot: i,
        category: "core",
        name: `商圈${i + 1}`,
        ownerId: i === 0 ? 10 : i === 1 ? 20 : null,
        ownerName: i === 0 ? "我的" : i === 1 ? "快马" : null,
        claimedAt: i < 2 ? 1000 : null,
        shieldUntil: null,
      })),
      earnedRank: [{ rank: 1, playerId: 10, companyName: "我的", score: 1000 }],
      seasonRank: [],
      online: [],
      offseason: false,
    };
    renderMapTurfOverlay(overlay, {
      unlocked: true,
      data,
      myPlayerId: 10,
      onSelectTurf: vi.fn(),
    });
    expect(overlay.querySelectorAll(".turf-box")).toHaveLength(12);
    expect(overlay.querySelector(".turf-box.mine")?.textContent).toContain("我的");
    expect(overlay.querySelector(".turf-box.other")?.textContent).toContain("快马");
    expect(overlay.querySelector(".turf-box.free")?.textContent).toContain("没人占");
    expect(overlay.querySelector(".turf-corner")?.textContent).toContain("地盘 1/12 · 片区 1 家车队");
  });
});
