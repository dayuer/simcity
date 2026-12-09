import { describe, expect, it } from "vitest";
import { morningScreen } from "../../../games/daijia/web/screens/morning";
import type { CardView } from "../../../games/daijia/web/core/day/morningView";
import { hitTest, layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const W = 375;
const H = 667;
const find = (n: UiNode, id: string): UiNode | undefined =>
  n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean);
const texts = (n: UiNode, out: string[] = []): string[] => {
  if (n.text) out.push(n.text);
  n.children?.forEach((c) => texts(c, out));
  return out;
};
const base: CardView = { kind: "card", sub: "早上 10:00 · 经营决策", title: "开张了", text: "老板，今天开业。", options: ["好", "算了"], buffs: null, metrics: null, goalBox: null, lesson: null, opBox: null };

function build(v: CardView, picks: { pick: number[]; buff: number[] }) {
  const root = morningScreen(v, { top: 40, scrollY: 0, onPick: (i) => picks.pick.push(i), onBuff: (i) => picks.buff.push(i) });
  layout(root, 0, 0, W, H, m);
  return root;
}
const tap = (root: UiNode, id: string) => {
  const n = find(root, id)!;
  hitTest(root, n.x! + 3, n.y! + 3)?.onTap?.();
};

describe("morningScreen", () => {
  it("晨间卡：标题、正文、两个选项，点第二个回调 1；选项在屏幕内", () => {
    const picks = { pick: [] as number[], buff: [] as number[] };
    const root = build(base, picks);
    expect(texts(root)).toEqual(expect.arrayContaining(["开张了", "老板，今天开业。", "好", "算了"]));
    const b = find(root, "opt-1")!;
    expect(b.y! + b.rh! <= H && b.x! >= 0 && b.x! + b.rw! <= W).toBe(true);
    tap(root, "opt-1");
    expect(picks.pick).toEqual([1]);
  });
  it("第一个选项是主色按钮，其余是次色", () => {
    const root = build(base, { pick: [], buff: [] });
    expect(find(root, "opt-0")!.style?.look).toBe("primary");
    expect(find(root, "opt-1")!.style?.look).toBe("secondary");
  });
  it("复盘：指标行显示名称、数值和上一章对比", () => {
    const v: CardView = { ...base, kind: "review", title: "阶段复盘", text: "", options: ["领奖励，晋升下一阶段"], metrics: [{ key: "keep", n: "留存", v: "62%", d: "回头客比例", prev: "55%" }], lesson: "留住人比拉新人便宜。" };
    const root = build(v, { pick: [], buff: [] });
    const all = texts(root).join("|");
    expect(all).toContain("留存");
    expect(all).toContain("62%");
    expect(all).toContain("55%");
    expect(all).toContain("留住人比拉新人便宜。");
  });
  it("BUFF 三选一：三张卡，点第三张回调 2，显示已有层数", () => {
    const picks = { pick: [] as number[], buff: [] as number[] };
    const v: CardView = { ...base, kind: "buff", title: "选一样看家本事", text: "永久生效。", options: null, buffs: [{ k: "a", n: "甲", d: "加单", layers: 0 }, { k: "b", n: "乙", d: "省钱", layers: 2 }, { k: "c", n: "丙", d: "抗投诉", layers: 1 }] };
    const root = build(v, picks);
    expect(find(root, "buff-0")).toBeDefined();
    expect(texts(root)).toEqual(expect.arrayContaining(["已有 2 层", "新"]));
    tap(root, "buff-2");
    expect(picks.buff).toEqual([2]);
  });
  it("内容很长时可滚动，选项按钮始终在屏幕内", () => {
    const v: CardView = { ...base, text: "很长的一段话。".repeat(200) };
    const root = build(v, { pick: [], buff: [] });
    const sc = find(root, "morning-scroll")!;
    expect(sc.scroll).toBeDefined();
    expect(sc.contentH!).toBeGreaterThan(sc.rh!);
    const b = find(root, "opt-0")!;
    expect(b.y! + b.rh!).toBeLessThanOrEqual(H);
  });
});
