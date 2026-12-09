import { describe, expect, it } from "vitest";
import { UiStage } from "../../../platform/web/src/ui/stage";
import type { Ctx2, TextRasterizer } from "../../../platform/web/src/ui/draw";
import type { UiNode } from "../../../platform/web/src/ui/layout";

function mk() {
  const log: string[] = [];
  const ctx: Ctx2 = { fillStyle: "", globalAlpha: 1, fillRect: () => {}, drawImage: () => {}, save() {}, restore() {} };
  const rasterizer: TextRasterizer = {
    measure: (t, s) => [...t].length * s,
    raster: (t, s) => ({ canvas: { width: 1, height: 1 }, w: t.length * s, h: s }),
  };
  const stage = new UiStage({ ctx, rasterizer, w: 100, h: 100, scale: 1, begin: () => log.push("begin"), end: () => log.push("end") });
  return { stage, log };
}

describe("UiStage", () => {
  it("没变化不重画；换树、触摸后才画", () => {
    const { stage, log } = mk();
    let n = 0;
    const root: UiNode = { dir: "col", children: [{ id: "b", h: 50, text: "x", onTap: () => (n += 1), style: { look: "primary" } }] };
    expect(stage.render()).toBe(false);
    stage.setRoot(root);
    expect(stage.render()).toBe(true);
    expect(stage.render()).toBe(false);
    expect(log).toEqual(["begin", "end"]);
    stage.down(10, 10);
    expect(stage.render()).toBe(true); // 按下效果
    stage.up(10, 10);
    expect(n).toBe(1);
    expect(stage.render()).toBe(true);
  });
  it("拖开后按下效果消失，不触发点击", () => {
    const { stage } = mk();
    let n = 0;
    stage.setRoot({ dir: "col", children: [{ h: 50, text: "x", onTap: () => (n += 1) }] });
    stage.render();
    stage.down(10, 10);
    stage.render();
    stage.move(10, 60);
    expect(stage.render()).toBe(true);
    stage.up(10, 60);
    expect(n).toBe(0);
  });
  it("hits：可点击的节点命中，空白处不命中（夜里空白处要让给地图）", () => {
    const { stage } = mk();
    stage.setRoot({ dir: "col", children: [{ h: 30, text: "x", onTap: () => {} }, { h: 40 }] });
    expect(stage.hits(10, 10)).toBe(true);
    expect(stage.hits(10, 60)).toBe(false);
  });
  it("redraw：没变化也画一遍（底下的地图每帧重画整屏时用）", () => {
    const { stage, log } = mk();
    stage.setRoot({ dir: "col", children: [{ h: 30, text: "x" }] });
    expect(stage.render()).toBe(true);
    expect(stage.render()).toBe(false);
    expect(stage.redraw()).toBe(true);
    expect(stage.redraw()).toBe(true);
    expect(log.filter((l) => l === "begin")).toHaveLength(3);
  });
});
