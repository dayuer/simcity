import { describe, expect, it } from "vitest";
import { drawTree, TextCache, type Ctx2 } from "../../../platform/web/src/ui/draw";
import { canvasRasterizer } from "../../../platform/web/src/ui/text";
import { byZ, layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;

/** 一个长滚动页：100 行带文字的卡片，可视区只有 200 高。 */
function longPage(): UiNode {
  const rows: UiNode[] = Array.from({ length: 100 }, (_, i) => ({ id: `r${i}`, h: 40, text: `第 ${i} 行`, style: { look: "panel" as const } }));
  return { id: "root", dir: "col", w: "fill", h: 200, children: [{ id: "scroll", dir: "col", grow: 1, scroll: { y: 0 }, children: rows }] };
}

function run(viewH: number | undefined, scrollY = 0) {
  const root = longPage();
  root.children![0]!.scroll!.y = scrollY;
  layout(root, 0, 0, 300, 200, m);
  const calls = { rect: 0, img: 0 };
  const ctx: Ctx2 = { fillStyle: "", globalAlpha: 1, fillRect: () => void calls.rect++, drawImage: () => void calls.img++, save() {}, restore() {} };
  const texts = new TextCache({ measure: m, raster: (t, s) => ({ canvas: { width: 1, height: 1 }, w: t.length * s, h: s }) });
  drawTree(ctx, root, { scale: 1, texts, viewH });
  return { calls, root };
}

describe("drawTree 跳过屏幕外的节点", () => {
  it("长页面只画屏幕里的行：调用量和页面总长无关", () => {
    const all = run(undefined);
    const culled = run(200);
    expect(all.calls.img).toBe(100); // 不剔除：100 行文字都画
    expect(culled.calls.img).toBeLessThan(10); // 剔除：200 高的可视区里只有几行
    expect(culled.calls.img).toBeGreaterThan(0);
    expect(culled.calls.rect).toBeLessThan(all.calls.rect / 5);
  });
  it("滚动之后画的是新进入屏幕的行，不是开头那几行", () => {
    const { root, calls } = run(200, 2000);
    expect(calls.img).toBeGreaterThan(0);
    const scroll = root.children![0]!;
    const visible = scroll.children!.filter((n) => n.y! + n.rh! >= 0 && n.y! <= 200).map((n) => n.id);
    expect(["r49", "r50"]).toContain(visible[0]); // 2000 / 40 = 第 50 行；第 49 行刚好贴着上边缘
    expect(visible).not.toContain("r0");
    expect(visible.length).toBeLessThan(10);
  });
});

describe("byZ 不必要时不复制不排序", () => {
  it("没有 z / overlay 的子节点原样返回；有 z 的才排序", () => {
    const kids: UiNode[] = [{ id: "a" }, { id: "b" }];
    expect(byZ(kids)).toBe(kids);
    const withZ: UiNode[] = [{ id: "a", z: 1 }, { id: "b" }];
    expect(byZ(withZ).map((n) => n.id)).toEqual(["b", "a"]);
    expect(withZ.map((n) => n.id)).toEqual(["a", "b"]); // 不动原数组
  });
});

describe("量宽缓存", () => {
  it("同一段文字（同字号字体）只真正量一次；换字号才重新量", () => {
    let measured = 0;
    const cv = {
      width: 0,
      height: 0,
      getContext: () => ({ font: "", textBaseline: "", fillStyle: "", measureText: (t: string) => (measured++, { width: t.length * 10 }), fillText() {} }),
    };
    const r = canvasRasterizer(() => cv as never, 1);
    for (let i = 0; i < 50; i++) r.measure("今晚小结", 14, "x");
    expect(measured).toBe(1);
    r.measure("今晚小结", 16, "x");
    expect(measured).toBe(2);
  });
});
