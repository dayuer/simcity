// 给一块画布选绘制上下文：优先 WebGL（GLContext2D），拿不到就退回原生 Canvas2D。
// 同一块画布只创建一次（main.ts 里背景和夜晚两个 NightRenderer 共用同一块画布）。

import { SpriteBatch } from "./batch";
import { GLContext2D } from "./context";
import { GLRenderer } from "./gl";

export type GfxKind = "gl" | "2d";

export interface DrawContext {
  ctx: CanvasRenderingContext2D;
  kind: GfxKind;
  /** 仅 kind 为 "gl" 时有：底层渲染器（设视口覆盖用）和同一个 GLContext2D（叠加层单独提交用）。 */
  gl?: { renderer: GLRenderer; ctx: GLContext2D };
}

/** 画布的最小形状：小游戏里 wx.createCanvas 的画布没有 dataset，测试里也可以传假的。 */
export type CanvasLike = Pick<HTMLCanvasElement, "width" | "height" | "getContext" | "addEventListener"> & {
  dataset?: DOMStringMap;
};

const made = new WeakMap<object, DrawContext>();

export function createDrawContext(cv: CanvasLike, opts: { force?: GfxKind } = {}): DrawContext {
  const hit = made.get(cv);
  if (hit) return hit;
  let out: DrawContext | null = null;
  if (opts.force !== "2d") {
    const gl = cv.getContext("webgl", {
      alpha: true,
      premultipliedAlpha: true,
      antialias: false,
      depth: false,
      stencil: false,
      preserveDrawingBuffer: false,
    }) as WebGLRenderingContext | null;
    if (gl) {
      const renderer = new GLRenderer(cv, gl);
      const ctx = new GLContext2D(new SpriteBatch(), renderer, renderer, cv);
      out = { ctx: ctx as unknown as CanvasRenderingContext2D, kind: "gl", gl: { renderer, ctx } };
    } else if (opts.force === "gl") {
      throw new Error("要求使用 WebGL，但这块画布拿不到 WebGL 上下文");
    }
  }
  if (!out) out = { ctx: cv.getContext("2d")!, kind: "2d" };
  if (cv.dataset) cv.dataset.gfx = out.kind;
  made.set(cv, out);
  return out;
}
