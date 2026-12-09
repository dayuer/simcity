import { describe, expect, it } from "vitest";
import { nextSpeed, nightRoot, NIGHT_SPEEDS, type NightActions, type NightScreenUi } from "../../../games/daijia/web/screens/night";
import { hitTest, layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const find = (n: UiNode, id: string): UiNode | undefined => (n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean));
const texts = (n: UiNode, out: string[] = []): string[] => {
  if (n.text) out.push(n.text);
  n.children?.forEach((c) => texts(c, out));
  return out;
};
const tap = (root: UiNode, id: string) => {
  const n = find(root, id)!;
  expect(n, `没有节点 ${id}`).toBeDefined();
  hitTest(root, n.x! + 3, n.y! + 3)?.onTap?.();
};

const view = { clockMeta: "第 3 晚 · 周三 · 晴", clockTime: "23:40", nightNetText: "今晚 +¥250", nightNetNeg: false, speed: 1, onRoadCount: 12, idleCount: 30, waitingCount: 3, longestWaitingEnt: null };
const ui = (over: Partial<NightScreenUi> = {}): NightScreenUi => ({
  top: 40,
  bottom: 20,
  view,
  zonesOpen: false,
  zones: [
    { slot: 0, name: "餐饮街·北口", surge: 1, cdLeft: 0 },
    { slot: 1, name: "餐饮街·中段", surge: 1.3, cdLeft: 9 },
  ],
  scrollY: () => 0,
  dec: null,
  toast: null,
  ...over,
});
const calls: string[] = [];
const act: NightActions = {
  onCycleSpeed: () => calls.push("speed"),
  onFocusWaiting: () => calls.push("focus"),
  onSkip: () => calls.push("skip"),
  onToggleZones: () => calls.push("zones"),
  onCallZone: (s) => calls.push(`call:${s}`),
  onDecide: (c) => calls.push(`decide:${c}`),
};
const mk = (u: NightScreenUi) => {
  const root = nightRoot(u, act);
  layout(root, 0, 0, 375, 812, m);
  calls.length = 0;
  return root;
};

describe("nightRoot", () => {
  it("顶部：时钟面板（日期天气 + 时间）和今晚净收入胶囊", () => {
    const t = texts(mk(ui())).join("|");
    for (const s of ["23:40", "今晚 +¥250", "第 3 晚 · 周三 · 晴"]) expect(t).toContain(s);
  });
  it("面板靠着顶部、宽度受限：右边留出胶囊按钮和游戏手柄图标的位置，三个状态标签放得下", () => {
    // 字宽按最坏情况算：每个字一个字号宽（真实字体里汉字约等于字号，数字和空格更窄）
    const worst: Measure = (t, sz) => [...t].length * sz;
    const root = nightRoot(ui({ top: 12, panelW: 220 }), act);
    layout(root, 0, 0, 375, 812, worst);
    const wrap = find(root, "night-hud-wrap")!;
    expect(wrap.y).toBe(12);
    expect(wrap.x).toBe(0);
    expect(wrap.rw).toBe(220);
    // 面板里的所有东西都在 220 宽以内（不会伸到右边去挡胶囊）
    for (const id of ["night-top", "night-meta", "night-counts", "night-road", "night-idle", "night-wait", "night-net"]) {
      const n = find(root, id)!;
      expect(n.x! + n.rw!, id).toBeLessThanOrEqual(220);
    }
    // 不传宽度就铺满
    expect(find(mk(ui()), "night-hud-wrap")!.rw).toBe(375);
  });
  it("倍速：一个按钮显示当前档，点一下回调；档位循环 1× → 2× → 4× → 1×（和网页版一致，没有暂停）", () => {
    const root = mk(ui());
    expect(find(root, "speed-btn")!.text).toBe("1×");
    tap(root, "speed-btn");
    expect(calls).toEqual(["speed"]);
    expect(find(mk(ui({ view: { ...view, speed: 4 } })), "speed-btn")!.text).toBe("4×");
    expect(NIGHT_SPEEDS.map(nextSpeed)).toEqual([2, 4, 1]);
    expect(nextSpeed(0)).toBe(2); // 不在档位里（比如暂停过）也能走到下一档
  });
  it("状态胶囊：忙碌 / 空闲 / N 单在等司机；有单在等时点最后一个定位，没单时不响应", () => {
    const root = mk(ui());
    const t = texts(root).join("|");
    for (const s of ["忙碌 12", "空闲 30", "3 单在等"]) expect(t).toContain(s);
    tap(root, "night-wait");
    expect(calls).toEqual(["focus"]);
    // 「忙碌」前面的彩点是红色
    expect(find(root, "night-road")!.children![0]!.style?.fill).toBe("#ff5d6c");
    const none = mk(ui({ view: { ...view, waitingCount: 0 } }));
    expect(find(none, "night-wait")!.onTap).toBeUndefined();
  });
  it("「跑完今晚」带副标题；跑完、商圈按钮回调；空白处不命中任何节点（让给地图）", () => {
    expect(texts(mk(ui())).join("|")).toContain("剩下的交给小周，直接收工结算");
    const root = mk(ui());
    tap(root, "skip-btn");
    tap(root, "zones-btn");
    expect(calls).toEqual(["skip", "zones"]);
    expect(hitTest(root, 180, 400)).toBeNull();
  });
  it("商圈抽屉：展开才有；溢价显示倍数；冷却中的调人按钮灰掉不响应，可用的回调槽位", () => {
    expect(find(mk(ui()), "zones-sheet")).toBeUndefined();
    const root = mk(ui({ zonesOpen: true }));
    expect(find(root, "zones-sheet")).toBeDefined();
    expect(find(root, "zone-1-surge")!.text).toBe("溢价 ×1.3");
    expect(find(root, "zone-0-surge")).toBeUndefined();
    expect(find(root, "zone-call-1")!.disabled).toBe(true);
    expect(find(root, "zone-call-1")!.text).toBe("9分");
    tap(root, "zone-call-0");
    tap(root, "zone-call-1");
    expect(calls).toEqual(["call:0"]);
  });
  it("拍板对话框：显示文案、倒计时和默认项；点选项回调下标；盖住底下的按钮", () => {
    const root = mk(ui({ dec: { key: "leave", title: "司机想请假", body: "小周说家里孩子发烧。", options: ["准假，今晚收工", "不准，接着干"], leftMin: 7, def: 1 } }));
    const t = texts(root).join("|");
    expect(t).toContain("司机想请假");
    expect(t).toContain("7 分钟后自动选「不准，接着干」");
    tap(root, "dec-0");
    tap(root, "dec-1");
    expect(calls).toEqual(["decide:0", "decide:1"]);
    expect(find(root, "dec-1")!.style?.look).toBe("primary");
    // 对话框期间点底部的「跑完」被遮罩吞掉
    const skip = find(root, "skip-btn")!;
    expect(hitTest(root, skip.x! + 3, skip.y! + 3)?.id).not.toBe("skip-btn");
  });
});
