// 真 WebGL 下比对「整图」和「分块拼装」（由 tiles-parity.mjs 打包后在 Chrome 里跑）。
// 做法和小游戏入口一致：地图画布是替身（宽高 = 地图像素），GLRenderer.view 把它平移缩放进屏幕画布；
// 整图一次 drawImage，分块用 TiledCity 逐块 drawImage，读回屏幕像素逐像素比。
import { SpriteBatch } from "../../web/src/gfx/batch";
import { GLContext2D } from "../../web/src/gfx/context";
import { GLRenderer } from "../../web/src/gfx/gl";
import { TiledCity, PX_PER_TILE, type LayerName } from "../../web/src/gfx/tiles";

const MW = 30;
const MH = 40;
const HD = 4;
const TS = 8;

function noise(w: number, h: number, seed: number, alpha: boolean, uniform = false): HTMLCanvasElement {
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  const g = c.getContext("2d")!;
  const img = g.createImageData(w, h);
  let s = seed >>> 0;
  for (let i = 0; i < w * h; i++) {
    s = uniform ? 0x7a3c5e91 : (Math.imul(s, 1664525) + 1013904223) >>> 0;
    img.data[i * 4] = s >>> 24;
    img.data[i * 4 + 1] = (s >>> 16) & 255;
    img.data[i * 4 + 2] = (s >>> 8) & 255;
    img.data[i * 4 + 3] = alpha ? 40 + (s & 127) : 255;
  }
  g.putImageData(img, 0, 0);
  return c;
}

function makeGl(sw: number, sh: number) {
  const screen = document.createElement("canvas");
  screen.width = sw;
  screen.height = sh;
  const gl = screen.getContext("webgl", { alpha: true, premultipliedAlpha: true, antialias: false, depth: false, stencil: false, preserveDrawingBuffer: true })!;
  const renderer = new GLRenderer(screen, gl);
  const mapCv = { width: 0, height: 0, dataset: {} as DOMStringMap };
  const ctx = new GLContext2D(new SpriteBatch(), renderer, renderer, mapCv);
  return { gl, renderer, ctx, mapCv };
}

function pixels(gl: WebGLRenderingContext, sw: number, sh: number): Uint8Array {
  const out = new Uint8Array(sw * sh * 4);
  gl.readPixels(0, 0, sw, sh, gl.RGBA, gl.UNSIGNED_BYTE, out);
  return out;
}

(window as unknown as { __run: (cfg: object) => object }).__run = (cfg: any) => {
  const { margin, scale, positions, sw, sh, uniform } = cfg as { margin: number; scale: number; positions: [number, number][]; sw: number; sh: number; uniform: boolean };
  const mapW = (MW * TS + 2 * margin * TS) * HD;
  const mapH = (MH * TS + 2 * margin * TS) * HD;
  const layers: Record<LayerName, HTMLCanvasElement> = {
    base: noise(mapW, mapH, 11, false, uniform),
    lit: noise(mapW, mapH, 22, true, uniform),
    glowC: noise(mapW, mapH, 33, true, uniform),
  };
  const A = makeGl(sw, sh);
  const B = makeGl(sw, sh);
  const tiled = new TiledCity({ margin, mw: MW, mh: MH, sources: layers, makeCanvas: () => document.createElement("canvas"), release: (c) => B.renderer.release(c) });
  const wb = { x: -margin * TS, y: -margin * TS, w: MW * TS + 2 * margin * TS, h: MH * TS + 2 * margin * TS };
  const res: { pos: [number, number]; diff: number; maxDelta: number; blocks: number; samples: string[] }[] = [];
  for (const [vx, vy] of positions) {
    const view = { x: Math.round(vx), y: Math.round(vy), w: mapW * scale, h: mapH * scale };
    for (const X of [A, B]) {
      X.mapCv.width = mapW;
      X.mapCv.height = mapH;
      X.renderer.view = view;
      X.ctx.setTransform(1, 0, 0, 1, 0, 0);
      X.ctx.clearRect(0, 0, mapW, mapH);
      X.ctx.setTransform(HD, 0, 0, HD, -wb.x * HD, -wb.y * HD);
    }
    // 整图：三层，和 frame.ts 一样 base 普通混合，lit 普通，glowC 叠加
    for (const name of ["base", "lit", "glowC"] as const) {
      A.ctx.globalCompositeOperation = name === "glowC" ? "lighter" : "source-over";
      A.ctx.globalAlpha = name === "base" ? 1 : 0.8;
      A.ctx.drawImage(layers[name], wb.x, wb.y, wb.w, wb.h);
    }
    A.ctx.flush();
    // 分块
    const vis = { x0: -view.x / scale / PX_PER_TILE - margin - 0.25, y0: -view.y / scale / PX_PER_TILE - margin - 0.25, x1: (sw - view.x) / scale / PX_PER_TILE - margin + 0.25, y1: (sh - view.y) / scale / PX_PER_TILE - margin + 0.25 };
    let nb = 0;
    for (const name of ["base", "lit", "glowC"] as const) {
      B.ctx.globalCompositeOperation = name === "glowC" ? "lighter" : "source-over";
      B.ctx.globalAlpha = name === "base" ? 1 : 0.8;
      const list = name === "base" ? tiled.beginFrame(vis) : tiled.visibleBlocks(vis);
      nb = list.length;
      for (const b of list) {
        const img = tiled.canvasOf(b, name) as HTMLCanvasElement;
        B.ctx.drawImage(img, b.rect.x0 * TS, b.rect.y0 * TS, (b.rect.x1 - b.rect.x0) * TS, (b.rect.y1 - b.rect.y0) * TS);
      }
    }
    B.ctx.flush();
    const pa = pixels(A.gl, sw, sh);
    const pb = pixels(B.gl, sw, sh);
    let diff = 0;
    let maxDelta = 0;
    const samples: string[] = [];
    for (let i = 0; i < pa.length; i++) {
      const d = Math.abs(pa[i]! - pb[i]!);
      if (d) {
        if (samples.length < 6 && i % 4 === 0) samples.push(`(${(i / 4) % sw},${sh - 1 - Math.floor(i / 4 / sw)}) ${pa[i]}/${pb[i]}`);
        diff++;
        if (d > maxDelta) maxDelta = d;
      }
    }
    res.push({ pos: [vx, vy], diff, maxDelta, blocks: nb, samples });
  }
  return { res, resident: tiled.stats().resident };
};
