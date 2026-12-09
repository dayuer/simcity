import { describe, expect, it } from "vitest";
import { hitTest, layout, wrapText, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";
import { TapTracker } from "../../../platform/web/src/ui/touch";
import { TextCache, drawTree, type Ctx2, type TextRasterizer } from "../../../platform/web/src/ui/draw";

// 每个字符宽 = 字号（等宽），好算
const m: Measure = (t, size) => [...t].length * size;

describe("wrapText", () => {
  it("按宽度折行并保留换行符", () => {
    expect(wrapText("abcdef", 30, m, 10, "")).toEqual(["abc", "def"]);
    expect(wrapText("ab\ncd", 100, m, 10, "")).toEqual(["ab", "cd"]);
  });
  it("超过最大行数时末行加省略号且不超宽", () => {
    const lines = wrapText("abcdefghij", 30, m, 10, "", 2);
    expect(lines).toEqual(["abc", "de…"]);
    expect(lines.every((l) => m(l, 10, "") <= 30)).toBe(true);
  });
});

describe("layout", () => {
  it("列：固定高度 + 间距 + 内边距，fill 宽度拉满", () => {
    const root: UiNode = { dir: "col", pad: 10, gap: 5, children: [{ h: 20 }, { h: 30 }] };
    layout(root, 0, 0, 100, 200, m);
    const [a, b] = root.children!;
    expect([a!.x, a!.y, a!.rw, a!.rh]).toEqual([10, 10, 80, 20]);
    expect([b!.x, b!.y, b!.rw, b!.rh]).toEqual([10, 35, 80, 30]);
  });
  it("行：grow 平分剩余宽度", () => {
    const root: UiNode = { dir: "row", gap: 10, children: [{ w: 40, h: 10 }, { grow: 1, h: 10 }, { grow: 1, h: 10 }] };
    layout(root, 0, 0, 200, 50, m);
    const k = root.children!;
    expect(k.map((c) => c.rw)).toEqual([40, 70, 70]);
    expect(k.map((c) => c.x)).toEqual([0, 50, 130]);
  });
  it("行：w:0 + grow 的文字按分到的宽度折行，行高不按 0 宽逐字折行算", () => {
    // 招新手 / 招老手 两个按钮的写法：自然宽度记 0，剩余空间平分
    const btn = (text: string): UiNode => ({ text, w: 0, grow: 1, pad: 6, minH: 40, style: { size: 10 } });
    const root: UiNode = { dir: "col", children: [{ dir: "row", gap: 10, children: [btn("hire ¥600"), btn("senior ¥1500")] }] };
    layout(root, 0, 0, 300, 600, m);
    const row = root.children![0]!;
    expect(row.rh).toBe(40);
    expect(row.children!.map((c) => c.rw)).toEqual([145, 145]);
    expect(row.children!.map((c) => c.lines)).toEqual([["hire ¥600"], ["senior ¥1500"]]);
  });
  it("居中对齐和 between", () => {
    const c: UiNode = { dir: "col", align: "center", justify: "center", children: [{ w: 40, h: 20 }] };
    layout(c, 0, 0, 100, 100, m);
    expect([c.children![0]!.x, c.children![0]!.y]).toEqual([30, 40]);
    const b: UiNode = { dir: "row", justify: "between", children: [{ w: 10, h: 10 }, { w: 10, h: 10 }, { w: 10, h: 10 }] };
    layout(b, 0, 0, 100, 10, m);
    expect(b.children!.map((x) => x.x)).toEqual([0, 45, 90]);
  });
  it("文字节点按宽度折行，高度按行数算", () => {
    const root: UiNode = { dir: "col", children: [{ text: "abcdef", style: { size: 10 } }] };
    layout(root, 0, 0, 30, 200, m);
    const t = root.children![0]!;
    expect(t.lines).toEqual(["abc", "def"]);
    expect(t.rh).toBeCloseTo(2 * 10 * 1.35);
  });
});

describe("hitTest / TapTracker", () => {
  const mk = () => {
    const hits: string[] = [];
    const root: UiNode = {
      dir: "col",
      children: [
        { id: "a", h: 50, onTap: () => hits.push("a") },
        { id: "off", h: 50, onTap: () => hits.push("off"), disabled: true },
      ],
    };
    layout(root, 0, 0, 100, 100, m);
    return { root, hits };
  };
  it("命中最深的可点击节点，禁用的不响应", () => {
    const { root } = mk();
    expect(hitTest(root, 10, 10)?.id).toBe("a");
    expect(hitTest(root, 10, 60)).toBeNull();
    expect(hitTest(root, 200, 10)).toBeNull();
  });
  it("按下抬起在同一节点才算点击；拖动超过阈值不算", () => {
    const { root, hits } = mk();
    const t = new TapTracker(() => root);
    t.down(10, 10);
    expect(t.pressed?.id).toBe("a");
    t.up(12, 11);
    expect(hits).toEqual(["a"]);
    t.down(10, 10);
    t.move(10, 40);
    expect(t.pressed).toBeNull();
    t.up(10, 40);
    expect(hits).toEqual(["a"]);
    t.down(10, 10);
    t.up(10, 70); // 移到别处抬起
    expect(hits).toEqual(["a"]);
  });
});

describe("TextCache / drawTree", () => {
  const fake = (): { r: TextRasterizer; made: string[] } => {
    const made: string[] = [];
    return {
      made,
      r: {
        measure: m,
        raster(text, size) {
          made.push(text);
          return { canvas: { width: text.length * size, height: size }, w: text.length * size, h: size * 1.35 };
        },
      },
    };
  };
  it("同样的字只光栅化一次，超容量淘汰最久未用并通知", () => {
    const { r, made } = fake();
    const gone: unknown[] = [];
    const c = new TextCache(r, 2, (b) => gone.push(b));
    c.get("a", 10, "f", "#fff");
    c.get("a", 10, "f", "#fff");
    expect(made).toEqual(["a"]);
    c.get("b", 10, "f", "#fff");
    c.get("a", 10, "f", "#fff"); // a 变最近用过
    c.get("c", 10, "f", "#fff"); // 淘汰 b
    expect(c.size).toBe(2);
    expect(gone.length).toBe(1);
  });
  it("按钮画出投影和本体，文字用贴图画，缩放乘上去", () => {
    const calls: string[] = [];
    const ctx: Ctx2 = {
      fillStyle: "",
      globalAlpha: 1,
      fillRect: (x, y, w, h) => calls.push(`rect ${x},${y},${w},${h}`),
      drawImage: (_i, ...r) => calls.push(`img ${r.join(",")}`),
      save() {},
      restore() {},
    };
    const root: UiNode = { w: 100, h: 40, text: "ab", pad: 4, style: { look: "primary", size: 10, textAlign: "center" } };
    layout(root, 0, 0, 100, 40, m);
    const { r } = fake();
    drawTree(ctx, root, { scale: 2, texts: new TextCache(r) });
    expect(calls[0]).toBe("rect 0,8,200,72"); // 投影：y+4，高 h-4，全部 ×2
    expect(calls.some((c) => c.startsWith("img "))).toBe(true);
  });
});

describe("overlay 子节点", () => {
  const flow = (): UiNode[] => [
    { id: "a", h: 40 },
    { id: "b", h: 60 },
  ];
  const ov = (): UiNode => ({ id: "ov", overlay: true, w: 10, h: 10, dir: "col", children: [{ text: "很长很长的字", style: { size: 20 } }] });
  const byId = (n: UiNode, id: string): UiNode | undefined => (n.id === id ? n : n.children?.map((c) => byId(c, id)).find(Boolean));

  it("不占流式空间、不算 gap，铺满父矩形", () => {
    const plain: UiNode = { dir: "col", pad: 5, gap: 7, children: flow() };
    const withOv: UiNode = { dir: "col", pad: 5, gap: 7, children: [...flow(), ov()] };
    layout(plain, 10, 20, 200, 300, m);
    layout(withOv, 10, 20, 200, 300, m);
    for (const id of ["a", "b"]) {
      const p = byId(plain, id)!, w = byId(withOv, id)!;
      expect([w.x, w.y, w.rw, w.rh]).toEqual([p.x, p.y, p.rw, p.rh]);
    }
    const o = byId(withOv, "ov")!;
    expect([o.x, o.y, o.rw, o.rh]).toEqual([10, 20, 200, 300]);
  });

  it("自适应高度（natural）不含 overlay", () => {
    const mk = (extra: UiNode[]): UiNode => ({ dir: "col", children: [{ id: "box", dir: "col", gap: 7, children: [...flow(), ...extra] }, { id: "after", h: 10 }] });
    const plain = mk([]), withOv = mk([ov()]);
    layout(plain, 0, 0, 200, 500, m);
    layout(withOv, 0, 0, 200, 500, m);
    expect(byId(withOv, "box")!.rh).toBe(byId(plain, "box")!.rh);
    expect(byId(withOv, "after")!.y).toBe(byId(plain, "after")!.y);
  });

  it("滚动容器：contentH 不变，overlay 按可视矩形、不随滚动偏移", () => {
    const mk = (extra: UiNode[]): UiNode => ({ id: "sc", dir: "col", gap: 4, scroll: { y: 30 }, children: [{ h: 100 }, { h: 100 }, ...extra] });
    const plain = mk([]), withOv = mk([ov()]);
    layout(plain, 0, 50, 200, 120, m);
    layout(withOv, 0, 50, 200, 120, m);
    expect(withOv.contentH).toBe(plain.contentH);
    const o = byId(withOv, "ov")!;
    expect([o.x, o.y, o.rw, o.rh]).toEqual([0, 50, 200, 120]);
  });

  it("命中顺序：放在最后的 overlay 先命中", () => {
    let hit = "";
    const root: UiNode = { dir: "col", children: [{ id: "a", h: 100, onTap: () => (hit = "a") }, { overlay: true, onTap: () => (hit = "ov") }] };
    layout(root, 0, 0, 100, 100, m);
    hitTest(root, 5, 5)?.onTap?.();
    expect(hit).toBe("ov");
  });
});
