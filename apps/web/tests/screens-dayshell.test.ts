import { describe, expect, it } from "vitest";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import { dayRoot, type DayUi } from "../../../games/daijia/web/screens/dayShell";
import { DaySession } from "../../../games/daijia/web/core/day/session";
import type { State } from "../../../games/daijia/web/core/api/gen";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import { hitTest, layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const tables = JSON.parse(wasm.tables_json()) as Tables;
const sim = { apply_command_json: wasm.apply_command_json };
const find = (n: UiNode, id: string): UiNode | undefined =>
  n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean);
const texts = (n: UiNode, out: string[] = []): string[] => {
  if (n.text) out.push(n.text);
  n.children?.forEach((c) => texts(c, out));
  return out;
};
const session = (state: State) => new DaySession({ state, version: 1, tables, sim, send: async (_c, v) => ({ ok: true, version: v + 1, state }) });
const ui = (over: Partial<DayUi> = {}): DayUi => ({ tab: 0, top: 40, cash: 0, toast: null, scrollY: () => 0, manageSub: 0, shopSub: 0, reportSub: -1, hire: { deposit: true, training: false }, confirm: null, ...over });
const noop = { onPick() {}, onBuff() {}, onTab() {}, onOpenPanel() {}, onClosePanel() {}, onNight() {}, onManageSub() {}, onShopSub() {}, onReportSub() {}, onRename() {}, onPrompt() {}, onHireOpt() {}, onCmd() {}, onBuy() {}, onConfirm() {} };

/** 把新档推进到经营页：开场 → 晨间卡（选第一项）直到 manage。 */
function toManage(): State {
  let st = JSON.parse(wasm.new_state_json()) as State;
  for (let i = 0; i < 20; i++) {
    const s = session(st).screen.k;
    if (s === "manage") return st;
    const cmd = s === "chapterIntro" ? { type: "ackChapter" } : s === "card" ? { type: "pickCard", choice: 0 } : s === "buff" ? { type: "pickBuff", i: 0 } : { type: "reviewAck" };
    st = JSON.parse(wasm.apply_command_json(JSON.stringify(st), JSON.stringify(cmd))).state;
  }
  throw new Error("没推进到经营页");
}

describe("dayRoot", () => {
  it("新档（章节开场）显示晨报页，没有页签栏", () => {
    const root = dayRoot(session(JSON.parse(wasm.new_state_json())), ui(), noop);
    layout(root, 0, 0, 375, 667, m);
    expect(find(root, "morning")).toBeDefined();
    expect(find(root, "tabs")).toBeUndefined();
  });
  it("白天主界面（默认）：只有「经营」与「开工」双按钮，没有页签栏和滚动面板", () => {
    let opened = 0;
    let go = 0;
    const root = dayRoot(session(toManage()), ui({ cash: 12345, company: "夜猫代驾" }), {
      ...noop,
      onOpenPanel: () => (opened += 1),
      onNight: () => (go += 1),
    });
    layout(root, 0, 0, 375, 667, m);
    const t = texts(root).join("|");
    expect(t).toContain("夜猫代驾");
    expect(t).toContain("12,345");
    expect(find(root, "tabs")).toBeUndefined();
    expect(find(root, "page-scroll")).toBeUndefined();
    const topbar = find(root, "topbar")!;
    expect(find(topbar, "to-night")).toBeUndefined();
    const openBtn = find(root, "open-panel")!;
    const nightBtn = find(root, "to-night")!;
    const stage = find(root, "home-stage")!;
    expect(stage.y!).toBeGreaterThan(topbar.y! + topbar.rh!);
    expect(stage.y! + stage.rh!).toBeLessThanOrEqual(openBtn.y!);
    expect(hitTest(root, stage.x! + stage.rw! / 2, stage.y! + stage.rh! / 2)).toBeNull();
    expect(openBtn.y!).toBeGreaterThan(topbar.y! + topbar.rh!);
    expect(nightBtn.y! + nightBtn.rh!).toBeLessThanOrEqual(667);
    hitTest(root, openBtn.x! + 3, openBtn.y! + 3)?.onTap?.();
    hitTest(root, nightBtn.x! + 3, nightBtn.y! + 3)?.onTap?.();
    expect(opened).toBe(1);
    expect(go).toBe(1);
  });
  it("经营面板（panelOpen=true）：顶栏有公司名和现金，页签栏三项且无「开工」，点页签回调下标", () => {
    const picked: number[] = [];
    const root = dayRoot(session(toManage()), ui({ panelOpen: true, cash: 12345, company: "夜猫代驾" }), { ...noop, onTab: (i) => picked.push(i) });
    layout(root, 0, 0, 375, 667, m);
    const t = texts(root).join("|");
    expect(t).toContain("夜猫代驾");
    expect(t).toContain("12,345");
    for (const label of ["经营", "采购", "战报"]) expect(t).toContain(label);
    expect(find(root, "to-night")).toBeUndefined();
    const tab = find(root, "tabs-1")!;
    hitTest(root, tab.x! + 3, tab.y! + 3)?.onTap?.();
    expect(picked).toEqual([1]);
  });
  it("提示：ui.toast 或会话的 lastError 都会出现", () => {
    const s = session(toManage());
    const root = dayRoot(s, ui({ toast: "钱不够" }), noop);
    layout(root, 0, 0, 375, 667, m);
    expect(find(root, "toast")).toBeDefined();
    expect(texts(root)).toContain("钱不够");
    s.lastError = "断网";
    const root2 = dayRoot(s, ui(), noop);
    layout(root2, 0, 0, 375, 667, m);
    expect(texts(root2)).toContain("断网");
  });
});

describe("dayRoot：经营 / 采购页签内容", () => {
  it("经营首页是三张卡片，点卡片回调下标；顶部返回栏可关闭面板回到主界面", () => {
    const picked: number[] = [];
    let closed = 0;
    const root = dayRoot(session(toManage()), ui({ tab: 0, panelOpen: true, manageSub: -1 }), {
      ...noop,
      onManageSub: (i) => picked.push(i),
      onClosePanel: () => (closed += 1),
    });
    layout(root, 0, 0, 375, 667, m);
    expect(find(root, "sub-1")).toBeUndefined();
    for (const l of ["活动", "调度", "价格方案"]) expect(texts(root)).toContain(l);
    const back = find(root, "back")!;
    expect(find(root, "back-title")!.text).toBe("经营");
    hitTest(root, back.x! + 3, back.y! + 3)?.onTap?.();
    expect(closed).toBe(1);
    const card = find(root, "hub-2")!;
    hitTest(root, card.x! + 3, card.y! + 3)?.onTap?.();
    expect(picked).toEqual([2]);
  });
  it("经营详情页有返回栏；点返回、点已高亮的页签都回到首页（-1），点别的页签正常切换", () => {
    const picked: number[] = [];
    const tabs: number[] = [];
    let closed = 0;
    const root = dayRoot(session(toManage()), ui({ tab: 0, panelOpen: true, manageSub: 0 }), {
      ...noop,
      onManageSub: (i) => picked.push(i),
      onTab: (i) => tabs.push(i),
      onClosePanel: () => (closed += 1),
    });
    layout(root, 0, 0, 375, 667, m);
    expect(texts(root).join("|")).toContain("当前价格方案");
    const back = find(root, "back")!;
    hitTest(root, back.x! + 3, back.y! + 3)?.onTap?.();
    expect(closed).toBe(0);
    const t0 = find(root, "tabs-0")!;
    hitTest(root, t0.x! + 3, t0.y! + 3)?.onTap?.();
    const t1 = find(root, "tabs-1")!;
    hitTest(root, t1.x! + 3, t1.y! + 3)?.onTap?.();
    expect(picked).toEqual([-1, -1]);
    expect(tabs).toEqual([1]);
  });
  it("采购首页是系统 / 装备 / 司机三张卡片，摘要里有司机人数；司机详情页有招人", () => {
    const home = dayRoot(session(toManage()), ui({ tab: 1, panelOpen: true, shopSub: -1 }), noop);
    layout(home, 0, 0, 375, 667, m);
    for (const l of ["系统", "装备", "司机"]) expect(texts(home)).toContain(l);
    expect(texts(home).join("|")).toContain("名司机");
    const root = dayRoot(session(toManage()), ui({ tab: 1, panelOpen: true, shopSub: 2 }), noop);
    layout(root, 0, 0, 375, 667, m);
    expect(find(root, "back")).toBeDefined();
    expect(texts(root).join("|")).toContain("招司机");
  });
  it("买前确认对话框：点「还是要买」回调 true，点「先不买」回调 false，且盖在页签栏和主界面按钮之上", () => {
    const answers: boolean[] = [];
    const root = dayRoot(session(toManage()), ui({ tab: 1, panelOpen: true, confirm: { title: "钱可能不够", body: "买完只剩 ¥10" } }), { ...noop, onConfirm: (y) => answers.push(y) });
    layout(root, 0, 0, 375, 667, m);
    const yes = find(root, "confirm-yes")!;
    const no = find(root, "confirm-no")!;
    hitTest(root, yes.x! + 3, yes.y! + 3)?.onTap?.();
    hitTest(root, no.x! + 3, no.y! + 3)?.onTap?.();
    expect(answers).toEqual([true, false]);
    const tab = find(root, "tabs-0")!;
    expect(hitTest(root, tab.x! + 3, tab.y! + 3)?.id).not.toBe("tabs-0");

    const homeRoot = dayRoot(session(toManage()), ui({ panelOpen: false, confirm: { title: "钱可能不够", body: "买完只剩 ¥10" } }), noop);
    layout(homeRoot, 0, 0, 375, 667, m);
    const nightBtn = find(homeRoot, "to-night")!;
    expect(hitTest(homeRoot, nightBtn.x! + 3, nightBtn.y! + 3)?.id).not.toBe("to-night");
  });
  it("顶部安全区是不透明遮罩且排在内容之后：页面内容滚上去不会从顶栏上方漏出来", () => {
    const root = dayRoot(session(toManage()), ui({ tab: 0, panelOpen: true, manageSub: 0 }), noop);
    layout(root, 0, 0, 375, 667, m);
    const safe = find(root, "safe-top")!;
    expect(safe.h).toBe(40);
    expect(safe.z).toBeGreaterThanOrEqual(1);
    expect(safe.style?.fill).toBeTruthy();
    // 顶栏本身也是不透明、z:1
    const bar = find(root, "topbar")!;
    expect(bar.z).toBeGreaterThanOrEqual(1);
    expect(bar.style?.fill).toBeTruthy();
  });
  it("战报页签首页是「设置」卡片；点进去有公司名和「改名」按钮", () => {
    const picked: number[] = [];
    const home = dayRoot(session(toManage()), ui({ tab: 2, panelOpen: true, reportSub: -1, company: "夜鹰车队" }), { ...noop, onReportSub: (i) => picked.push(i) });
    layout(home, 0, 0, 375, 1600, m);
    expect(texts(home)).toContain("设置");
    expect(texts(home).join("|")).toContain("公司名：夜鹰车队");
    for (const t of ["经营走势", "昨晚热力图", "商圈口碑", "财报", "平台与联盟", "服务商合同", "同行与威胁", "设置"]) expect(texts(home)).toContain(t);
    const card = find(home, "hub-7")!;
    hitTest(home, card.x! + 3, card.y! + 3)?.onTap?.();
    expect(picked).toEqual([7]);

    let renamed = 0;
    const detail = dayRoot(session(toManage()), ui({ tab: 2, panelOpen: true, reportSub: 7, company: "夜鹰车队" }), { ...noop, onRename: () => (renamed += 1) });
    layout(detail, 0, 0, 375, 667, m);
    expect(find(detail, "settings-company-name")!.text).toBe("夜鹰车队");
    expect(find(detail, "back")).toBeDefined();
    const b = find(detail, "settings-rename")!;
    hitTest(detail, b.x! + 3, b.y! + 3)?.onTap?.();
    expect(renamed).toBe(1);
  });
  it("文字输入框：显示草稿，确定 / 取消回调，盖住页签栏", () => {
    const answers: boolean[] = [];
    const root = dayRoot(session(toManage()), ui({ tab: 2, panelOpen: true, reportSub: 7, prompt: { title: "改公司名", body: "2–8 个字", value: "夜鹰" } }), { ...noop, onPrompt: (ok) => answers.push(ok) });
    layout(root, 0, 0, 375, 667, m);
    expect(texts(root).join("|")).toContain("「夜鹰」");
    for (const id of ["prompt-ok", "prompt-cancel"]) {
      const n = find(root, id)!;
      hitTest(root, n.x! + 3, n.y! + 3)?.onTap?.();
    }
    expect(answers).toEqual([true, false]);
    const tab = find(root, "tabs-0")!;
    expect(hitTest(root, tab.x! + 3, tab.y! + 3)?.id).not.toBe("tabs-0");
  });
  it("详情页返回栏：返回按钮窄且靠左，标题居中（和返回按钮对称留位）", () => {
    const root = dayRoot(session(toManage()), ui({ tab: 0, panelOpen: true, manageSub: 0 }), noop);
    layout(root, 0, 0, 375, 667, m);
    const bar = find(root, "backbar")!;
    const back = find(root, "back")!;
    const title = find(root, "back-title")!;
    expect(back.rw).toBe(64);
    expect(back.x).toBe(bar.x! + 8); // 靠左，只留边距
    // 标题文字区域的中心 = 整条栏的中心（标题节点左右各让出一个返回按钮的宽度）
    expect(title.x! + title.rw! / 2).toBeCloseTo(bar.x! + bar.rw! / 2, 5);
    expect(title.style?.textAlign).toBe("center");
    expect(title.text).toBe("活动");
  });
});
