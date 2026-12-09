import { describe, expect, it } from "vitest";
import { choiceCard, segmented, shopCard, toggleRow } from "../../../platform/web/src/ui/widgets";
import { hitTest, layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const find = (n: UiNode, id: string): UiNode | undefined =>
  n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean);
const tap = (root: UiNode, id: string) => {
  const n = find(root, id)!;
  hitTest(root, n.x! + 2, n.y! + 2)?.onTap?.();
};
const texts = (n: UiNode, out: string[] = []): string[] => {
  if (n.text) out.push(n.text);
  n.children?.forEach((c) => texts(c, out));
  return out;
};
const page = (...kids: UiNode[]): UiNode => ({ dir: "col", w: "fill", h: "fill", gap: 6, children: kids });

describe("toggleRow", () => {
  it("开关点击回调；开着是主色并显示「开」", () => {
    let n = 0;
    const root = page(toggleRow({ id: "op-a", title: "活动", desc: "说明", on: true, onTap: () => (n += 1) }));
    layout(root, 0, 0, 375, 600, m);
    expect(find(root, "op-a-sw")!.style?.look).toBe("primary");
    expect(texts(root)).toContain("开");
    tap(root, "op-a-sw");
    expect(n).toBe(1);
  });
  it("锁定：没有开关，说明换成锁定文字", () => {
    const root = page(toggleRow({ id: "op-b", title: "活动", desc: "说明", on: false, lockedText: "升到「小车队」解锁", onTap: () => {} }));
    layout(root, 0, 0, 375, 600, m);
    expect(find(root, "op-b-sw")).toBeUndefined();
    expect(texts(root)).toContain("升到「小车队」解锁");
    expect(texts(root)).not.toContain("说明");
  });
});

describe("choiceCard", () => {
  it("整张卡可点；当前项标题带（当前）", () => {
    let n = 0;
    const root = page(choiceCard({ id: "s1", title: "就近", desc: "派最近的", active: true, onTap: () => (n += 1) }));
    layout(root, 0, 0, 375, 600, m);
    expect(texts(root)).toContain("就近（当前）");
    tap(root, "s1");
    expect(n).toBe(1);
  });
});

describe("segmented", () => {
  it("等分宽度；当前项主色；禁用项不响应；点击回调下标", () => {
    const picked: number[] = [];
    const bar = segmented({ id: "cap", options: [{ label: "关", active: false }, { label: "×1.2", active: true }, { label: "×1.5", active: false, disabled: true }], onPick: (i) => picked.push(i) });
    const root = page(bar);
    layout(root, 0, 0, 300, 600, m);
    const w = bar.children!.map((c) => c.rw!);
    expect(Math.max(...w) - Math.min(...w)).toBeLessThan(1);
    expect(find(root, "cap-1")!.style?.look).toBe("primary");
    tap(root, "cap-0");
    tap(root, "cap-2");
    expect(picked).toEqual([0]);
  });
});

describe("shopCard", () => {
  const mk = (state: "buy" | "owned" | "locked" | "poor", onBuy = () => {}) =>
    page(shopCard({ id: "heat", title: "热区预测", desc: "提前知道哪里单多", state, priceText: "¥500", lockText: "第 3 天开放", recommended: true, onBuy }));
  it("可买：价格按钮可点；钱不够：按钮禁用", () => {
    let n = 0;
    const root = mk("buy", () => (n += 1));
    layout(root, 0, 0, 375, 600, m);
    tap(root, "heat-buy");
    expect(n).toBe(1);
    const poor = mk("poor");
    layout(poor, 0, 0, 375, 600, m);
    expect(find(poor, "heat-buy")!.disabled).toBe(true);
  });
  it("已拥有 / 锁定：没有价格按钮，分别显示文字", () => {
    const owned = mk("owned");
    layout(owned, 0, 0, 375, 600, m);
    expect(find(owned, "heat-buy")).toBeUndefined();
    expect(texts(owned)).toContain("已拥有");
    const locked = mk("locked");
    layout(locked, 0, 0, 375, 600, m);
    expect(texts(locked)).toContain("第 3 天开放");
  });
});
