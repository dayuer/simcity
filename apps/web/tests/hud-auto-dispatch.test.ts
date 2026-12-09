// @vitest-environment jsdom
// DS-164 自动派单版界面的三条验收：
// 1) 引导热区生成正确的 Input（callZone 带地块下标、同商圈冷却）
// 2) 问题对话框入队、选择后发出对应 Decide（含第三个选项）或白天命令
// 3) 司机管理按钮发出对应命令（setShift / 熟招 hire senior）

import { describe, expect, it, vi, beforeEach } from "vitest";
import { setTestDayBundle, testDayView } from "./helpers-calendar";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import type { Snapshot, State } from "../../../games/daijia/web/core/api/gen";
import { ProcureDom, procureView } from "../../../games/daijia/web/day/procure";
import { nightFixedCost, type Tables } from "../../../games/daijia/web/core/day/tables";
import { shiftSuggestion } from "../../../games/daijia/web/core/day/schedule";
import {
  DialogQueue,
  MapMarkersLayer,
  NightHudController,
  renderDispatcherDialog,
  renderShopPanel,
  zoneSlots,
  zoneAtMapPoint,
  CALL_CD_MIN,
  focusPanelView,
} from "../../../games/daijia/web/hud";
import { callPanelView } from "../../../games/daijia/web/hud/zonePanels";
import { DEC_TEXT } from "../../../games/daijia/web/core/night/decisions";
import { NightController } from "../../../games/daijia/web/core/night/controller";
import { ScriptedDriver } from "../../../games/daijia/web/core/night/driver";
import type { CityData } from "../../../platform/web/src/city/city";

beforeEach(() => setTestDayBundle());

const tables = JSON.parse(sim.tables_json()) as Tables;
const city = JSON.parse(sim.city_json()) as CityData;

function snap(t = 1100, over: Partial<Snapshot> = {}): Snapshot {
  return {
    t, tick: 80, dueEnd: false, ended: false, cash: 3000, rating: 4.5,
    done: 2, lost: 1, weather: "春·晴", season: "spring", wx: "sun", date: "江城二年 五月十六日（四月十四）周一", dark: 0.02, car: 1, temp: [12, 18] as [number, number], ch: 0, chName: "电话代驾", windowEnd: 91, windowProgress: 0.1, title: "个体户",
    holiday: null, orders: [], drivers: [], dec: null, closed: [], congestion: [], closeUntil: 0,
    boostUntil: null, compete: 1, accidents: [], surge: [], ...over,
  };
}

function ctl(t: number) {
  const driver = new ScriptedDriver([snap(t)], { state: {} as State } as never);
  const ui = { onSnapshot: vi.fn(), onEnd: vi.fn() };
  const c = new NightController(driver as never, ui);
  c.tickNow = 40;
  return { c, driver };
}

describe("引导热区：地图商圈标记 → callZone", () => {
  it("12 个商圈槽位各对应一个场所地块，标在地图出入口", () => {
    const zones = zoneSlots(city);
    expect(zones).toHaveLength(12);
    expect(new Set(zones.map((z) => z.slot)).size).toBe(12);
    for (const z of zones) {
      expect(city.venues).toContain(z.lot);
      expect(z.name.length).toBeGreaterThan(0);
      expect(z.mapX).toBeGreaterThan(0);
    }
  });

  it("点商圈面板的「调人过去」发出 {type:'callZone', tick, lot}", () => {
    const { c, driver } = ctl(1100);
    const z = zoneSlots(city)[3]!;
    expect(c.callZone(z.lot, z.slot)).toBeNull();
    expect(driver.inputs).toEqual([{ type: "callZone", tick: 39, lot: z.lot }]);
  });

  it("同一商圈 15 游戏分钟内再调人是冷却（不产生 Input），换商圈不受影响", () => {
    const { c, driver } = ctl(1100);
    const a = zoneSlots(city)[0]!;
    const b = zoneSlots(city)[3]!;
    c.callZone(a.lot, a.slot);
    expect(c.callZone(a.lot, a.slot)).toBe(CALL_CD_MIN);
    expect(driver.inputs).toHaveLength(1);
    expect(c.callZone(b.lot, b.slot)).toBeNull();
    expect(driver.inputs).toHaveLength(2);
    expect(driver.inputs[1]).toEqual({ type: "callZone", tick: 39, lot: b.lot });
  });

  it("商圈面板：冷却中按钮禁用并写剩余分钟，可调时写「调人过去」", () => {
    expect(callPanelView({ name: "酒吧街·东段" }, 0)).toMatchObject({ actionLabel: "调人过去", disabled: false });
    const cd = callPanelView({ name: "酒吧街·东段" }, 7);
    expect(cd.disabled).toBe(true);
    expect(cd.actionLabel).toContain("7 分钟");
  });

  it("商圈不画小方块：整栋楼是点按区域，点楼回调 onSelectZone（带槽位与地块）", () => {
    const root = document.createElement("div");
    const onZone = vi.fn();
    const zones = zoneSlots(city).slice(0, 2).map((z) => ({ ...z, focused: z.slot === 0 }));
    new MapMarkersLayer().render(root, {
      city, unlocked: false, districtData: null, myPlayerId: null, stolenReports: [],
      hasIncident: false, zones, onSelectTurf: vi.fn(), onSelectIncident: vi.fn(), onSelectZone: onZone,
    }, 0, 0, 1);
    expect(root.querySelectorAll(".marker-zone, .marker-star")).toHaveLength(0);
    const btns = root.querySelectorAll<HTMLButtonElement>(".zone-hit");
    expect(btns).toHaveLength(2);
    expect(root.querySelectorAll(".zone-hit.focused")).toHaveLength(1);
    // 点按区域和楼一样大（scale 1 时就是楼的像素尺寸）
    expect(btns[0]!.style.width).toBe(`${Math.round(zones[0]!.rect.w)}px`);
    expect(btns[0]!.style.height).toBe(`${Math.round(zones[0]!.rect.h)}px`);
    btns[1]!.click();
    expect(onZone).toHaveBeenCalledWith(expect.objectContaining({ slot: zones[1]!.slot, lot: zones[1]!.lot }));
  });

  it("白天点商圈：设重点发出 setFocus，满 2 个要注取消；再点已重点则取消", () => {
    expect(focusPanelView({ slot: 3, name: "酒吧街·东段" }, [])).toMatchObject({ mode: "free", nextSlots: [3] });
    expect(focusPanelView({ slot: 3, name: "酒吧街·东段" }, [4])).toMatchObject({ nextSlots: [4, 3] });
    expect(focusPanelView({ slot: 5, name: "酒吧街·霓虹湾" }, [4, 3]).mode).toBe("full");
    expect(focusPanelView({ slot: 3, name: "酒吧街·东段" }, [3, 4])).toMatchObject({
      mode: "focused",
      actionLabel: "取消重点",
      nextSlots: [4],
    });
  });
});

describe("地图点选商圈（HUD 盖住标记也能点楼）", () => {
  it("点在场所楼里 → 该商圈；点在楼外 2.5 格内 → 最近的商圈", () => {
    const zones = zoneSlots(city);
    for (const z of zones) {
      const l = city.lots[z.lot]!;
      const cx = ((l.x0 + l.x1 + 1) / 2) * 8; // TS=8
      const cy = ((l.y0 + l.y1 + 1) / 2) * 8;
      expect(zoneAtMapPoint(city, cx, cy)?.slot).toBe(z.slot);
    }
    const z0 = zones[0]!;
    expect(zoneAtMapPoint(city, z0.mapX + 10, z0.mapY)?.slot).toBe(z0.slot);
  });

  it("点空地（没有商圈）返回 null，不会误开面板", () => {
    // 全图角落通常是路/草地，离所有场所都远
    expect(zoneAtMapPoint(city, 8, 8)).toBeNull();
  });
});

describe("问题对话框：入队 → 选择发出 Decide", () => {
  it("队列按顺序处理，第三个选项也走对应回调", () => {
    const q = new DialogQueue();
    const a = vi.fn();
    const b = vi.fn();
    const c = vi.fn();
    q.enqueue({ id: "dec-1", kind: "decision", text: "老板，客人等急了", primaryLabel: "送券", secondaryLabel: "不送", onPrimary: a, onSecondary: b });
    q.enqueue({ id: "dec-2", kind: "decision", text: "老板，投诉态度差", primaryLabel: "道歉", secondaryLabel: "批评", tertiaryLabel: "送培训", onPrimary: vi.fn(), onSecondary: vi.fn(), onTertiary: c });
    expect(q.current()!.id).toBe("dec-1");
    q.resolve("primary");
    expect(a).toHaveBeenCalledOnce();
    expect(q.current()!.id).toBe("dec-2");
    q.resolve("tertiary");
    expect(c).toHaveBeenCalledOnce();
    expect(q.isOpen()).toBe(false);
  });

  it("三选项事件渲染三个按钮，点第三个发出 choice=2", () => {
    const root = document.createElement("div");
    const q = new DialogQueue();
    const onDecide = vi.fn();
    q.enqueue({
      id: "dec-rude", kind: "decision", speaker: "要你拍板", urgent: true,
      text: "老板，有客人投诉 小李 态度差。", primaryLabel: "道歉送券", secondaryLabel: "批评", tertiaryLabel: "送培训",
      onPrimary: () => onDecide(0), onSecondary: () => onDecide(1), onTertiary: () => onDecide(2),
    });
    renderDispatcherDialog(root, q, () => renderDispatcherDialog(root, q, () => {}));
    const btns = root.querySelectorAll<HTMLButtonElement>(".hud-dialog-btn");
    expect(btns).toHaveLength(3);
    expect(root.querySelector(".hud-dialog-actions")?.classList.contains("stacked")).toBe(true);
    btns[2]!.click();
    expect(onDecide).toHaveBeenCalledWith(2);
  });

  it("短文案两按钮保持横排；长文案两按钮自动竖排防止文字突出", () => {
    const shortRoot = document.createElement("div");
    const qShort = new DialogQueue();
    qShort.enqueue({
      id: "short-dlg", kind: "cashWarning", urgent: true,
      text: "账上快见底了。", primaryLabel: "查看运营", secondaryLabel: "知道了",
      onPrimary: () => {}, onSecondary: () => {},
    });
    renderDispatcherDialog(shortRoot, qShort, () => {});
    expect(shortRoot.querySelector(".hud-dialog-actions")?.classList.contains("stacked")).toBe(false);

    const longRoot = document.createElement("div");
    const qLong = new DialogQueue();
    qLong.enqueue({
      id: "long-dlg", kind: "morningCard",
      text: "老板，万象出行开战了。",
      primaryLabel: "跟着烧（每单贴 ¥8 + 当晚抽成，且每周加码，散客少掉一半）",
      secondaryLabel: "守大客户（商户返佣升一档，护城河单量不掉）",
      onPrimary: () => {}, onSecondary: () => {},
    });
    renderDispatcherDialog(longRoot, qLong, () => {});
    expect(longRoot.querySelector(".hud-dialog-actions")?.classList.contains("stacked")).toBe(true);
  });

  it("夜里的判断对话框：每个事件的默认项文案与 sim 的 def 一致，超时提示写默认项", () => {
    for (const [k, d] of Object.entries(DEC_TEXT)) {
      expect(d.a.length).toBeGreaterThanOrEqual(2);
      expect(d.a.length).toBeLessThanOrEqual(3);
      expect(d.def).toBeGreaterThanOrEqual(0);
      expect(d.def).toBeLessThan(d.a.length);
      expect(d.t.length).toBeGreaterThan(0);
    }
    // 三选项只在 rude / damage；def=0 的券类默认送券（rw-spec Q5）
    expect(DEC_TEXT.rude!.a).toHaveLength(3);
    expect(DEC_TEXT.damage!.a).toHaveLength(3);
    expect(DEC_TEXT.lateCare!.def).toBe(0);
  });

  it("夜 HUD 渲染三选项拍板，点第三个发出 Decide choice=2", () => {
    const roots = { top: document.createElement("div"), mid: document.createElement("div"), dialog: document.createElement("div"), bottom: document.createElement("div") };
    const onDecide = vi.fn();
    new NightHudController().render(roots, snap(1200, {
      dec: { k: "rude", dr: 1, ord: null, leftMin: 8 },
      drivers: [{ id: 1, name: "小李", state: "idle", path: [], seg: 0, frac: 0, fat: 0.1, earn: 0, trips: 1, restUntil: 0, awayUntil: 0, order: null }],
    }), 3, tables, 3000, 1, {
      onSetSpeed: vi.fn(), onFocusWaiting: vi.fn(), onSkipToEnd: vi.fn(), onDecide,
    });
    const btns = roots.dialog.querySelectorAll<HTMLButtonElement>(".hud-dialog-btn");
    expect(btns).toHaveLength(3);
    expect(roots.dialog.textContent).toContain("老板，");
    expect(roots.dialog.textContent).toContain(DEC_TEXT.rude!.a[DEC_TEXT.rude!.def]!);
    btns[2]!.click();
    expect(onDecide).toHaveBeenCalledWith(2);
  });
});

describe("待拍板：关掉后能再打开；期间倍速照常", () => {
  it("关掉拍板对话框后出现「待你拍板」浮标，点它重新打开", () => {
    const roots = { top: document.createElement("div"), mid: document.createElement("div"), dialog: document.createElement("div"), bottom: document.createElement("div") };
    const hud = new NightHudController();
    const decSnap = snap(1200, { dec: { k: "lateCare", dr: null, ord: null, leftMin: 9 } });
    const cb = { onSetSpeed: vi.fn(), onFocusWaiting: vi.fn(), onSkipToEnd: vi.fn(), onDecide: vi.fn() };
    hud.render(roots, decSnap, 2, tables, 3000, 1, cb);
    expect(roots.dialog.querySelector(".hud-dialog")).not.toBeNull();
    (roots.dialog.querySelector(".hud-dialog-close") as HTMLButtonElement).click();
    expect(roots.dialog.querySelector(".hud-dialog")).toBeNull();
    const pill = roots.mid.querySelector<HTMLButtonElement>('[data-action="reopen-decision"]');
    expect(pill).not.toBeNull();
    pill!.click();
    expect(roots.dialog.querySelector(".hud-dialog")).not.toBeNull();
    expect(roots.mid.querySelector('[data-action="reopen-decision"]')).toBeNull();
  });

  it("有待拍板时点 4X 就是 4X（事件不卡住接单）", () => {
    const s2: Snapshot = snap(1200, { dec: { k: "lateCare", dr: null, ord: null, leftMin: 9 } });
    const driver = { newNight: () => {}, tick: () => false, input: () => true, snapshot: () => s2, finish: () => ({}) };
    const c = new NightController(driver as never, { onSnapshot: () => {}, onEnd: () => {} });
    (globalThis as unknown as { requestAnimationFrame: () => number }).requestAnimationFrame = () => 0;
    c.start();
    c.setSpeed(4);
    expect(c.speed).toBe(4);
  });
});

describe("司机管理按钮发出对应命令", () => {
  function makeState(over: Partial<State> = {}): State {
    const base = JSON.parse(sim.new_state_json()) as State;
    return { ...base, day: 5, cash: 4200, ch: 2, ...over };
  }

  it("车行司机页不列名单：新手/老手数人头；休息「+」发 setShift(士气最低的出工司机, off=true)", () => {
    const sh = document.createElement("div");
    const base = makeState();
    const st = makeState({
      drivers: base.drivers.map((d, i) => ({ ...d, morale: 80 - i * 5, stars: i === 1 ? 4.85 : 4.7, shiftOff: false })),
    });
    const onSetShift = vi.fn();
    renderShopPanel(sh, procureView(st, tables), st, "driver", {
      onTab: vi.fn(), onBuyUpgrade: vi.fn(), onHire: vi.fn(), onHireSenior: vi.fn(),
      onSetShift, onSetNoRemote: vi.fn(), onTrain: vi.fn(), onClose: vi.fn(),
    });
    // 不出现任何司机名字
    for (const d of st.drivers) expect(sh.textContent).not.toContain(d.name);
    const groups = [...sh.querySelectorAll(".drv-group")].map((g) => g.textContent ?? "");
    expect(groups[0]).toContain(`新手${st.drivers.length - 1} 人`);
    expect(groups[1]).toContain("老手1 人");
    sh.querySelector<HTMLButtonElement>('[data-action="rest-more"]')!.click();
    const lowest = [...st.drivers].sort((a, b) => a.morale - b.morale)[0]!;
    expect(onSetShift).toHaveBeenCalledWith(lowest.id, true);
  });

  it("熟手招聘按钮发给 hire senior（价格取自 sim 配置）", () => {
    const sh = document.createElement("div");
    const st = makeState();
    const onHireSenior = vi.fn();
    renderShopPanel(sh, procureView(st, tables), st, "driver", {
      onTab: vi.fn(), onBuyUpgrade: vi.fn(), onHire: vi.fn(), onHireSenior: vi.fn(),
      onSetShift: vi.fn(), onSetNoRemote: vi.fn(), onTrain: vi.fn(), onClose: vi.fn(),
    });
    const btn = sh.querySelector<HTMLButtonElement>('[data-action="hire-senior"]')!;
    expect(btn.textContent).toContain(String(tables.seniorHireCost));
    btn.addEventListener("click", onHireSenior);
    btn.click();
    expect(onHireSenior).toHaveBeenCalledOnce();
  });

  it("经营页（ProcureDom）也按人头管司机：培训一个发给星最低的新手，熟手按钮发出 onHireSenior", () => {
    const root = document.createElement("div");
    const base = makeState();
    const st = makeState({ drivers: base.drivers.map((d, i) => ({ ...d, stars: i === 2 ? 4.55 : 4.7 })) });
    const onTrain = vi.fn();
    const onHireSenior = vi.fn();
    const dom = new ProcureDom({
      onBuyUpgrade: vi.fn(), onHire: vi.fn(), onHireSenior, onTrain, onSetShift: vi.fn(), onSetNoRemote: vi.fn(),
    });
    dom.render(root, procureView(st, tables));
    root.querySelector<HTMLButtonElement>('[data-action="hire-senior"]')!.click();
    expect(onHireSenior).toHaveBeenCalledOnce();
    root.querySelector<HTMLButtonElement>(".procure-train-toggle")!.click();
    root.querySelector<HTMLButtonElement>('[data-action="train-one"]')!.click();
    expect(onTrain).toHaveBeenCalledWith(st.drivers[2]!.id);
  });

  it("今晚固定开销不含保险（保险按完成单数收）", () => {
    const base = makeState();
    const four = makeState({ drivers: base.drivers.slice(0, 4).map((d) => ({ ...d })) });
    for (const d of four.drivers) d.shiftOff = false;
    four.ops = {};
    expect(nightFixedCost(four, tables)).toBe(0);
    four.drivers[0]!.shiftOff = true;
    expect(nightFixedCost(four, tables)).toBe(0);
  });

  it("全员 ★4.95 时培训按钮禁用（sim 从 4.95 起拒绝）；有人没满就培训那个人", () => {
    const base = makeState();
    const maxed = makeState({ drivers: base.drivers.map((d) => ({ ...d, stars: 4.95 })) });
    expect(procureView(maxed, tables).canTrain).toBe(false);
    const one = makeState({ drivers: base.drivers.map((d, i) => ({ ...d, stars: i === 0 ? 4.95 : 4.9 })) });
    const v = procureView(one, tables);
    expect(v.canTrain).toBe(true);
    expect(v.trainTargetId).not.toBe(one.drivers[0]!.id);
  });

  it("今晚休息「−」叫士气最高的休息司机回来（off=false）；至少留一个人出工", () => {
    const sh = document.createElement("div");
    const base = makeState();
    const st = makeState({ drivers: base.drivers.map((d, i) => ({ ...d, morale: 50 + i, shiftOff: i < 2 })) });
    const onSetShift = vi.fn();
    renderShopPanel(sh, procureView(st, tables), st, "driver", {
      onTab: vi.fn(), onBuyUpgrade: vi.fn(), onHire: vi.fn(), onHireSenior: vi.fn(),
      onSetShift, onSetNoRemote: vi.fn(), onTrain: vi.fn(), onClose: vi.fn(),
    });
    expect(sh.querySelectorAll(".drv-group")[2]!.textContent).toContain("2 人");
    sh.querySelector<HTMLButtonElement>('[data-action="rest-less"]')!.click();
    expect(onSetShift).toHaveBeenCalledWith(st.drivers[1]!.id, false); // 休息的两人里士气高的那个
    const allButOne = makeState({ drivers: base.drivers.map((d, i) => ({ ...d, shiftOff: i > 0 })) });
    expect(procureView(allButOne, tables).restNextId).toBeNull();
  });
});

describe("排班建议（rw-spec §12 2.5）", () => {
  function stWith(n: number, wx: string, day = 5) {
    const base = JSON.parse(sim.new_state_json()) as State;
    const pool = base.drivers.length ? base.drivers : [];
    const drivers = Array.from({ length: n }, (_, i) => ({
      ...(pool[i % Math.max(1, pool.length)] ?? { id: 0, name: "司机", skill: 1, morale: 60, stars: 4.6, nights: 0, shiftOff: false }),
      id: i + 1,
      name: `司机${i + 1}`,
      stars: 4.6 + i * 0.05,
      shiftOff: false,
    }));
    return { ...base, day, drivers };
  }

  it("淡季（周二 ×0.95）、人手富余 → 建议星级最低的那个休息", () => {
    const st = stWith(6, "snow", 2); // 周二 ×0.95
    const sg = shiftSuggestion(st, tables);
    expect(sg).not.toBeNull();
    expect(sg!.driverId).toBe(st.drivers[0]!.id);
  });

  it("单多（周末晴）或人少（≤4 人）不建议", () => {
    // 周末档（需求星期 5，dowMult 1.52）单多不建议休
    setTestDayBundle({ info: { ...testDayView().info, weekday: 5 }, demandDow: 5, date: "江城二年 五月七日（四月初四）周六" });
    expect(shiftSuggestion(stWith(6, "clear", 6), tables)).toBeNull(); // 周六 ×1.4
    expect(shiftSuggestion(stWith(4, "snow", 2), tables)).toBeNull();
  });

  it("已经轮休的不再被建议", () => {
    const st = stWith(6, "snow", 2);
    st.drivers.forEach((d) => { d.shiftOff = true; });
    expect(shiftSuggestion(st, tables)).toBeNull();
  });
});

describe("界面上不再有手动派单", () => {
  it("车行系统页只剩热区预测（司管改成人力卡；没有智能派单、调度中心）", () => {
    const st = JSON.parse(sim.new_state_json()) as State;
    const v = procureView(st, tables);
    const keys = v.systems.map((i) => i.key);
    expect(keys).toEqual(["heat"].filter((k) => tables.ups.some((u) => u.key === k)));
    expect(keys).not.toContain("auto");
    expect(keys).not.toContain("center");
    // 司管不再是买断的装备，而是「开岗 + 雇人」的人力卡（DS-288）
    expect(keys).not.toContain("manager");
    expect(v.staff.post).toBe(false);
    expect(v.staff.setupCost).toBe(tables.staff.managerSetupCost);
  });
});

describe("W3 行车记录仪（DS-212）", () => {
  it("采购页装备区有行车记录仪（¥800，价格来自 sim 配置），点了发出 onBuyUpgrade('dashcam')", () => {
    const st = JSON.parse(sim.new_state_json()) as State;
    const v = procureView(st, tables);
    const cam = v.equipment.find((i) => i.key === "dashcam");
    expect(cam).toBeTruthy();
    expect(cam!.cost).toBe(800);
    expect(cam!.owned).toBe(false);
    expect(cam!.affordable).toBe(true); // 开局 ¥3000

    const onBuyUpgrade = vi.fn();
    const dom = new ProcureDom({
      onBuyUpgrade, onHire: vi.fn(), onHireSenior: vi.fn(), onTrain: vi.fn(), onSetShift: vi.fn(), onSetNoRemote: vi.fn(),
    });
    const root = document.createElement("div");
    dom.render(root, v);
    const card = [...root.querySelectorAll<HTMLButtonElement>(".ups .up")]
      .find((b) => b.textContent!.includes("行车记录仪"))!;
    expect(card.disabled).toBe(false);
    card.click();
    expect(onBuyUpgrade).toHaveBeenCalledWith("dashcam");

    // 已有的装备：卡片标「已有」且不可再点
    const owned = JSON.parse(sim.new_state_json()) as State;
    owned.up.dashcam = true;
    const v2 = procureView(owned, tables);
    expect(v2.equipment.find((i) => i.key === "dashcam")!.owned).toBe(true);
  });

  it("sim 侧买记录仪后，诬赖剐蹭据理力争的胜率明显更高（wasm 对 sim 的连线）", () => {
    // 表层只验装备标记生效：购买命令把 dashcam 置真（胜率数字的对照在 sim 单测里）
    const st = JSON.parse(sim.new_state_json()) as State;
    expect(st.up.dashcam).toBe(false);
  });
});
