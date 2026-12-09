// @vitest-environment jsdom
// 白天界面（DS-42 验收）：流程顺序、卡片视图、经营页、结算卡、存档。

import { describe, expect, it, beforeEach } from "vitest";
import { setDayBundle, clearDayBundle, type DayView, type NextHolidayView } from "../../../games/daijia/web/core/day/dayInfo";
import { setTestDayBundle } from "./helpers-calendar";
import { screenFor } from "../../../games/daijia/web/core/day/flow";
import { morningView } from "../../../games/daijia/web/day/morning";
import { manageView } from "../../../games/daijia/web/day/manage";
import { incomeMult, type Tables } from "../../../games/daijia/web/core/day/tables";
import { settleView } from "../../../games/daijia/web/summary/settle";
import { loadGame, nightSeedOf, saveGame } from "../../../games/daijia/web/core/save";
import type { State } from "../../../games/daijia/web/core/api/gen";
import { GAMEPLAY } from "./gameplay";

beforeEach(() => setTestDayBundle());

const tables: Tables = {
  ...GAMEPLAY,
  owlShare: 0.28,
  prices: [
    { n: "实惠", mult: 0.85, dem: 1.25, d: "需求 +25%" },
    { n: "标准", mult: 1, dem: 1, d: "起步 ¥45" },
    { n: "高端", mult: 1.25, dem: 0.72, d: "需求 -28%" },
  ],
  takes: [
    { v: 0, n: "免佣", d: "开业 6 晚内可选" },
    { v: 0.1, n: "10%", d: "士气 +5/晚" },
    { v: 0.15, n: "15%", d: "士气 +1/晚" },
    { v: 0.2, n: "20%", d: "士气 -4/晚" },
  ],
  ops: [
    { key: "coupon", cat: "拉新", n: "新人首单立减", d: "新客首单减 ¥15。", fixed: null, cost: "约 ¥90/晚", minRate: null },
    { key: "enterprise", cat: "渠道", n: "企业月结", d: "口碑 ★4.6 以上。", fixed: null, cost: null, minRate: 4.6 },
  ],
  ups: [{ key: "manager", n: "司管", cost: 3000, d: "累了自动歇。" }, { key: "heat", n: "热区预测", cost: 2000, d: "地图显示热力。" }],
  cards: [
    { op: "coupon", k: null, minCh: 0 },
    { op: null, k: "media", minCh: 2 },
  ],
  buffs: [
    { k: "brand", n: "金字招牌", d: "车费 +10%" },
    { k: "owl", n: "夜猫子", d: "深夜单 +15%" },
    { k: "word", n: "口口相传", d: "每晚 +30 新用户" },
  ],
  bankruptDays: 3,
  titles: [{ n: "个体户", minDrivers: 0, minShare: 0 }],
  chapters: [
    { n: 1, key: "phone", t: "零容忍令", intro: "……", from: { y: 2, m: 5, d: 2 }, to: { y: 2, m: 7, d: 31 }, fromOrd: 1, toOrd: 91, goals: [{ metric: "lostRate", cmp: "lt", v: 0.25 }], keys: ["lostRate", "pickup"], ops: [], ups: [], suggestAfter: 0 },
    { n: 2, key: "app", t: "灯牌之战", intro: "……", from: { y: 5, m: 4, d: 1 }, to: { y: 5, m: 7, d: 15 }, fromOrd: 1000, toOrd: 1106, goals: [{ metric: "cac", cmp: "lt", v: 60 }], keys: ["cac"], ops: ["coupon"], ups: [], suggestAfter: 5 },
    { n: 3, key: "provider", t: "调度台", intro: "……", from: { y: 6, m: 7, d: 15 }, to: { y: 6, m: 11, d: 15 }, fromOrd: 2000, toOrd: 2124, goals: [], keys: ["pickup"], ops: [], ups: ["manager", "heat"], suggestAfter: 5 },
  ],
  freePlay: { t: "自由经营", intro: "后面的故事正在写。" },
  milestones: [5000, 20000, 50000, 100000],
  hireCost: 600,
  seniorHireCost: 1500,
  adsCost: 500,
  freeDays: 6,
  insurance: { perOrder: 3, monthlyPerHead: 120, maxStrikes: 2, badRatio: 2.0, badMonthsDrop: 3, excluded: ["private_settle"] },
  ebikePrice: 2000,
  ebikeComm: 600,
  maxDrivers: 12,
  weather: {
    sun: { n: "晴", dem: 1, tip: "路况好。", zone: {} },
    cloud: { n: "多云", dem: 1.05, tip: "天阴，影响不大。", zone: {} },
    rain: { n: "雨", dem: 1.3, tip: "下雨。", zone: { snack: 0.6, night: 1.2 } },
  },
  venueNames: [["food", "餐饮火锅"], ["night", "酒吧KTV"], ["snack", "夜宵烧烤"], ["cbd", "商务宴请"], ["hotel", "酒店"]],
  dowMult: [1, 0.95, 1, 1.1, 1.35, 1.4, 0.9],
  infoFee: 5,
  vipStars: 4.7,
  buffMax: 3,
  metrics: {
    lostRate: { n: "丢单率", d: "没等到司机就走了的客人。" },
    cac: { n: "获客成本", d: "拉新花的钱 ÷ 新增的用户。" },
    keep: { n: "老客留存", d: "老客明晚还认你家的比例。" },
    pickup: { n: "平均接驾时间", d: "下单到司机赶到。" },
    idleRide: { n: "空跑占比", d: "骑车赶路占上工时间。" },
  },
};

const st = (over: Partial<State> = {}): State => ({
  day: 2, cash: 3000, earned: 0, rating: 45,
  drivers: [
    { id: 1, name: "老张", skill: 1, morale: 70, stars: 4.7, nights: 1 },
    { id: 2, name: "小李", skill: 1, morale: 70, stars: 4.7, nights: 1 },
  ],
  up: { auto: true, ebike: false, heat: false, station: false, manager: false, center: false },
  buffs: {}, msIdx: 0, buffOffer: null, buffFree: false, ch: 0, bankrupt: false,
  price: 1, take: 2, users: 400, adsLeft: 0, autoOn: true, ops: {}, chDone: false, chSeen: 1, opened: true,
  morningQ: [{ k: "pool", i: 0 }], stat: {
    nights: 1, orders: 20, lost: 3, waitSum: 260, waitN: 17, bikeT: 200, workT: 500,
    acqSpend: 90, newUsers: 33, keepSum: 0.95,
  }, prevM: null,
  ...over,
}) as State;

describe("screenFor 顺序", () => {
  it("倒闭屏最先，然后复盘卡、跳年页、BUFF、章节开场、晨间卡，最后经营页（历史线任务 8；夺冠/收购屏已删）", () => {
    const base = st();
    expect(screenFor({ ...base, bankrupt: true }).k).toBe("bankrupt");
    expect(screenFor({ ...base, chDone: true }).k).toBe("review");
    expect(screenFor({ ...base, jumpReport: { fromCh: 0, years: 3, bankrupt: false, text: "…", lines: [] } }).k).toBe("jump");
    expect(screenFor({ ...base, chDone: true, buffOffer: ["brand", "owl", "word"] }).k).toBe("review");
    expect(screenFor({ ...base, buffOffer: ["brand", "owl", "word"] }).k).toBe("buff");
    expect(screenFor({ ...base, chSeen: 0, ch: 1 }).k).toBe("chapterIntro");
    expect(screenFor(base).k).toBe("card");
    expect(screenFor({ ...base, morningQ: [] }).k).toBe("manage");
  });

  it("大事记页只在第 5 章通关后、跳年页前出现一次（历史线任务 20）", () => {
    const base = st();
    const jump5 = { ...base, ch: 5, jumpReport: { fromCh: 4, years: 2, bankrupt: false, text: "…", lines: [] } };
    expect(screenFor(jump5, false).k).toBe("chronicle");
    expect(screenFor(jump5, true).k).toBe("jump");
    // 不是第 5 章通关（fromCh ≠ 4 或 ch ≠ 5）不插大事记
    expect(screenFor({ ...jump5, ch: 4 }, false).k).toBe("jump");
    expect(screenFor({ ...base, jumpReport: { fromCh: 0, years: 3, bankrupt: false, text: "…", lines: [] } }, false).k).toBe("jump");
  });
});

describe("morningView", () => {
  it("开局卡显示抽成二选一", () => {
    const v = morningView(st({ morningQ: [{ k: "opening" }] }), tables, null, null);
    expect(v.options).toEqual(["开业免佣，先把司机招起来", "正常抽成 15%"]);
    expect(v.sub).toBe("早上 10:00 · 经营决策");
  });

  it("BUFF 三选一显示三张卡和层数", () => {
    const v = morningView(st({ buffOffer: ["brand", "owl", "word"], buffFree: true, buffs: { brand: 2 } }), tables, null, null);
    expect(v.kind).toBe("buff");
    expect(v.buffs!.map((b) => b.k)).toEqual(["brand", "owl", "word"]);
    expect(v.buffs![0].layers).toBe(2);
    expect(v.sub).toBe("阶段晋升奖励");
  });

  it("复盘卡列出 sim 评级的指标、上一章对比，评级不拦路", () => {
    // 历史线任务 8：指标来自 review_json（这里用同结构的假数据），每行带 达成/没达成
    const review = {
      ch: 0, nights: 3,
      goals: [{ metric: "lostRate", value: 0.15, met: true }],
      metrics: { lostRate: 0.15, pickup: 15.3 },
    };
    const v = morningView(st({ chDone: true }), tables, review, { lostRate: 0.1, pickup: 18 });
    expect(v.kind).toBe("review");
    expect(v.metrics!.map((m) => `${m.n} ${m.v}`).join(" ")).toContain("丢单率 15%");
    expect(v.metrics!.map((m) => `${m.n} ${m.v}`).join(" ")).toContain("平均接驾时间 15.3 分钟");
    expect(v.metrics![0].prev).toBe("10%");
    expect(v.metrics![0].met).toBe(true);
    expect(v.options).toEqual(["继续"]);
  });

  it("倒闭收场的复盘卡在副标题标注", () => {
    const v = morningView(st({ chDone: true, bankrupt: true }), tables, null, null);
    expect(v.kind).toBe("review");
    expect(v.sub).toContain("倒闭收场");
  });

  it("章节开场列出本章开放清单，自由经营没有", () => {
    const v = morningView(st({ chSeen: 0, ch: 1 }), tables, null, null);
    expect(v.kind).toBe("chapterIntro");
    expect(v.opBox?.n).toBe("本章开放");
    expect(v.options).toEqual(["开工"]);
    const free = morningView(st({ chSeen: 2, ch: 3, morningQ: [] }), tables, null, null);
    expect(free.title).toBe("自由经营");
    expect(free.opBox).toBeNull();
    expect(free.options).toEqual(["知道了"]);
  });
});

describe("manageView", () => {
  it("运营手段与装备按阶段解锁，未到阶段显示晋升提示", () => {
    const v1 = manageView(st(), tables, false);
    const coupon = v1.ops.find((o) => o.key === "coupon")!;
    expect(coupon.shut).toBe(true); // tables 里 coupon 在阶段 2
    expect(coupon.em).toContain("小车队");
    const v2 = manageView(st({ ch: 1 }), tables, false);
    expect(v2.ops.find((o) => o.key === "coupon")!.shut).toBe(false);
  });

  it("口碑不够的企业月结是关着的", () => {
    const t2 = { ...tables, chapters: tables.chapters.map((c, i) => (i === 1 ? { ...c, ops: [...c.ops, "enterprise"] } : c)) };
    const v = manageView(st({ day: 3, ch: 1 }), t2, false);
    const ent = v.ops.find((o) => o.key === "enterprise")!;
    expect(ent.shut).toBe(false);
    expect(ent.lock).toBe(true); // ★4.5 < 4.6
    expect(ent.em).toBe("要口碑 ★4.6");
  });

  it("收益倍率吃 BUFF / 广告；装备按阶段和钱算能不能买", () => {
    expect(incomeMult({ buffs: {}, ops: {}, adsLeft: 0 }, 0.28)).toBeCloseTo(1);
    expect(incomeMult({ buffs: { brand: 2, owl: 1 }, ops: { member: true }, adsLeft: 2 }, 0.28))
      .toBeCloseTo(1.2 * (1 + 0.15 * 0.28) * 1.08 * 1.22);
    const v = manageView(st({ cash: 400, ch: 2 }), tables, false);
    const heat = v.ups.find((u) => u.key === "heat")!;
    expect(heat.shut).toBe(false); // tables 里 heat 在阶段 3，ch=2 已解锁
    expect(heat.can).toBe(false); // ¥400 买不起
    expect(heat.em).toMatch(/^¥/);
  });

  it("抽成超过免佣期后免佣档不可选；预报和商圈预测读真实日历", () => {
    const v = manageView(st({ day: 7 }), tables, false);
    expect(v.takes[0].dis).toBe(true);
    expect(manageView(st({ day: 6 }), tables, false).takes[0].dis).toBe(false);
    // 江城二年开局第 1 晚是劳动节假期最后一天（2011-05-02，周一）
    const laodong: DayView = {
      info: {
        n: 486, yearNo: 2, month: 5, day: 2, weekday: 0,
        lunar: { month: 3, day: 30, leap: false },
        isWorkday: false, season: "spring",
        holiday: { key: "laodong", off: true, index: 3, len: 3 },
        festivals: [], temp: [19, 27], weather: "cloud", events: [],
      },
      date: "江城二年 五月二日（三月三十）周一",
      name: "劳动节", tip: "小长假，全城出门吃喝。", dem: 1.365, holDem: 1.35,
      zone: { hotel: 1.3, snack: 1.2 }, isHol: true, demandDow: 6,
    };
    setDayBundle({ view: laodong, nextHol: null, tomorrowWx: "cloud" });
    const v1 = manageView(st({ day: 1 }), tables, false);
    expect(v1.forecast.seasonN).toBe("春");
    expect(v1.holiday!.n).toBe("劳动节");
    expect(v1.holiday!.dem).toBeCloseTo(1.35);
    expect(v1.biz.map((b) => b.name)).toEqual(["餐饮火锅", "酒吧KTV", "夜宵烧烤", "商务宴请", "酒店"]);
    // 商圈倍率来自 wasm 合并好的 zone：酒店 = 春 1.0 × 劳动节 1.3（天气无酒店加成）
    expect(v1.biz.find((b) => b.name === "酒店")!.k).toBeCloseTo(1.3);
    // 平常日子没有节日卡
    const plain: DayView = { ...laodong, name: null, tip: null, isHol: false, holDem: 1, zone: {}, info: { ...laodong.info, holiday: null } };
    setDayBundle({ view: plain, nextHol: { day: 40, date: "江城三年 正月初一", name: "春节", tip: null }, tomorrowWx: "sun" });
    const v7 = manageView(st({ day: 7 }), tables, false);
    expect(v7.holiday).toBeNull();
    expect(v7.forecast.nextHol).toBe("第 40 晚 春节");
    clearDayBundle();
  });
});

describe("settleView", () => {
  const sum = (over: Record<string, unknown> = {}) => ({
    day: 3, done: 12, lost: 5, late: 1, snatched: 0,
    gross: 900, pay: 700, company: 180, ins: 40, opsCost: 90,
    users0: 500, usersNew: 30, usersGone: 15, users1: 515, keep: 0.97,
    rating0: 4.5, rating1: 4.55, cash0: 3000, net: 70,
    quits: ["老张"], notes: [], end: "normal",
    drivers: [
      { name: "老张", trips: 5, earn: 320, tired: false },
      { name: "小李", trips: 7, earn: 380, tired: true },
    ],
    ...over,
  });

  it("账本行列出钱、口碑、用户和留存，司机只报人数和人均，不列名单", () => {
    const v = settleView(sum() as never, "周二 · 春 · 多云 13°");
    expect(v.head).toBe("第 3 晚 收工");
    expect(v.sub).toBe("周二 · 春 · 多云 13° · 早上 6:00");
    const flat = v.rows.map((r) => r.join(" ")).join("\n");
    expect(flat).toContain("车费流水 ¥900");
    expect(flat).toContain("客人走了 / 迟到 5 / 1");
    // 像素数字字体画不出 ★，星号放在左列标签里；用户和新增/流失分两行，免得数值折行
    expect(flat).toContain("口碑 ★ 4.50 → 4.55");
    expect(flat).toContain("用户 500 → 515");
    expect(flat).toContain("新增 / 流失 +30 / -15");
    expect(v.rows.every(([, value]) => !value.includes("★"))).toBe(true);
    expect(flat).toContain("老客留存 97.0%/晚");
    expect(v.tot).toBe("¥70");
    expect(v.drivers.count).toBe(2);
    expect(v.drivers.tiredCount).toBeGreaterThanOrEqual(1);
    expect(JSON.stringify(v)).not.toContain("小李"); // 不列司机名单
    expect(v.notes.join()).toContain("1 名司机");
    expect(v.notes.join()).toContain("5 个客人没等到司机");
    expect(v.button).toBe("去安排明天");
  });

  it("现金流按 s.flow 精确分项展示，不出现「夜里的决定等」残差项", () => {
    const v = settleView(
      sum({
        net: 20,
        book: {
          done: 12,
          lost: 5,
          gross: 900,
          commission: 160,
          driverNet: 700,
          subsidy: 0,
          promoSubsidy: 0,
          reserve: 40,
          channel: 0,
          allyIncome: 0,
        },
        flow: {
          orderCash: 160,
          allyIncome: 0,
          arCollected: 0,
          opsFixed: -90,
          labor: 0,
          systemFee: 0,
          ads: 0,
          events: -50,
          retain: 0,
          warBurn: 0,
          ebikeComm: 0,
          accident: 0,
          lawsuit: 0,
          hireTrain: 0,
          capex: 0,
          expansion: 0,
          turfReward: 0,
        },
      }) as never,
      "",
    );
    expect(v.rows.find((r) => r[0] === "夜里的决定等")).toBeUndefined();
    expect(v.rows.find((r) => r[0] === "运营固定成本")![1]).toBe("-¥90");
    expect(v.rows.find((r) => r[0] === "夜间拍板与事件")![1]).toBe("-¥50");
  });

  it("破产夜换标题和按钮（救济已删，历史线 D5）", () => {
    const b = settleView(sum({ end: "bankrupt" }) as never, "");
    expect(b.head).toBe("公司破产了");
    expect(b.button).toBe("重开一家");
  });

  it("没有说明时补一句今晚很顺", () => {
    const v = settleView(sum({ lost: 2, late: 0, quits: [] }) as never, "");
    expect(v.notes).toEqual(["今晚很顺。"]);
  });
});

describe("存档", () => {
  it("存了能读回来，坏档当没有", () => {
    localStorage.clear();
    expect(loadGame()).toBeNull();
    saveGame({ state: st(), saveSeed: 42 });
    const g = loadGame()!;
    expect(g.state.day).toBe(2);
    expect(g.saveSeed).toBe(42);
    localStorage.setItem("daijia-client-save-v1", "{oops");
    expect(loadGame()).toBeNull();
  });

  it("夜晚种子由存档种子和天数派生", () => {
    expect(nightSeedOf(42, 1)).not.toBe(nightSeedOf(42, 2));
    expect(nightSeedOf(42, 1)).toBe(nightSeedOf(42, 1));
  });
});
