// 屏幕画布：WebGL / Canvas2D 绘制上下文、纯文字提示页，以及画布 UI 舞台（首页和剧本的界面都跑在它上面）。

import { getPlatform } from "../../web/src/platform";
import { createDrawContext, type CanvasLike, type DrawContext } from "../../web/src/gfx";
import { UiStage } from "../../web/src/ui/stage";
import { canvasRasterizer } from "../../web/src/ui/text";
import { dueFrame, log, type ScreenCanvas, type WxRuntime } from "./wxEnv";

declare const wx: WxRuntime;

export interface Gfx {
  mapCv: CanvasLike & { dataset: DOMStringMap };
  dc: DrawContext | null;
  showText(lines: string[]): void;
}

export function makeGfx(screen: ScreenCanvas, devW: number, devH: number, dpr: number): Gfx {
  const platform = getPlatform();
  const mapCv = {
    width: 0,
    height: 0,
    dataset: {} as DOMStringMap,
    getContext: (t: string, o?: any) => screen.getContext(t, o),
    addEventListener: (...a: any[]) => (screen.addEventListener as any)?.(...a),
  } as never as Gfx["mapCv"];

  let dc: DrawContext | null = null;
  try {
    dc = createDrawContext(mapCv, { force: "gl" });
  } catch (e) {
    log("拿不到 WebGL，退回 Canvas2D：", (e as Error).message);
  }

  const text = platform.createCanvas();
  const tctx = text.getContext("2d") as CanvasRenderingContext2D;
  const paintText = (lines: string[]) => {
    text.width = devW;
    text.height = devH;
    tctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    tctx.fillStyle = "#0b0f14";
    tctx.fillRect(0, 0, devW / dpr, devH / dpr);
    tctx.fillStyle = "#c9d4df";
    tctx.font = "16px sans-serif";
    tctx.textBaseline = "top";
    lines.forEach((l, i) => tctx.fillText(l, 24, devH / dpr / 3 + i * 24));
  };

  return {
    mapCv,
    dc,
    showText(lines) {
      paintText(lines);
      if (dc?.gl) {
        const { renderer: glr, ctx: g } = dc.gl;
        mapCv.width = devW;
        mapCv.height = devH;
        glr.view = null;
        g.setTransform(1, 0, 0, 1, 0, 0);
        g.globalAlpha = 1;
        g.globalCompositeOperation = "source-over";
        g.clearRect(0, 0, devW, devH);
        glr.refresh(text);
        g.drawImage(text, 0, 0, devW, devH);
        g.flush();
      } else {
        const sc = screen.getContext("2d") as CanvasRenderingContext2D | null;
        sc?.drawImage(text as unknown as CanvasImageSource, 0, 0);
      }
    },
  };
}

export interface TouchRouter {
  down(x: number, y: number): void;
  move(x: number, y: number): void;
  up(x: number, y: number): void;
  cancel(): void;
}

/** 宿主画布 UI 舞台：负责白天界面重绘、白天城市背景叠加与夜晚触摸路由切换。 */
export function runUi(
  gfx: Gfx,
  screen: ScreenCanvas,
  devW: number,
  devH: number,
  dpr: number,
  w: number,
  h: number,
) {
  const platform = getPlatform();
  const sc2d = gfx.dc?.gl ? null : (screen.getContext("2d") as CanvasRenderingContext2D);
  const gl = gfx.dc?.gl ?? null;
  let savedW = 0;
  let savedH = 0;
  const ctx = (gl ? gl.ctx : sc2d) as never;

  const stage = new UiStage({
    ctx,
    rasterizer: canvasRasterizer(() => platform.createCanvas() as never, dpr),
    w,
    h,
    scale: dpr,
    begin() {
      if (gl) {
        savedW = gfx.mapCv.width;
        savedH = gfx.mapCv.height;
        gfx.mapCv.width = devW;
        gfx.mapCv.height = devH;
        gl.renderer.view = null;
        gl.ctx.setTransform(1, 0, 0, 1, 0, 0);
        gl.ctx.globalAlpha = 1;
        gl.ctx.globalCompositeOperation = "source-over";
        if (!night && !backdrop) gl.ctx.clearRect(0, 0, devW, devH);
      }
    },
    end() {
      gl?.ctx.flush();
      if (gl) {
        gfx.mapCv.width = savedW;
        gfx.mapCv.height = savedH;
      }
    },
    release: (b) => gl?.renderer.release(b.canvas),
  });

  let active = true;
  let night = false;
  let backdrop: ((now: number) => void) | null = null;
  let lastBackdropAt = 0;
  let router: TouchRouter | null = null;
  let dayRouter: TouchRouter | null = null;

  wx.onTouchStart((e) => {
    const t = e.touches[0];
    if (!active || !t) return;
    const r = night ? router : dayRouter;
    if (r) r.down(t.clientX, t.clientY);
    else stage.down(t.clientX, t.clientY, platform.now());
  });
  wx.onTouchMove((e) => {
    const t = e.touches[0];
    if (!active || !t) return;
    const r = night ? router : dayRouter;
    if (r) r.move(t.clientX, t.clientY);
    else stage.move(t.clientX, t.clientY, platform.now());
  });
  wx.onTouchEnd((e) => {
    const t = e.changedTouches[0];
    if (!active || !t) return;
    const r = night ? router : dayRouter;
    if (r) r.up(t.clientX, t.clientY);
    else stage.up(t.clientX, t.clientY, platform.now());
  });
  wx.onTouchCancel(() => {
    if (!active) return;
    const r = night ? router : dayRouter;
    if (r) r.cancel();
    else stage.cancel();
  });

  let frameHook: ((now: number) => void) | null = null;
  let last = platform.now();
  const loop = () => {
    if (!active) return;
    const now = platform.now();
    if (!night) {
      stage.tick(Math.min(100, now - last));
      frameHook?.(now);
      if (backdrop) {
        if (dueFrame(now, lastBackdropAt)) {
          lastBackdropAt = now;
          backdrop(now);
          stage.redraw();
        }
      } else {
        stage.render();
      }
    }
    last = now;
    platform.requestFrame(loop);
  };
  platform.requestFrame(loop);

  return {
    stage,
    stop: () => void (active = false),
    onFrame: (f: (now: number) => void) => void (frameHook = f),
    setBackdrop: (f: ((now: number) => void) | null) => void (backdrop = f),
    setDayRouter: (r: TouchRouter | null) => void (dayRouter = r),
    setNight: (on: boolean, r: TouchRouter | null) => {
      night = on;
      router = on ? r : null;
      last = platform.now();
    },
  };
}
