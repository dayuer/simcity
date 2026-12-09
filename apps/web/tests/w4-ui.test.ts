// @vitest-environment jsdom
// W4/DS-218：事故与官司界面（对话框、地图标记、夜里横幅、结算与江城晚报）。
import { describe, expect, it, vi } from "vitest";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import type { Lawsuit, LawsuitRecord, NightSummary, Snapshot, State } from "../../../games/daijia/web/core/api/gen";
import type { CityData } from "../../../platform/web/src/city/city";
import { buildLawsuitDialogItems, lawyerFee, pendingLawsuitLines, settleAmount } from "../../../games/daijia/web/core/day/lawsuit";
import { MapMarkersLayer } from "../../../games/daijia/web/hud";
import { NightHudController } from "../../../games/daijia/web/hud/nightHud";
import { renderDispatcherDialog, DialogQueue } from "../../../games/daijia/web/hud/dialogQueue";
import { SettleDom, settleView } from "../../../games/daijia/web/summary/settle";
import type { Tables } from "../../../games/daijia/web/core/day/tables";

const tables = JSON.parse(sim.tables_json()) as Tables;
const city = JSON.parse(sim.city_json()) as CityData;

function makeState(over: Partial<State> = {}): State {
  const base = JSON.parse(sim.new_state_json()) as State;
  return { ...base, day: 18, cash: 60_000, ...over };
}

function suit(over: Partial<Lawsuit> = {}): Lawsuit {
  return {
    filedDay: 18,
    verdictDay: 32,
    claim: 200_000,
    driver: "老张",
    layers: 1,
    strategy: null,
    paid: 0,
    ...over,
  };
}

describe("官司进行中的提示与三选一（DS-217/218）", () => {
  it("还没选策略的官司进调度员对话框：三个选项、文案带索赔与开庭天数", () => {
    const st = makeState({ lawsuits: [suit()] });
    const onChoose = vi.fn();
    const items = buildLawsuitDialogItems(st, onChoose, tables);
    expect(items).toHaveLength(1);
    const it1 = items[0]!;
    expect(it1.text).toContain("老张");
    expect(it1.text).toContain("¥200,000");
    expect(it1.text).toContain("14 天后开庭");
    expect(it1.text).toContain("雇佣关系");
    expect(it1.primaryLabel).toContain(`¥${lawyerFee(tables).toLocaleString("en-US")}`);
    expect(it1.secondaryLabel).toBe(`和解 ¥${settleAmount(200_000, tables).toLocaleString("en-US")}`);
    expect(it1.tertiaryLabel).toContain("硬扛");
    it1.onPrimary();
    expect(onChoose).toHaveBeenLastCalledWith(0);
    it1.onSecondary?.();
    expect(onChoose).toHaveBeenLastCalledWith(1);
    it1.onTertiary?.();
    expect(onChoose).toHaveBeenLastCalledWith(2);
  });

  it("多层转单会写明「说不清」；已选策略的官司只做提示、不再占对话框", () => {
    const st = makeState({ lawsuits: [suit({ layers: 2 })] });
    expect(buildLawsuitDialogItems(st, vi.fn(), tables)[0]!.text).toContain("多层转来");
    const picked = makeState({ lawsuits: [suit({ strategy: "lawyer", paid: lawyerFee(tables) })] });
    expect(buildLawsuitDialogItems(picked, vi.fn(), tables)).toHaveLength(0);
    expect(pendingLawsuitLines(picked)[0]).toContain("请了律师");
  });

  it("对话框把三个按钮都画出来", () => {
    const st = makeState({ lawsuits: [suit()] });
    const queue = new DialogQueue();
    queue.sync(buildLawsuitDialogItems(st, vi.fn(), tables));
    const root = document.createElement("div");
    renderDispatcherDialog(root, queue, () => {});
    const labels = Array.from(root.querySelectorAll("button")).map((b) => b.textContent ?? "");
    expect(labels.some((t) => t.includes("请律师"))).toBe(true);
    expect(labels.some((t) => t.includes("和解"))).toBe(true);
    expect(labels.some((t) => t.includes("硬扛"))).toBe(true);
  });
});

describe("夜里的事故（DS-216/218）", () => {
  function baseSnap(over: Partial<Snapshot> = {}): Snapshot {
    return {
      ch: 0, chName: "电话代驾", windowEnd: 91, windowProgress: 0.1, title: "个体户",
      t: 1500,
      tick: 1680,
      dueEnd: false,
      ended: false,
      cash: 3800,
      rating: 4.5,
      done: 6,
      lost: 0,
      weather: "小雪",
      season: "winter",
      wx: "snow", date: "江城二年 五月十六日（四月十四）周一",
      dark: 1,
      car: 1,
      temp: [-2, 4] as [number, number],
      holiday: null,
      orders: [],
      drivers: [],
      dec: null,
      closed: [], congestion: [],
      closeUntil: 0,
      boostUntil: null,
      compete: 0,
      accidents: [],
      surge: [],
      ...over,
    };
  }

  it("事故在地图上插红「!」，伤人的写「伤人」", () => {
    const root = document.createElement("div");
    const tile = city.lots[city.lots.length - 1]!.ent;
    new MapMarkersLayer().render(
      root,
      {
        city,
        unlocked: false,
        districtData: null,
        myPlayerId: null,
        stolenReports: [],
        hasIncident: false,
        accidents: [
          { tile, heavy: false, claim: 6_000 },
          { tile: tile + 1, heavy: true, claim: 300_000 },
        ],
        onSelectTurf: () => {},
        onSelectIncident: () => {},
      },
      0,
      0,
      1,
    );
    const marks = root.querySelectorAll(".marker-accident");
    expect(marks).toHaveLength(2);
    expect(root.textContent).toContain("伤人");
    expect(root.textContent).toContain("事故");
  });

  it("新事故飘一条横幅，写清轻重和定损", () => {
    const now = vi.spyOn(performance, "now");
    now.mockReturnValue(1000);
    const roots = { top: document.createElement("div"), mid: document.createElement("div"), dialog: document.createElement("div"), bottom: document.createElement("div") };
    const hud = new NightHudController();
    const cb = { onSetSpeed: vi.fn(), onFocusWaiting: vi.fn(), onSkipToEnd: vi.fn(), onDecide: vi.fn() };
    hud.render(roots, baseSnap(), 18, tables, 3500, 1, cb);
    const withAcc = baseSnap({
      t: 1504,
      accidents: [{ t: 1503, driver: 1, heavy: true, claim: 320_000, tile: 100, company: 0 }],
    });
    hud.render(roots, withAcc, 18, tables, 3500, 1, cb);
    const banner = roots.mid.querySelector(".night-banner");
    expect(banner).not.toBeNull();
    expect(banner!.textContent).toContain("伤人事故");
    expect(banner!.textContent).toContain("¥320,000");
    now.mockRestore();
  });
});

describe("收工结算与江城晚报（DS-218）", () => {
  function summary(over: Partial<NightSummary> = {}): NightSummary {
    return {
      day: 18, done: 10, lost: 1, late: 0, snatched: 0,
      gross: 1000, pay: 700, company: 300, ins: 20, opsCost: 0,
      laborCost: 0, systemFee: 0, casesNew: 0, casesHandled: 0, casesBacklog: 0, casesAvg7: 0,
      users0: 400, usersNew: 5, usersGone: 2, users1: 403, keep: 0.9,
      rating0: 4.5, rating1: 4.6, cash0: 3000, net: 280,
      quits: [], notes: [], end: "normal", decs: 0, complaints: 0, arAdded: 0, arCollected: 0,
      accidents: 0, accidentHeavy: 0, accidentPaid: 0, accidentList: [], lawsuits: [], rivalEvents: [], platformEvents: [], overflowOrders: 0, overflowIncome: 0, overflowFailed: 0, overflowComplaints: 0, overflowFull: 0, strandedOff: 0, strandedRefuse: 0, drivers: [], recruits: [],
      starved: 0, surgeQuit: 0,
      book: {
        done: 10, lost: 1, gross: 1000, commission: 320, driverNet: 700,
        subsidy: 0, promoSubsidy: 0, reserve: 20, channel: 0, allyIncome: 0,
      },
      flow: {
        orderCash: 280, allyIncome: 0, arCollected: 0, opsFixed: 0, labor: 0, systemFee: 0,
        ads: 0, events: 0, retain: 0, warBurn: 0, ebikeComm: 0, accident: 0, lawsuit: 0,
        hireTrain: 0, capex: 0, expansion: 0, turfReward: 0,
        contractFee: 0, platformPayout: 0, contractPenalty: 0, insPremium: 0, subsidyTopUp: 0, rent: 0,
      },
      driverAccidentPaid: 0,
      ...over,
    };
  }

  const rec: LawsuitRecord = {
    filedDay: 4, verdictDay: 18, claim: 200_000, driver: "老张", layers: 2,
    strategy: "lawyer", won: false, cost: 208_000, payout: 200_000,
  };

  it("账本里单列事故自掏和官司当晚判赔", () => {
    const v = settleView(
      summary({
        accidents: 1,
        accidentHeavy: 1,
        accidentPaid: 220_000,
        flow: {
          orderCash: 280, allyIncome: 0, arCollected: 0, opsFixed: 0, labor: 0, systemFee: 0,
          ads: 0, events: 0, retain: 0, warBurn: 0, ebikeComm: 0, accident: -220_000, lawsuit: -200_000,
          hireTrain: 0, capex: 0, expansion: 0, turfReward: 0,
        contractFee: 0, platformPayout: 0, contractPenalty: 0, insPremium: 0, subsidyTopUp: 0, rent: 0,
        },
        accidentList: [{
          driver: "老张", heavy: true, claim: 1_000_000, jqx: 180_000, biz: 100_000,
          chauffeur: 500_000, ownerBiz: true, company: 220_000, driverPaid: 0,
        }],
        lawsuits: [rec],
      } as never),
      "冬 · 雪",
    );
    expect(v.rows.some(([k, val]) => k === "事故自掏" && val === "-¥220,000")).toBe(true);
    expect(v.rows.some(([k, val]) => k === "官司当晚判赔" && val === "-¥200,000")).toBe(true);
    expect(v.paper.some((p) => p.includes("伤人事故") && p.includes("代驾责任险"))).toBe(true);
  });

  it("返程难的司机写进结算说明", () => {
    const v = settleView(summary({ strandedOff: 1, strandedRefuse: 2 }), "冬 · 雪");
    const n = v.notes.find((x) => x.startsWith("返程难"));
    expect(n).toContain("3 名司机");
    expect(n).toContain("1 人干脆收工");
    expect(n).toContain("2 人折腾半天");
    expect(settleView(summary({}), "春 · 晴").notes.some((x) => x.startsWith("返程难"))).toBe(false);
  });

  it("结算页画出「江城晚报」，官司写清怎么应对、结果和花费", () => {
    const v = settleView(summary({ lawsuits: [rec] }), "冬 · 雪");
    expect(v.paper[0]).toContain("江城晚报".length > 0 ? "老张" : "");
    expect(v.paper[0]).toContain("请了律师");
    expect(v.paper[0]).toContain("判赔 ¥200,000");
    expect(v.paper[0]).toContain("平台多层转单");
    const root = document.createElement("div");
    new SettleDom(() => {}).render(root, v);
    const paper = root.querySelector(".paper");
    expect(paper).not.toBeNull();
    expect(paper!.querySelector(".paper-name")!.textContent).toBe("江城晚报");
    expect(paper!.textContent).toContain("合计支出 ¥208,000");
  });

  it("没事故没官司的平常夜晚不登报", () => {
    const v = settleView(summary(), "冬 · 雪");
    const root = document.createElement("div");
    new SettleDom(() => {}).render(root, v);
    expect(v.paper).toHaveLength(0);
    expect(root.querySelector(".paper")).toBeNull();
  });
});
