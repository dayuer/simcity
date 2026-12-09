// apps/web/tests/ui-widgets.test.ts
import { describe, expect, it } from "vitest";
import { shouldStackButtons } from "../../../platform/web/src/ui/widgets";
import { button, dialog, stepper, tabBar, toast } from "../../../platform/web/src/ui/widgets";
import { parseColor } from "../../../platform/web/src/gfx/color";
import { drawTree, TextCache } from "../../../platform/web/src/ui/draw";
import { hitTest, layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const find = (n: UiNode, id: string): UiNode | undefined =>
  n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean);
const tapAt = (root: UiNode, id: string) => {
  const n = find(root, id)!;
  hitTest(root, n.x! + 2, n.y! + 2)?.onTap?.();
};

describe("button", () => {
  it("禁用时不响应点击，外观是灰的", () => {
    let n = 0;
    const b = button({ id: "b", text: "买", onTap: () => (n += 1), disabled: true });
    const root: UiNode = { dir: "col", children: [b] };
    layout(root, 0, 0, 200, 100, m);
    tapAt(root, "b");
    expect(n).toBe(0);
    expect(b.disabled).toBe(true);
  });
});

describe("tabBar", () => {
  it("等分宽度，选中的页签外观不同，点击回调带下标", () => {
    const picked: number[] = [];
    const bar = tabBar({ id: "tabs", labels: ["经营", "采购", "战报"], active: 1, onPick: (i) => picked.push(i) });
    layout(bar, 0, 0, 300, 56, m);
    const tabs = bar.children!;
    expect(tabs.map((t) => t.rw)).toEqual([(300 - 8) / 3, (300 - 8) / 3, (300 - 8) / 3]); // 减去两个 4 的间距
    const uneven = tabBar({ id: "u", labels: ["经", "采购订单", "战报"], active: 0, onPick: () => {} });
    layout(uneven, 0, 0, 300, 56, m);
    expect(new Set(uneven.children!.map((t) => t.rw)).size).toBe(1); // 文字长短不影响宽度
    expect(tabs[1]!.style?.look).toBe("primary");
    expect(tabs[0]!.style?.look).toBe("secondary");
    tapAt(bar, "tabs-2");
    expect(picked).toEqual([2]);
  });
});

describe("stepper", () => {
  it("到下限时 − 禁用，到上限时 + 禁用，点击回调给出新值", () => {
    const vals: number[] = [];
    const lo = stepper({ id: "s", value: 0, min: 0, max: 3, onChange: (v) => vals.push(v) });
    layout(lo, 0, 0, 200, 48, m);
    expect(find(lo, "s-dec")!.disabled).toBe(true);
    tapAt(lo, "s-inc");
    expect(vals).toEqual([1]);
    const hi = stepper({ id: "t", value: 3, min: 0, max: 3, onChange: (v) => vals.push(v) });
    expect(find(hi, "t-inc")!.disabled).toBe(true);
    expect(find(hi, "t-dec")!.disabled).toBe(false);
  });
});

describe("dialog", () => {
  const build = () => {
    const log = { ok: 0, under: 0 };
    const page: UiNode = { dir: "col", id: "page", onTap: () => (log.under += 1), children: [{ h: 800 }] };
    const dlg = dialog({
      title: "确认",
      body: "要招这个人吗？",
      buttons: [
        { id: "ok", text: "招", primary: true, onTap: () => (log.ok += 1) },
        { id: "no", text: "算了", disabled: true, onTap: () => {} },
      ],
    });
    const root: UiNode = { dir: "col", children: [page, dlg] }; // 对话框是页面树里最后一个子节点，叠在上面
    layout(root, 0, 0, 375, 667, m);
    return { log, page, dlg, root };
  };
  const tap = (root: UiNode, x: number, y: number) => {
    const hit = hitTest(root, x, y);
    hit?.onTap?.();
    return hit;
  };

  it("居中面板", () => {
    const { dlg } = build();
    expect([dlg.x, dlg.y, dlg.rw, dlg.rh]).toEqual([0, 0, 375, 667]);
    const panel = find(dlg, "dialog-panel")!;
    expect(panel.x! >= 0 && panel.x! + panel.rw! <= 375).toBe(true);
    // 面板底部含 4 像素投影，肉眼居中看本体；这里按节点矩形居中
    expect(Math.abs(panel.y! + panel.rh! / 2 - 667 / 2)).toBeLessThan(2);
  });

  it("点遮罩不穿透到下层页面（页面本身确实可点）", () => {
    const { log, page, dlg, root } = build();
    expect(hitTest(page, 5, 5)).toBe(page); // 对照：没有对话框时页面会被点到
    const hit = tap(root, 5, 5);
    expect(hit).toBe(dlg);
    expect(log.under).toBe(0);
  });

  it("点面板空白处也不穿透；按钮可点", () => {
    const { log, page, dlg, root } = build();
    const panel = find(dlg, "dialog-panel")!;
    expect(tap(root, panel.x! + 3, panel.y! + 3)).toBe(panel);
    expect(log.under).toBe(0);
    const ok = find(dlg, "ok")!;
    tap(root, ok.x! + 2, ok.y! + 2);
    expect(log.ok).toBe(1);
    expect(log.under).toBe(0);
  });

  it("禁用的按钮点了没反应，也不会落到下层页面", () => {
    const { log, page, dlg, root } = build();
    const no = find(dlg, "no")!;
    expect(tap(root, no.x! + 2, no.y! + 2)).toBe(find(dlg, "dialog-panel"));
    expect(log.under).toBe(0);
  });

  it("长文案或三选项自动竖排且高度撑开，文字绝不超出按钮边框", () => {
    const dlg = dialog({
      title: "投诉司机态度差",
      body: "有客人投诉小李态度差，说要发到本地群里。",
      buttons: [
        { id: "d0", text: "替他道歉，送 ¥20 券", primary: true, onTap: () => {} },
        { id: "d1", text: "批评他，扣他士气", onTap: () => {} },
        { id: "d2", text: "自费送他去培训（¥300，★+0.15）", onTap: () => {} },
      ],
    });
    const root: UiNode = { dir: "col", children: [dlg] };
    layout(root, 0, 0, 320, 667, m);
    const panel = find(dlg, "dialog-panel")!;
    const btns = ["d0", "d1", "d2"].map((id) => find(dlg, id)!);
    // 竖排：垂直坐标严格递增，横向铺满面板内宽
    expect(btns[1]!.y!).toBeGreaterThanOrEqual(btns[0]!.y! + btns[0]!.rh!);
    expect(btns[2]!.y!).toBeGreaterThanOrEqual(btns[1]!.y! + btns[1]!.rh!);
    for (const b of btns) {
      expect(b.x!).toBeGreaterThanOrEqual(panel.x!);
      expect(b.x! + b.rw!).toBeLessThanOrEqual(panel.x! + panel.rw! + 0.01);
      expect(b.y! + b.rh!).toBeLessThanOrEqual(panel.y! + panel.rh! + 0.01);
      const minNeeded = b.lines!.length * (b.style?.size ?? 14) * 1.35 + 4;
      expect(b.rh!).toBeGreaterThanOrEqual(minNeeded);
    }
  });
});

describe("对话框遮罩半透明", () => {
  it("遮罩颜色是 rgba，GL 路径的 parseColor 认得，alpha < 1", () => {
    const dlg = dialog({ title: "t", body: "b", buttons: [] });
    const c = parseColor(dlg.style!.fill!);
    expect(c[3]).toBeGreaterThan(0);
    expect(c[3]).toBeLessThan(1);
    expect(c.slice(0, 3)).toEqual([5, 6, 12]);
  });
  it("画出来时 fillStyle 原样交给上下文（遮罩没被当成不透明色）", () => {
    const dlg = dialog({ title: "t", body: "b", buttons: [] });
    layout({ dir: "col", children: [dlg] }, 0, 0, 375, 667, m);
    const fills: string[] = [];
    let style = "";
    const ctx = {
      get fillStyle() { return style; },
      set fillStyle(v: string) { style = v; },
      globalAlpha: 1,
      fillRect: (x: number, y: number, w: number, h: number) => { if (w === 375 && h === 667) fills.push(style); },
      drawImage: () => {},
      save: () => {},
      restore: () => {},
    };
    const texts = new TextCache({ measure: m, raster: (t, s) => ({ canvas: { width: 1, height: 1 }, w: [...t].length * s * 0.6, h: s }) });
    drawTree(ctx as never, dlg, { scale: 1, texts });
    expect(fills).toEqual(["rgba(5,6,12,0.72)"]);
  });
});

describe("toast", () => {
  it("放进页面树叠在上面：贴底居中，不挡点击（没有 onTap）", () => {
    let under = 0;
    const page: UiNode = { id: "page", dir: "col", onTap: () => (under += 1), children: [{ h: 667 }] };
    const t = toast("钱不够");
    const root: UiNode = { dir: "col", children: [page, t] };
    layout(root, 0, 0, 375, 667, m);
    expect([t.x, t.y, t.rw, t.rh]).toEqual([0, 0, 375, 667]);
    const bubble = find(t, "toast-bubble")!;
    expect(bubble.y! + bubble.rh!).toBeGreaterThan(500);
    expect(hitTest(root, bubble.x! + 2, bubble.y! + 2)).toBe(page); // 点在气泡上也落到下层
    expect(hitTest(root, 5, 5)).toBe(page);
  });
});

describe("shouldStackButtons", () => {
  it("默认阈值：2 按钮且单按钮 <=7、总长 <=12 时横排，任一项超限则堆叠", () => {
    expect(shouldStackButtons([])).toBe(false);
    expect(shouldStackButtons(["一二三四五六七", "八九十甲乙"])).toBe(false); // 单7、总12
    expect(shouldStackButtons(["一二三四五六七八", "好"])).toBe(true); // 单8 > 7
    expect(shouldStackButtons(["一二三四五六七", "八九十甲乙丙"])).toBe(true); // 总13 > 12
    expect(shouldStackButtons(["甲", "乙", "丙"])).toBe(true); // 数量 3 > 2
  });

  it("支持自定义阈值：maxRowCount / maxSingle / maxTotal 边界准确", () => {
    expect(shouldStackButtons(["甲", "乙", "丙"], { maxRowCount: 3 })).toBe(false);
    expect(shouldStackButtons(["甲", "乙", "丙", "丁"], { maxRowCount: 3 })).toBe(true);
    expect(shouldStackButtons(["一二三四五六", "七八九十"], { maxSingle: 6, maxTotal: 10 })).toBe(false);
    expect(shouldStackButtons(["一二三四五六七", "八"], { maxSingle: 6, maxTotal: 10 })).toBe(true);
    expect(shouldStackButtons(["一二三四五六", "七八九十甲"], { maxSingle: 6, maxTotal: 10 })).toBe(true);
  });

  it("单按钮即使总字数超过 maxTotal（未超 maxSingle）也不堆叠，且按 Unicode 码点计数", () => {
    expect(shouldStackButtons(["123456"], { maxSingle: 8, maxTotal: 4 })).toBe(false);
    expect(shouldStackButtons(["🚗💨夜班派单", "出发吧"])).toBe(false); // 码点 6+3=9 <= 12
  });
});
