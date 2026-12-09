// @vitest-environment jsdom
import { describe, expect, it, vi } from "vitest";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import type { Snapshot, State } from "../../../games/daijia/web/core/api/gen";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import { NightController } from "../../../games/daijia/web/core/night/controller";
import type { NightDriver } from "../../../games/daijia/web/core/night/driver";
import { NightHudController, nightHudView } from "../../../games/daijia/web/hud";
import { MW } from "../../../platform/web/src/city/city";

const tables = JSON.parse(sim.tables_json()) as Tables;

function makeMockSnap(over: Partial<Snapshot> = {}): Snapshot {
  return {
ch: 0, chName: "电话代驾", windowEnd: 91, windowProgress: 0.1, title: "个体户",
    t: 1412,
    tick: 1200,
    dueEnd: false,
    ended: false,
    cash: 3726,
    rating: 4.55,
    done: 8,
    lost: 0,
    weather: "小雪",
    season: "winter",
    wx: "snow", date: "江城二年 五月十六日（四月十四）周一",
    dark: 1,
    car: 1,
    temp: [-2, 4] as [number, number],
    holiday: null,
    orders: [
      {
        id: 1,
        kind: "std",
        vEnt: 5 * MW,
        vName: "酒吧街",
        vUp: true,
        vZone: "bar",
        destName: "东湖",
        destEnt: 20,
        km: 4,
        fare: 68,
        pat: 15,
        t0: 1405,
        state: "wait",
        d: null,
        car: 0,
      },
      {
        id: 2,
        kind: "vip",
        vEnt: 10 * MW,
        vName: "餐饮街",
        vUp: false,
        vZone: "food",
        destName: "南站",
        destEnt: 80,
        km: 6,
        fare: 120,
        pat: 18,
        t0: 1400, // 更早，等得最久
        state: "wait",
        d: null,
        car: 0,
      },
    ],
    drivers: [
      { id: 1, name: "老张", state: "driving", path: [], seg: 0, frac: 0, fat: 0.2, earn: 200, trips: 3, restUntil: 0, awayUntil: 0, order: 3 },
      { id: 2, name: "小李", state: "idle", path: [], seg: 0, frac: 0, fat: 0.1, earn: 100, trips: 2, restUntil: 0, awayUntil: 0, order: null },
    ],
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

describe("拍板事件不卡住接单：不降速，30 秒没人点自动收起", () => {
  function ctrlWith(get: () => Snapshot) {
    const driver: NightDriver = {
      newNight: (_s: State) => {},
      tick: () => false,
      input: () => true,
      snapshot: get,
      finish: () => ({} as ReturnType<NightDriver["finish"]>),
    };
    const ctrl = new NightController(driver, { onSnapshot: () => {}, onEnd: () => {} });
    (globalThis as unknown as { requestAnimationFrame?: unknown }).requestAnimationFrame = () => 0;
    ctrl.start();
    return ctrl;
  }

  it("有待拍板时保持 4X（不暂停、不降速），也能随时调倍速", () => {
    let snap = makeMockSnap({ dec: null });
    const ctrl = ctrlWith(() => snap);
    ctrl.setSpeed(4);
    snap = makeMockSnap({ dec: { k: "vip", dr: null, ord: null, leftMin: 8 } });
    ctrl.stepOnce();
    expect(ctrl.speed).toBe(4);
    ctrl.setSpeed(2);
    expect(ctrl.speed).toBe(2);
  });

  it("拍板对话框挂满 30 秒没人点：自动收起，留「待你拍板」浮标", () => {
    const now = vi.spyOn(performance, "now");
    now.mockReturnValue(1000);
    const roots = { top: document.createElement("div"), mid: document.createElement("div"), dialog: document.createElement("div"), bottom: document.createElement("div") };
    const hud = new NightHudController();
    const cb = { onSetSpeed: vi.fn(), onFocusWaiting: vi.fn(), onSkipToEnd: vi.fn(), onDecide: vi.fn() };
    const dec = makeMockSnap({ dec: { k: "vip", dr: null, ord: null, leftMin: 8 } });
    hud.render(roots, dec, 23, tables, 3000, 1, cb);
    expect(roots.dialog.querySelector(".hud-dialog")).not.toBeNull();
    now.mockReturnValue(1000 + 29_000);
    hud.render(roots, dec, 23, tables, 3000, 1, cb);
    expect(roots.dialog.querySelector(".hud-dialog")).not.toBeNull();
    now.mockReturnValue(1000 + 31_000);
    hud.render(roots, dec, 23, tables, 3000, 1, cb);
    expect(roots.dialog.querySelector(".hud-dialog")).toBeNull();
    expect(roots.mid.querySelector('[data-action="reopen-decision"]')).not.toBeNull();
    now.mockRestore();
  });
});

describe("DS-142 夜里 HUD 视图与渲染", () => {
  it("渲染时钟、今晚收入、2x2倍速、要你拍板与底部状态胶囊，点「N 单在等司机」定位最长等待单", () => {
    const snap = makeMockSnap({ dec: { k: "vip", dr: null, ord: null, leftMin: 5 } });
    const v = nightHudView(snap, 23, tables, 3000, 1);
    expect(v.clockTime).toBe("23:32");
    expect(nightHudView(makeMockSnap({ t: 30 * 60 }), 23, tables, 3000, 1).clockTime).toBe("06:00");
    expect(v.nightNetText).toBe("今晚 +¥726");
    expect(v.onRoadCount).toBe(1);
    expect(v.idleCount).toBe(1);
    expect(v.waitingCount).toBe(2);
    expect(v.longestWaitingMapPos).toEqual({ x: 4, y: 84 });

    const top = document.createElement("div");
    const mid = document.createElement("div");
    const dialog = document.createElement("div");
    const bottom = document.createElement("div");
    const onFocusWaiting = vi.fn();

    const hudCtrl = new NightHudController();
    hudCtrl.render({ top, mid, dialog, bottom }, snap, 23, tables, 3000, 1, {
      onSetSpeed: vi.fn(),
      onFocusWaiting,
      onSkipToEnd: vi.fn(),
      onDecide: vi.fn(),
    });

    // 倍速在下部操作台，司机状态在上部看板
    expect(bottom.querySelectorAll('[data-action="cycle-speed"]')).toHaveLength(1);
    expect(top.querySelectorAll(".night-stat-pill")).toHaveLength(3);
    expect(dialog.hidden).toBe(false);
    expect(dialog.querySelector(".hud-dialog-name")?.textContent).toBe("要你拍板");
    expect(dialog.querySelector(".hud-dialog-hint")?.textContent).toContain("过时按默认");

    const waitBtn = top.querySelector(".night-stat-pill.clickable") as HTMLButtonElement;
    // 读成一句话：「2 单在等司机」（数字在前）
    expect(waitBtn.textContent).toBe("2单在等司机");
    waitBtn.click();
    expect(onFocusWaiting).toHaveBeenCalledWith({ x: 4, y: 84 });
    expect(bottom.querySelector('[data-action="skip-night"]')?.textContent).toContain("跑完今晚");
  });

  it("每个 tick 重渲染时倍速按钮和拍板按钮不被替换；倍速一个按钮 1X→2X→4X→1X 循环", () => {
    const roots = {
      top: document.createElement("div"),
      mid: document.createElement("div"),
      dialog: document.createElement("div"),
      bottom: document.createElement("div"),
    };
    const onSetSpeed = vi.fn();
    const onDecide = vi.fn();
    const cb = { onSetSpeed, onFocusWaiting: vi.fn(), onSkipToEnd: vi.fn(), onDecide };
    const hudCtrl = new NightHudController();
    const snap = makeMockSnap({ dec: { k: "vip", dr: null, ord: null, leftMin: 5 } });
    hudCtrl.render(roots, snap, 23, tables, 3000, 1, cb);
    const spBtn = roots.bottom.querySelector('[data-action="cycle-speed"]') as HTMLButtonElement;
    const decBtn = roots.dialog.querySelector(".hud-dialog-btn") as HTMLButtonElement;
    expect(spBtn.textContent).toBe("1X");

    // 模拟下一 tick：时间推进、倒计时减少
    hudCtrl.render(roots, makeMockSnap({ t: 1413, dec: { k: "vip", dr: null, ord: null, leftMin: 4 } }), 23, tables, 3000, 1, cb);
    expect(roots.bottom.querySelector('[data-action="cycle-speed"]')).toBe(spBtn);
    expect(roots.dialog.querySelector(".hud-dialog-btn")).toBe(decBtn);
    expect(roots.dialog.querySelector(".hud-dialog-count")?.textContent).toBe("4分钟");

    // 一个按钮循环：1X → 2X → 4X → 1X
    spBtn.click();
    expect(onSetSpeed).toHaveBeenLastCalledWith(2);
    hudCtrl.render(roots, snap, 23, tables, 3000, 2, cb);
    expect(spBtn.textContent).toBe("2X");
    spBtn.click();
    expect(onSetSpeed).toHaveBeenLastCalledWith(4);
    hudCtrl.render(roots, snap, 23, tables, 3000, 4, cb);
    expect(spBtn.textContent).toBe("4X");
    spBtn.click();
    expect(onSetSpeed).toHaveBeenLastCalledWith(1);

    decBtn.click();
    expect(onDecide).toHaveBeenCalledWith(0);
  });
});
