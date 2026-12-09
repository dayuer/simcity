import { describe, expect, it } from "vitest";
import { hitTest, layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";
import { ListScroll } from "../../../platform/web/src/ui/listScroll";
import { UiStage } from "../../../platform/web/src/ui/stage";
import { TextCache, drawTree, type Ctx2, type TextRasterizer } from "../../../platform/web/src/ui/draw";

const m: Measure = (t, s) => [...t].length * s;

const list = (y: number, onTap?: () => void): UiNode => ({
  id: "list",
  dir: "col",
  h: 100,
  gap: 10,
  scroll: { y },
  children: [
    { h: 60 },
    { h: 60, onTap },
    { h: 60 },
  ],
});

describe("滚动容器布局", () => {
  it("内容高度 = 子节点高度和 + 间距，容器高度不变", () => {
    const n = list(0);
    layout(n, 0, 0, 200, 100, m);
    expect(n.contentH).toBe(60 * 3 + 10 * 2);
    expect(n.rh).toBe(100);
    expect(n.children!.map((c) => c.y)).toEqual([0, 70, 140]);
  });
  it("scroll.y 把子节点整体上移，并夹在 [0, contentH - 容器高]", () => {
    const n = list(50);
    layout(n, 0, 0, 200, 100, m);
    expect(n.children!.map((c) => c.y)).toEqual([-50, 20, 90]);
    const over = list(999);
    layout(over, 0, 0, 200, 100, m);
    expect(over.children![0]!.y).toBe(-(200 - 100)); // 最多滚到 contentH - 100
    const neg = list(-30);
    layout(neg, 0, 0, 200, 100, m);
    expect(neg.children![0]!.y).toBe(0);
  });
  it("内容比容器矮时不滚动", () => {
    const n: UiNode = { dir: "col", h: 300, scroll: { y: 40 }, children: [{ h: 50 }] };
    layout(n, 0, 0, 100, 300, m);
    expect(n.children![0]!.y).toBe(0);
  });
  it("滚出容器上沿的项点不到：它在布局里压在上方节点的区域，但不能抢走点击", () => {
    let hits = 0;
    const n = list(70, () => (hits += 1));
    n.children![0]!.onTap = () => (hits += 1); // 第一项可点击，滚了 70 后在容器外 y=-20..40
    const top: UiNode = { dir: "col", children: [{ id: "above", h: 50, onTap: () => {} }, n] };
    layout(top, 0, 0, 200, 200, m);
    expect(n.children![0]!.y).toBe(-20); // 确认它确实压在上方节点的区域里
    expect(hitTest(top, 10, 10)?.id).toBe("above");
    expect(hits).toBe(0);
  });
});

describe("ListScroll", () => {
  it("拖动内容跟手：手指往上拖（dy<0）→ 偏移变大，夹在 [0, max]", () => {
    const s = new ListScroll();
    s.setContent(300, 100); // 最多滚 200
    s.down();
    s.drag(-60, 100);
    expect(s.y).toBe(60);
    s.drag(-500, 116);
    expect(s.y).toBe(200);
    s.drag(500, 132);
    expect(s.y).toBe(0);
  });
  it("松手有惯性，越过边界硬停；内容变矮时偏移被夹回", () => {
    const s = new ListScroll();
    s.setContent(1000, 100);
    s.down();
    s.drag(-30, 100);
    s.drag(-30, 116);
    s.up(120);
    const y0 = s.y;
    s.step(16);
    expect(s.y).toBeGreaterThan(y0);
    for (let i = 0; i < 200; i++) s.step(16);
    expect(s.y).toBeLessThanOrEqual(900);
    s.setContent(150, 100);
    expect(s.y).toBeLessThanOrEqual(50);
  });
});

function mkStage() {
  const ctx: Ctx2 = { fillStyle: "", globalAlpha: 1, fillRect() {}, drawImage() {}, save() {}, restore() {} };
  const rasterizer: TextRasterizer = { measure: m, raster: (t, s) => ({ canvas: { width: 1, height: 1 }, w: t.length * s, h: s }) };
  return new UiStage({ ctx, rasterizer, w: 200, h: 200, scale: 1, begin() {}, end() {} });
}
const tree = (stage: UiStage): UiNode => ({
  dir: "col",
  children: [
    { id: "list", dir: "col", h: 100, scroll: { y: stage.scrollY("list") }, children: [{ h: 80 }, { h: 80 }, { h: 80 }] },
  ],
});

describe("UiStage 滚动", () => {
  it("在列表上拖动会滚动列表，且不触发点击；重建树后位置保留", () => {
    const stage = mkStage();
    let taps = 0;
    const build = (): UiNode => {
      const t = tree(stage);
      t.children![0]!.children![0]!.onTap = () => (taps += 1);
      return t;
    };
    stage.setRoot(build());
    stage.down(50, 50, 0);
    stage.move(50, 20, 16);
    stage.up(50, 20, 32);
    expect(taps).toBe(0);
    expect(stage.scrollY("list")).toBe(30);
    stage.setRoot(build()); // 状态变化，重建
    expect(stage.scrollY("list")).toBe(30);
  });
  it("tick 推进惯性并返回是否需要重画", () => {
    const stage = mkStage();
    stage.setRoot(tree(stage));
    stage.render();
    stage.down(50, 80, 0);
    stage.move(50, 50, 16);
    stage.move(50, 20, 32);
    stage.up(50, 20, 36);
    const before = stage.scrollY("list");
    expect(stage.tick(16)).toBe(true);
    expect(stage.scrollY("list")).toBeGreaterThan(before);
  });
});

describe("z 叠放顺序", () => {
  it("互相重叠的兄弟：z 大的后画、先命中，不管它在数组里的位置", () => {
    const hits: string[] = [];
    // 两个节点布局上完全重叠（都是 overlay，铺满父节点）；z 大的排在数组前面
    const hi: UiNode = { id: "hi", overlay: true, z: 2, style: { fill: "#hi" }, onTap: () => hits.push("hi") };
    const lo: UiNode = { id: "lo", overlay: true, z: 1, style: { fill: "#lo" }, onTap: () => hits.push("lo") };
    const root: UiNode = { dir: "col", children: [hi, lo] };
    layout(root, 0, 0, 100, 100, m);
    expect(hitTest(root, 50, 50)?.id).toBe("hi");
    expect(root.children!.map((c) => c.id)).toEqual(["hi", "lo"]); // 原数组顺序没被改

    const fills: string[] = [];
    const ctx: Ctx2 = {
      fillStyle: "",
      globalAlpha: 1,
      fillRect() {
        fills.push(String(this.fillStyle));
      },
      drawImage() {},
      save() {},
      restore() {},
    };
    const r: TextRasterizer = { measure: m, raster: () => ({ canvas: { width: 1, height: 1 }, w: 1, h: 1 }) };
    drawTree(ctx, root, { scale: 1, texts: new TextCache(r) });
    expect(fills).toEqual(["#lo", "#hi"]);
  });
  it("z 相同时保持原有顺序（后画的先命中）", () => {
    const a: UiNode = { id: "a", overlay: true, onTap: () => {} };
    const b: UiNode = { id: "b", overlay: true, onTap: () => {} };
    const root: UiNode = { dir: "col", children: [a, b] };
    layout(root, 0, 0, 100, 100, m);
    expect(hitTest(root, 5, 5)?.id).toBe("b");
  });
});

describe("滚动容器的自然高度", () => {
  const build = (h?: "fill"): UiNode => ({
    dir: "col",
    children: [
      { id: "top", h: 60 },
      {
        id: "list",
        dir: "col",
        ...(h ? { h } : { grow: 1 }),
        scroll: { y: 0 },
        children: Array.from({ length: 20 }, () => ({ h: 50 })),
      },
      { id: "tabs", h: 56 },
    ],
  });
  for (const [name, h] of [["grow:1", undefined], ['h:"fill"', "fill" as const]] as const) {
    it(`${name}：不随内容撑高，页签栏留在屏幕内`, () => {
      const root = build(h);
      layout(root, 0, 0, 100, 400, m);
      const [, lst, tabs] = root.children!;
      expect(lst!.rh).toBe(400 - 60 - 56);
      expect(tabs!.y).toBe(344);
      expect(lst!.contentH).toBe(1000);
    });
  }
});

describe("overlay 总在 z 兄弟之上", () => {
  const recordFills = (root: UiNode): string[] => {
    const fills: string[] = [];
    const ctx: Ctx2 = {
      fillStyle: "",
      globalAlpha: 1,
      fillRect() {
        fills.push(String(this.fillStyle));
      },
      drawImage() {},
      save() {},
      restore() {},
    };
    const r: TextRasterizer = { measure: m, raster: () => ({ canvas: { width: 1, height: 1 }, w: 1, h: 1 }) };
    drawTree(ctx, root, { scale: 1, texts: new TextCache(r) });
    return fills;
  };
  it("z:1 的普通块和缺省 z 的 overlay 重叠：overlay 先命中、后画", () => {
    const block: UiNode = { id: "block", h: "fill", z: 1, style: { fill: "#block" }, onTap: () => {} };
    const ov: UiNode = { id: "ov", overlay: true, style: { fill: "#ov" }, onTap: () => {} };
    const root: UiNode = { dir: "col", children: [block, ov] };
    layout(root, 0, 0, 100, 100, m);
    expect(hitTest(root, 50, 50)?.id).toBe("ov");
    expect(recordFills(root)).toEqual(["#block", "#ov"]);
  });
  it("overlay 之间仍按各自 z，再按数组顺序", () => {
    const a: UiNode = { id: "a", overlay: true, z: 1, style: { fill: "#a" }, onTap: () => {} };
    const b: UiNode = { id: "b", overlay: true, style: { fill: "#b" }, onTap: () => {} };
    const c: UiNode = { id: "c", overlay: true, style: { fill: "#c" }, onTap: () => {} };
    const root: UiNode = { dir: "col", children: [a, b, c] };
    layout(root, 0, 0, 100, 100, m);
    expect(recordFills(root)).toEqual(["#b", "#c", "#a"]);
    expect(hitTest(root, 5, 5)?.id).toBe("a");
  });
});

describe("UiStage.resetScroll", () => {
  it("把某个滚动容器复位到顶部，下次重建树用 0", () => {
    const stage = mkStage();
    stage.setRoot(tree(stage));
    stage.down(50, 80, 0);
    stage.move(50, 40, 16);
    stage.up(50, 40, 20);
    expect(stage.scrollY("list")).toBeGreaterThan(0);
    stage.resetScroll("list");
    expect(stage.scrollY("list")).toBe(0);
  });
});

describe("grow 节点从 0 起算", () => {
  it("行里「长文字 grow:1 + 固定宽按钮」：按钮留在父节点内，文字拿剩余宽度", () => {
    const row: UiNode = {
      dir: "row",
      gap: 10,
      pad: 12,
      children: [
        { id: "txt", text: "很长很长很长很长很长很长很长很长很长很长很长很长很长很长很长很长很长很长", grow: 1, style: { size: 14 } },
        { id: "sw", w: 60, h: 40 },
      ],
    };
    const root: UiNode = { dir: "col", children: [row] };
    layout(root, 0, 0, 375, 300, m);
    const sw = row.children![1]!;
    expect(sw.x! + sw.rw!).toBeLessThanOrEqual(375 - 12 + 0.01);
    const txt = row.children![0]!;
    expect(txt.rw).toBeCloseTo(375 - 24 - 60 - 10, 3);
    expect(txt.lines!.length).toBeGreaterThan(1); // 折行了，而不是撑出去
    // 行高要按折行后的行数算，文字不能画出面板
    expect(row.rh!).toBeGreaterThanOrEqual(txt.lines!.length * 14 * 1.35 + 24 - 0.01);
    expect(txt.y! + txt.rh!).toBeLessThanOrEqual(row.y! + row.rh!);
  });
});

describe("行高按 grow 子节点折行后的行数算", () => {
  it("整行宽度下一行能放下、扣掉按钮后要折成两行的文字：行高含两行，文字不画出面板", () => {
    const row: UiNode = {
      dir: "row",
      gap: 10,
      pad: 12,
      children: [
        { id: "t2", text: "a".repeat(21), grow: 1, style: { size: 14 } }, // 本文件的量宽是每字 = 字号：21 字 = 294，整行（351）放得下，扣掉 60 + 10 后（281）放不下
        { w: 60, h: 10 }, // 比文字矮：行高只能由折行后的文字撑起来
      ],
    };
    const root: UiNode = { dir: "col", children: [row] };
    layout(root, 0, 0, 375, 300, m);
    const txt = row.children![0]!;
    expect(txt.lines!.length).toBe(2);
    expect(row.rh!).toBeGreaterThanOrEqual(2 * 14 * 1.35 + 24 - 0.01);
    expect(txt.y! + txt.rh!).toBeLessThanOrEqual(row.y! + row.rh!);
  });
});

describe("带 look 的容器给底部投影留 4 像素", () => {
  it("面板的自然高度 = 内容 + 内边距 + 4；内容不压到投影上", () => {
    const panel: UiNode = { dir: "col", pad: 12, style: { look: "panel" }, children: [{ id: "c", h: 30 }] };
    const root: UiNode = { dir: "col", children: [panel] };
    layout(root, 0, 0, 375, 300, m);
    expect(panel.rh).toBe(30 + 24 + 4);
    const c = panel.children![0]!;
    expect(c.y! + c.rh! + 12 + 4).toBeLessThanOrEqual(panel.y! + panel.rh! + 0.01);
  });
});
