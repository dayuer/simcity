// @vitest-environment jsdom
// DS-288 网页侧：车行司管卡 / 客服卡（能加减人、超出覆盖标黄）、白天顶栏客服积压红点、
// 结算页「人工」「系统服务费」两行、看板四个新指标。价格一律来自 sim 的 tables_json。
import { describe, expect, it, vi, beforeEach } from "vitest";
import { setTestDayBundle } from "./helpers-calendar";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import type { NightSummary, State } from "../../../games/daijia/web/core/api/gen";
const reviewOf = (st: State) => JSON.parse(sim.review_json(JSON.stringify(st))) as never;
import { procureView, renderStaffCards } from "../../../games/daijia/web/day/procure";
import { cashRunway, managerCover, nightFixedCost, systemFeeEstimate, type Tables } from "../../../games/daijia/web/core/day/tables";
import { dashboardView } from "../../../games/daijia/web/hud/dashboard";
import { preNightHudView, renderPreNightHud } from "../../../games/daijia/web/hud/preNightHud";
import { settleView } from "../../../games/daijia/web/summary/settle";

beforeEach(() => setTestDayBundle());

const tables = JSON.parse(sim.tables_json()) as Tables;

/** 从新档起步，用真实的 sim 命令摆出一个「司管 2 人 / 车队 19 人 / 客服 2 人」的车行。 */
function staffedState(): State {
  let st = JSON.parse(sim.new_state_json()) as State;
  // 开司管岗位要第 2 章起（up_open_at_ch），直接摆到自由经营的 ch=4
  st = { ...st, day: 30, cash: 500_000, ch: 4 };
  const cmd = (c: unknown) => {
    st = JSON.parse(sim.apply_command_json(JSON.stringify(st), JSON.stringify(c))).state as State;
  };
  cmd({ type: "buyUpgrade", key: "manager" }); // 开岗（含第 1 名）
  cmd({ type: "hireManager" }); // 第 2 名
  // 新档自带几名司机，招到 19 人为止（招人不设人数上限，v13）
  while (st.drivers.length < 19) cmd({ type: "hire", senior: false, deposit: false, training: false });
  cmd({ type: "setCs", n: 2 });
  return st;
}

describe("DS-288 车行人力卡", () => {
  it("司管卡报「司管 2 人 · 管 16 人 / 车队 19 人（3 人没人管）」并标黄", () => {
    const st = staffedState();
    expect(st.staff.managers).toBe(2);
    expect(st.drivers.length).toBe(19);
    const v = procureView(st, tables);
    expect(v.staff.cover).toBe(managerCover(tables, 2));
    expect(v.staff.uncovered).toBe(19 - managerCover(tables, 2));

    const onHireManager = vi.fn();
    const onFireManager = vi.fn();
    const box = renderStaffCards(document, v, { onHireManager, onFireManager });
    const card = box.querySelector("[data-card='manager']")!;
    expect(card.className).toContain("warn"); // 3 人没人管 → 标黄
    expect(card.textContent).toContain("司管 2 人 · 管 16 人 / 车队 19 人（3 人没人管）");
    expect(card.textContent).toContain("再雇一名 ¥800");
    expect(card.textContent).toContain("每晚 ¥120");

    (card.querySelector("[data-action='hire-manager']") as HTMLButtonElement).click();
    expect(onHireManager).toHaveBeenCalledTimes(1);
    (card.querySelector("[data-action='fire-manager']") as HTMLButtonElement).click();
    expect(onFireManager).toHaveBeenCalledTimes(1);
  });

  it("覆盖够时不标黄；没开岗时是「开岗 ¥6,000」", () => {
    const st = staffedState();
    // 车队缩到覆盖以内：19 → 16 人（司管照样 2 人，管 16 人）
    const fewer: State = {
      ...st,
      drivers: st.drivers.slice(0, managerCover(tables, st.staff.managers)),
    };
    const v = procureView(fewer, tables);
    const box = renderStaffCards(document, v, {});
    expect(box.querySelector("[data-card='manager']")!.className).not.toContain("warn");
    expect(box.querySelector("[data-card='manager']")!.textContent).toContain("管 16 人 / 车队 16 人");

    const fresh = JSON.parse(sim.new_state_json()) as State;
    const v2 = procureView({ ...fresh, day: 30, cash: 100_000, ch: 4 }, tables);
    expect(v2.staff.post).toBe(false);
    expect(v2.staff.lockedDay).toBeNull();
    const box2 = renderStaffCards(document, v2, {});
    expect(box2.querySelector("[data-card='manager']")!.textContent).toContain("开岗 ¥6,000");

    // 第 1 章还没到第 2 章：sim 的 BuyUpgrade 会拒（op_locked），卡片直接说清楚
    const v3 = procureView({ ...fresh, day: 1, cash: 100_000, ch: 0 }, tables);
    expect(v3.staff.canOpen).toBe(false);
    expect(v3.staff.lockedStage).toBe(2);
    const box3 = renderStaffCards(document, v3, {});
    expect(box3.querySelector("[data-card='manager']")!.textContent).toContain("升到「小车队」解锁");
  });

  it("客服卡报「能办几件 / 近 7 晚日均 / 积压」，步进器加减人", () => {
    const st = staffedState();
    const ranged: State = {
      ...st,
      caseHistory: [3, 4, 5, 6, 7, 8, 9],
      cases: [1, 2, 3].map((d) => ({
        kind: "complaint" as const,
        weight: 1,
        day: d,
        driverId: null,
        claim: 0,
        sued: false,
        escalated: false,
      })),
    };
    const v = procureView(ranged, tables);
    // 老板 2 件 + 2 名客服 × 6 件 = 14 件/晚
    expect(v.cs.capacity).toBe(tables.staff.bossCases + 2 * tables.staff.csCases);
    expect(v.cs.avg7).toBeCloseTo(6, 6);
    expect(v.cs.backlog).toBe(3);

    const onSetCs = vi.fn();
    const box = renderStaffCards(document, v, { onSetCs });
    const card = box.querySelector("[data-card='cs']")!;
    expect(card.className).toContain("alert"); // 有积压 → 红字红边（标黄只留给司管超覆盖）
    expect(card.textContent).toContain("客服 2 人 · 每晚能办 14 件 · 近 7 晚日均 6.0 件 · 积压 3 件");
    (card.querySelector("[data-action='cs-less']") as HTMLButtonElement).click();
    expect(onSetCs).toHaveBeenLastCalledWith(1);
    (card.querySelector("[data-action='cs-more']") as HTMLButtonElement).click();
    expect(onSetCs).toHaveBeenLastCalledWith(3);
  });
});

describe("DS-288 白天顶栏红点", () => {
  const hud = () => ({
    top: document.createElement("div"),
    mid: document.createElement("div"),
    bottom: document.createElement("div"),
  });

  it("有积压时顶栏出红点，点开去车行系统页", () => {
    const st = staffedState();
    const withBacklog: State = {
      ...st,
      cases: [
        { kind: "complaint", weight: 1, day: 30, driverId: null, claim: 0, sued: false, escalated: false },
        { kind: "lightAccident", weight: 2, day: 30, driverId: 3, claim: 800, sued: false, escalated: false },
      ],
    };
    const v = preNightHudView(withBacklog, tables, { companyName: "夜鹰代驾", charges: 8, unreadReportsCount: 0 });
    expect(v.caseBacklog).toBe(3);
    const roots = hud();
    const onOpenStaff = vi.fn();
    renderPreNightHud(roots.top, roots.mid, roots.bottom, v, {
      onOpenCompany: vi.fn(), onOpenChapter: vi.fn(), onOpenShop: vi.fn(),
      onOpenReports: vi.fn(), onStartNight: vi.fn(), onBatchNight: vi.fn(),
      onOpenStaff,
    });
    const alert = roots.top.querySelector(".hud-staff-alert") as HTMLButtonElement;
    expect(alert).not.toBeNull();
    expect(roots.top.querySelector(".hud-staff-dot")).not.toBeNull();
    expect(alert.textContent).toContain("3");
    alert.click();
    expect(onOpenStaff).toHaveBeenCalledTimes(1);
  });

  it("没积压时顶栏没有红点", () => {
    const st = JSON.parse(sim.new_state_json()) as State;
    const v = preNightHudView(st, tables, { companyName: "", charges: 8, unreadReportsCount: 0 });
    expect(v.caseBacklog).toBe(0);
    const roots = hud();
    renderPreNightHud(roots.top, roots.mid, roots.bottom, v, {
      onOpenCompany: vi.fn(), onOpenChapter: vi.fn(), onOpenShop: vi.fn(),
      onOpenReports: vi.fn(), onStartNight: vi.fn(), onBatchNight: vi.fn(),
    });
    expect(roots.top.querySelector(".hud-staff-alert")).toBeNull();
  });
});

describe("DS-288 今晚固定开销与结算页", () => {
  it("今晚固定开销算上司管和客服工资；系统服务费按昨晚单量估（约）", () => {
    const st = staffedState();
    const wage = 2 * tables.staff.managerWage + 2 * tables.staff.csWage;
    const opsOnly = nightFixedCost({ drivers: st.drivers, ops: st.ops, staff: { managers: 0, cs: 0 } }, tables);
    expect(nightFixedCost(st, tables)).toBe(opsOnly + wage);

    // 近 30 晚窗口只有 390 单 → 基础档 ¥0.3，按昨晚 140 单估 = ¥42
    expect(systemFeeEstimate({ ...st, orders30: [120, 130, 140] }, tables)).toBe(42);
    // 窗口过 3,000 单 → 跳企业档（单价读配置，别写死），每单再加热区预测的附加费
    const top = tables.system.feeTiers[tables.system.feeTiers.length - 1]![1];
    const big = { ...st, orders30: [1500, 1600], up: { ...st.up, heat: true } };
    expect(systemFeeEstimate(big, tables)).toBe(Math.round(1600 * (top + tables.system.heatPerOrder)));
  });

  it("结算页在「运营固定成本」后面列「人工（司管 + 客服）」「系统服务费」两行", () => {
    const summary = {
      day: 9, done: 120, lost: 2, late: 1, snatched: 0,
      gross: 12000, pay: 8000, company: 3760, ins: 240, opsCost: 400,
      laborCost: 440, systemFee: 432,
      book: {
        done: 120, lost: 2, gross: 12000, commission: 3760, driverNet: 8000,
        subsidy: 0, promoSubsidy: 0, reserve: 240, channel: 0, allyIncome: 0,
      },
      flow: {
        orderCash: 3760, allyIncome: 0, arCollected: 0, opsFixed: -400, labor: -440, systemFee: -432,
        ads: 0, events: -960, retain: 0, warBurn: 0, ebikeComm: 0, accident: 0, lawsuit: 0,
        hireTrain: 0, capex: 0, expansion: 0, turfReward: 0,
      },
      casesNew: 6, casesHandled: 4, casesBacklog: 2, casesAvg7: 5.5,
      users0: 900, usersNew: 8, usersGone: 3, users1: 905, keep: 0.92,
      rating0: 4.5, rating1: 4.55, cash0: 20000, net: 1528,
      quits: [], notes: [], end: "normal", decs: 0, complaints: 1, arAdded: 0, arCollected: 0,
      accidents: 0, accidentHeavy: 0, accidentPaid: 0, accidentList: [], lawsuits: [],
      rivalEvents: [], platformEvents: [], overflowOrders: 0, overflowIncome: 0,
      overflowFailed: 0, overflowComplaints: 0, overflowFull: 0, strandedOff: 0,
      strandedRefuse: 0, drivers: [], recruits: [], starved: 0, surgeQuit: 0, driverAccidentPaid: 0,
    } as unknown as NightSummary;
    const v = settleView(summary, "春 · 晴");
    const labels = v.rows.map((r) => r[0]);
    expect(labels.indexOf("人工（司管 + 客服）")).toBe(labels.indexOf("运营固定成本") + 1);
    expect(labels.indexOf("系统服务费")).toBe(labels.indexOf("人工（司管 + 客服）") + 1);
    expect(v.rows.find((r) => r[0] === "人工（司管 + 客服）")![1]).toBe("-¥440");
    expect(v.rows.find((r) => r[0] === "系统服务费")![1]).toBe("-¥432");
    expect(v.rows.find((r) => r[0] === "夜间拍板与事件")![1]).toBe("-¥960");
    expect(v.rows.find((r) => r[0] === "夜里的决定等")).toBeUndefined();
  });
});

describe("DS-288 看板四个新指标", () => {
  it("规模加管理覆盖率、服务加客服积压、增长与盈利加人工占收入与每单系统费", () => {
    const st = staffedState();
    const withStat: State = {
      ...st,
      drivers: st.drivers.slice(0, 19),
      stat: { ...st.stat, nights: 12, doneTotal: 200, laborSum: 2200, systemSum: 720, companySum: 8000 },
      caseHistory: [4, 5, 6],
      cases: [
        { kind: "complaint", weight: 1, day: 30, driverId: null, claim: 0, sued: false, escalated: false },
      ],
    };
    const v = dashboardView(withStat, tables, reviewOf(withStat));
    const sec = (t: string) => v.sections.find((s) => s.title === t)!;
    const item = (t: string, k: string) => sec(t).items.find((i) => i.key === k);

    const cov = item("规模", "managerCoverage")!;
    expect(cov.name).toBe("管理覆盖率");
    expect(cov.value).toBe(`${Math.round((managerCover(tables, 2) / 19) * 100)}%`);
    expect(cov.tone).toBe("warn"); // 16/19 = 84%，有人没人管但还没到红线

    const backlog = item("服务", "caseBacklog")!;
    expect(backlog.name).toBe("客服积压");
    expect(backlog.value).toBe("1 件");
    expect(backlog.tone).toBe("warn");

    const labor = item("增长与盈利", "laborShare")!;
    expect(labor.name).toBe("人工占收入");
    expect(labor.value).toBe((2200 / 8000 * 100).toFixed(1) + "%");
    expect(labor.tone).toBe("good"); // 2200/8000 = 27.5%，落在 20%–35% 的平衡带里
    const fee = item("增长与盈利", "sysFeePerOrder")!;
    expect(fee.name).toBe("每单系统费");
    expect(fee.value).toBe("¥" + (720 / 200).toFixed(2));
    expect(fee.tone).toBe("warn"); // ¥3.6 是企业档，提醒但不判红

    // 现金能撑几晚必须把司管 + 客服工资和系统服务费计入日消耗，并与看板一致
    const withOrders = { ...withStat, cash: 5000, orders30: [120, 140], stat: { ...withStat.stat, marginSum: 0 } };
    const rwFull = cashRunway(withOrders, tables);
    const rwBare = cashRunway(withOrders, {
      runwayMinBurn: tables.runwayMinBurn,
      runwayHorizonNights: tables.runwayHorizonNights,
      receivableDays: tables.receivableDays,
    });
    expect(rwFull).toBeLessThan(rwBare);
    const dv = dashboardView(withOrders, tables, reviewOf(withOrders));
    const rwItem = dv.sections.find((s) => s.title === "规模")!.items.find((i) => i.key === "cashRunway")!;
    expect(rwItem.value).toBe(`${rwFull.toFixed(1)} 晚`);
  });
});
