// @vitest-environment jsdom
import { describe, expect, it, vi, beforeEach } from "vitest";
import { setTestDayBundle } from "./helpers-calendar";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import type { State } from "../../../games/daijia/web/core/api/gen";
import { procureView } from "../../../games/daijia/web/day/procure";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import type { DistrictResp, ReportView, TurfView } from "../../../games/daijia/web/core/district/types";
import {
  createPanelTabs,
  renderOpsPanel,
  renderRankPanel,
  renderReportsPanel,
  renderShopPanel,
  renderTurfPanel,
} from "../../../games/daijia/web/hud";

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

describe("DS-143 车行、运营、排行、战报、商圈详情面板", () => {
  it("车行面板包含红绶带、3页签、两列商品卡、已拥有印章、推荐角标；招人横幅只在司机页（不设人数上限）", () => {
    const sh = document.createElement("div");
    const st = makeState({ day: 10 }); // 装备第 10 天开放，推荐角标只给已开放的热区预测
    const v = procureView(st, tables);
    const onBuy = vi.fn();
    renderShopPanel(sh, v, st, "equip", {
      onTab: vi.fn(),
      onBuyUpgrade: onBuy,
      onHire: vi.fn(),
      onHireSenior: vi.fn(),
      onSetShift: vi.fn(), onSetNoRemote: vi.fn(),
      onTrain: vi.fn(),
      onClose: vi.fn(),
    });

    expect(sh.querySelector(".hud-ribbon")?.textContent).toBe("车 行");
    expect(sh.querySelectorAll(".shop-tab-btn")).toHaveLength(3);
    expect(sh.querySelector(".shop-owned-stamp")?.textContent).toBe("已拥有");
    renderShopPanel(sh, v, st, "sys", {
      onTab: vi.fn(), onBuyUpgrade: onBuy, onHire: vi.fn(), onHireSenior: vi.fn(),
      onSetShift: vi.fn(), onSetNoRemote: vi.fn(), onTrain: vi.fn(), onClose: vi.fn(),
    });
    expect(sh.querySelector(".shop-rec-badge")?.textContent).toBe("推荐");
    // 招人横幅只在「司机」页（系统页不重复出现）
    expect(sh.querySelector(".shop-hire-banner")).toBeNull();

    // 不设人数上限：30 人时只要钱够照样能招，没有「满员」
    const many = Array.from({ length: 30 }, (_, i) => ({ ...st.drivers[0]!, id: i + 1 }));
    const stMany = makeState({ drivers: many, cash: 100000 });
    renderShopPanel(sh, procureView(stMany, tables), stMany, "driver", {
      onTab: vi.fn(),
      onBuyUpgrade: vi.fn(),
      onHire: vi.fn(),
      onHireSenior: vi.fn(),
      onSetShift: vi.fn(), onSetNoRemote: vi.fn(),
      onTrain: vi.fn(),
      onClose: vi.fn(),
    });
    const hireBtn = sh.querySelector('[data-action="hire-driver"]') as HTMLButtonElement;
    expect(hireBtn.disabled).toBe(false);
    expect(sh.textContent).not.toContain("满员");
    expect(sh.querySelector(".shop-hire-title")?.textContent).toContain("现有 30 人");
    const seniorBtn = sh.querySelector('[data-action="hire-senior"]') as HTMLButtonElement;
    expect(seniorBtn.disabled).toBe(false);
  });

  it("运营面板渲染横条卡、像素拨杆开关与今晚固定开销", () => {
    const sh = document.createElement("div");
    const st = makeState();
    const onToggle = vi.fn();
    renderOpsPanel(sh, st, tables, { onToggleOp: onToggle, onClose: vi.fn() });

    expect(sh.querySelector(".hud-ribbon")?.textContent).toBe("运 营");
    expect(sh.querySelector(".ops-foot")?.textContent).toContain("今晚固定开销");
    const sw = sh.querySelector(".px-toggle") as HTMLButtonElement;
    expect(sw).not.toBeNull();
    sw.click();
    expect(onToggle).toHaveBeenCalledTimes(1);
  });

  it("排行、战报、商圈详情使用 textContent 且支持抢回来/挑战", () => {
    const sh = document.createElement("div");
    const data: DistrictResp = {
      district: { id: 1, name: "江北一区", city: "jiangcheng", cityName: "江城", isMerged: false },
      turfs: [],
      earnedRank: [{ rank: 1, playerId: 1, companyName: "<img src=x>第一名", score: 9999 }],
      seasonRank: [{ rank: 2, playerId: 2, companyName: "第二名", score: 88 }],
      online: [],
      offseason: false,
    };
    renderRankPanel(sh, { data, myPlayerId: 1, onClose: vi.fn() });
    expect(sh.querySelector("img")).toBeNull();
    expect(sh.querySelector(".rank-name")?.textContent).toBe("<img src=x>第一名");

    const reports: ReportView[] = [
      { id: 1, districtId: 1, slot: 2, slotName: "酒吧街·东段", attackerId: 9, attackerName: "快马代驾", won: true, createdAt: 100 },
    ];
    const onCounter = vi.fn();
    renderReportsPanel(sh, { reports, onCounterAttack: onCounter, onMarkAllRead: vi.fn(), onClose: vi.fn() });
    const counterBtn = sh.querySelector(".report-counter-btn") as HTMLButtonElement;
    expect(counterBtn.textContent).toBe("抢回来");
    counterBtn.click();
    expect(onCounter).toHaveBeenCalledWith(reports[0]);

    const turf: TurfView = { slot: 2, category: "core", name: "酒吧街·东段", ownerId: 9, ownerName: "快马代驾", claimedAt: 1, shieldUntil: null };
    const onChallenge = vi.fn();
    renderTurfPanel(sh, { turf, myPlayerId: 1, tokens: 3, online: true, onChallenge, onClose: vi.fn() });
    expect(sh.querySelector(".hud-ribbon")?.textContent).toBe("商圈详情");
    const chBtn = sh.querySelector(".px-btn") as HTMLButtonElement;
    chBtn.click();
    expect(onChallenge).toHaveBeenCalledWith(2);
  });
});

describe("运营手段按阶段解锁：面板和 sim 一致", () => {
  it("第 1 阶段只开阶段 1 手段，未解锁的报错、晋升后解锁", () => {
    const st = makeState({ day: 1, ch: 0, ops: {} });
    const sh = document.createElement("div");
    renderOpsPanel(sh, st, tables, { onToggleOp: vi.fn(), onClose: vi.fn() });
    const cards = [...sh.querySelectorAll(".ops-card")];
    const lockedCount = cards.filter((c) => c.classList.contains("locked")).length;
    expect(lockedCount).toBeGreaterThan(0);
    expect(sh.textContent).toContain("解锁");
    for (const op of tables.ops) {
      const reqCh = tables.chapters.find((c) => c.ops.includes(op.key))?.n ?? tables.chapters.length + 1;
      const out = JSON.parse(sim.apply_command_json(JSON.stringify(st), JSON.stringify({ type: "toggleOp", key: op.key })));
      if (reqCh <= 1) {
        expect(out.error, op.n).toBeFalsy();
      } else {
        expect(out.error, op.n).toBeTruthy();
      }
    }
  });
});

describe("招司机不设人数上限（sim v13，前端用的就是这份 wasm）", () => {
  it("连招 16 人（新手、老手混着招）都成功，老手是 ★4.85", () => {
    let st = makeState({ drivers: [], cash: 100000 });
    for (let i = 0; i < 16; i++) {
      const out = JSON.parse(sim.apply_command_json(JSON.stringify(st), JSON.stringify({ type: "hire", senior: i % 4 === 0 })));
      expect(out.error, `第 ${i + 1} 个`).toBeFalsy();
      st = out.state;
    }
    expect(st.drivers).toHaveLength(16);
    const v = procureView(st, tables);
    expect(v.veterans.count).toBe(4);
    expect(v.novices.count).toBe(12);
    expect(sim.sim_version()).toBeGreaterThanOrEqual(54);
    // 司机页只数人头，不列名单
    const sh = document.createElement("div");
    renderShopPanel(sh, v, st, "driver", {
      onTab: vi.fn(), onBuyUpgrade: vi.fn(), onHire: vi.fn(), onHireSenior: vi.fn(),
      onTrain: vi.fn(), onSetShift: vi.fn(), onSetNoRemote: vi.fn(), onClose: vi.fn(),
    });
    expect(sh.querySelector(".shop-driver-list")).toBeNull();
    expect(sh.textContent).not.toContain(st.drivers[0]!.name);

  });
});

describe("DS-172 车行司机页卖电动车，看板和结算显示佣金与每单保险", () => {
  it("车行司机页有「推荐电动车」按钮且无强制配车，装备页无锂电折叠车，点击触发回调与 sim Command", () => {
    const sh = document.createElement("div");
    const st = makeState({ day: 10 });
    st.drivers[0]!.ebike = true;
    const onRecommendEbike = vi.fn();
    renderShopPanel(sh, procureView(st, tables), st, "driver", {
      onTab: vi.fn(),
      onBuyUpgrade: vi.fn(),
      onHire: vi.fn(),
      onHireSenior: vi.fn(),
      onTrain: vi.fn(),
      onSetShift: vi.fn(), onSetNoRemote: vi.fn(),
      onRecommendEbike,
      onClose: vi.fn(),
    });
    const recBtn = sh.querySelector("[data-action='recommend-ebike']") as HTMLButtonElement;
    expect(recBtn).not.toBeNull();
    expect(recBtn.textContent).toContain("推荐电动车");
    expect(sh.textContent).not.toContain("强制配车");
    expect(sh.textContent).toContain(`电动车（1/${st.drivers.length} 人已有）`);
    recBtn.click();
    expect(onRecommendEbike).toHaveBeenCalledTimes(1);

    // 装备页不再有锂电折叠车
    const shEquip = document.createElement("div");
    renderShopPanel(shEquip, procureView(st, tables), st, "equip", {
      onTab: vi.fn(),
      onBuyUpgrade: vi.fn(),
      onHire: vi.fn(),
      onHireSenior: vi.fn(),
      onTrain: vi.fn(),
      onSetShift: vi.fn(), onSetNoRemote: vi.fn(),
      onClose: vi.fn(),
    });
    expect(shEquip.textContent).not.toContain("锂电折叠车");
  });

  it("看板显示「电动车佣金」「每单保险」，收工结算只列今晚的每单保险", async () => {
    const { settleView } = await import("../../../games/daijia/web/summary/settle");
    const { dashboardView, renderDashboardPanel } = await import("../../../games/daijia/web/hud/dashboard");
    const st = makeState({ ebikeComm: 1200 });
    const dash = document.createElement("div");
    renderDashboardPanel(dash, dashboardView(st, tables), document.createElement("div"));
    expect(dash.textContent).toContain("电动车佣金");
    expect(dash.textContent).toContain("¥1,200");
    expect(dash.textContent).toContain("每单保险");
    expect(dash.textContent).toContain(`¥${tables.insurance.perOrder}/单`);
    expect(dash.textContent).toContain("从司机这一单的收入里扣");

    const zeroBook = {
      done: 10, lost: 1, gross: 1000, commission: 320, driverNet: 700,
      subsidy: 0, promoSubsidy: 0, reserve: 20, channel: 0, allyIncome: 0,
    };
    const zeroFlow = {
      orderCash: 280, allyIncome: 0, arCollected: 0, opsFixed: 0, labor: 0, systemFee: 0,
      ads: 0, events: 0, retain: 0, warBurn: 0, ebikeComm: 0, accident: 0, lawsuit: 0,
      hireTrain: 0, capex: 0, expansion: 0, turfReward: 0,
        contractFee: 0, platformPayout: 0, contractPenalty: 0, insPremium: 0, subsidyTopUp: 0, rent: 0,
    };
    const sv = settleView(
      {
        day: 5, done: 10, lost: 1, late: 0, snatched: 0,
        gross: 1000, pay: 700, company: 300, ins: 20, opsCost: 0,
        laborCost: 0, systemFee: 0, casesNew: 0, casesHandled: 0, casesBacklog: 0, casesAvg7: 0,
        users0: 400, usersNew: 5, usersGone: 2, users1: 403, keep: 0.9,
        rating0: 4.5, rating1: 4.6, cash0: 3000, net: 280,
        quits: [], notes: [], end: "normal", decs: 0, complaints: 0, arAdded: 0, arCollected: 0,
        accidents: 0, accidentHeavy: 0, accidentPaid: 0, accidentList: [], lawsuits: [], rivalEvents: [], platformEvents: [], overflowOrders: 0, overflowIncome: 0, overflowFailed: 0, overflowComplaints: 0, overflowFull: 0, strandedOff: 0, strandedRefuse: 0, drivers: [], recruits: [], starved: 0, surgeQuit: 0,
        book: zeroBook, flow: zeroFlow, driverAccidentPaid: 0,
      },
      "春 · 晴",
      { ebikeComm: 1200, insurance: tables.insurance },
    );
    expect(sv.rows.some(([k, v]) => k === "司机保险（司机出）" && v === "-¥20")).toBe(true);
    // 佣金是白天一次性进账的累计数，不放进「今晚」的账本
    expect(sv.rows.some(([k]) => k === "电动车佣金")).toBe(false);
    expect(sv.costNote).toContain("公司不出");
  });

  it("收工结算晨报：商圈溢价劝退、司机干坐各一行（规格 2026-11-21 §5.4）", async () => {
    const { settleView } = await import("../../../games/daijia/web/summary/settle");
    const sv = settleView(
      {
        day: 6, done: 8, lost: 0, late: 0, snatched: 0,
        gross: 900, pay: 600, company: 300, ins: 16, opsCost: 0,
        laborCost: 0, systemFee: 0, casesNew: 0, casesHandled: 0, casesBacklog: 0, casesAvg7: 0,
        users0: 400, usersNew: 2, usersGone: 1, users1: 401, keep: 0.9,
        rating0: 4.5, rating1: 4.55, cash0: 3000, net: 284,
        quits: [], notes: [], end: "normal", decs: 0, complaints: 0, arAdded: 0, arCollected: 0,
        accidents: 0, accidentHeavy: 0, accidentPaid: 0, accidentList: [], lawsuits: [], rivalEvents: [], platformEvents: [], overflowOrders: 0, overflowIncome: 0, overflowFailed: 0, overflowComplaints: 0, overflowFull: 0, strandedOff: 0, strandedRefuse: 0, drivers: [], recruits: [], starved: 2, surgeQuit: 3,
        book: {
          done: 8, lost: 0, gross: 900, commission: 316, driverNet: 600,
          subsidy: 0, promoSubsidy: 0, reserve: 16, channel: 0, allyIncome: 0,
        },
        flow: {
          orderCash: 284, allyIncome: 0, arCollected: 0, opsFixed: 0, labor: 0, systemFee: 0,
          ads: 0, events: 0, retain: 0, warBurn: 0, ebikeComm: 0, accident: 0, lawsuit: 0,
          hireTrain: 0, capex: 0, expansion: 0, turfReward: 0,
        contractFee: 0, platformPayout: 0, contractPenalty: 0, insPremium: 0, subsidyTopUp: 0, rent: 0,
        },
        driverAccidentPaid: 0,
      },
      "春 · 晴",
      { ebikeComm: 0, insurance: tables.insurance },
    );
    expect(sv.notes).toContain("嫌贵走了 3 单（商圈溢价）");
    expect(sv.notes).toContain("2 个司机干坐了一宿");
  });
});

describe("面板页签（经营：看板/活动/价格方案；战报：战报/排行）", () => {
  const BIZ = [
    { key: "dash", label: "看板" },
    { key: "ops", label: "活动" },
    { key: "price", label: "价格方案" },
  ];

  it("页签条标出当前页，点别的页签才触发切换", () => {
    const pick = vi.fn();
    const bar = createPanelTabs(document, BIZ, "ops", pick);
    const tabs = [...bar.querySelectorAll<HTMLButtonElement>(".hud-tab")];
    expect(tabs.map((t) => t.textContent)).toEqual(["看板", "活动", "价格方案"]);
    expect(tabs.map((t) => t.getAttribute("aria-selected"))).toEqual(["false", "true", "false"]);
    tabs[1].click();
    expect(pick).not.toHaveBeenCalled();
    tabs[2].click();
    expect(pick).toHaveBeenCalledWith("price");
  });

  it("活动面板并进经营：标题换成「经 营」，页签条紧跟在标题下面，开关照常能点", () => {
    const sh = document.createElement("div");
    const onToggleOp = vi.fn();
    const bar = createPanelTabs(document, BIZ, "ops", vi.fn());
    renderOpsPanel(sh, makeState(), tables, { title: "经 营", tabBar: bar, onToggleOp, onClose: vi.fn() });
    expect(sh.querySelector(".hud-ribbon")?.textContent).toBe("经 营");
    expect(sh.children[1]).toBe(bar);
    sh.querySelector<HTMLButtonElement>(".px-toggle")?.click();
    expect(onToggleOp).toHaveBeenCalledTimes(1);
  });

  it("排行并进战报：标题是「战 报」，页签条在标题下面", () => {
    const sh = document.createElement("div");
    const bar = createPanelTabs(document, [{ key: "reports", label: "战报" }, { key: "rank", label: "排行" }], "rank", vi.fn());
    renderRankPanel(sh, { title: "战 报", tabBar: bar, data: null, myPlayerId: null, onClose: vi.fn() });
    expect(sh.querySelector(".hud-ribbon")?.textContent).toBe("战 报");
    expect(sh.children[1]).toBe(bar);
  });
});
