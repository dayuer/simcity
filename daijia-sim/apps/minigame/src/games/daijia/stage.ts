// 渲染管线、视口布局、跨季底图重烘、地图触摸手势与 Canvas UI 舞台宿主。

import { MH, MW, TS, type CityData } from "../../../../web/src/city/city";
import { HD, buildCityHD } from "../../../../web/src/city/cityHD";
import type { Snapshot } from "../../../../web/src/games/daijia/core/api/gen";
import { getPlatform } from "../../../../web/src/platform";
import { createDrawContext, type CanvasLike, type DrawContext } from "../../../../web/src/gfx";
import { TiledCity } from "../../../../web/src/gfx/tiles";
import { EdgeHintLayer } from "../../../../web/src/games/daijia/render/edgeHintDraw";
import { EDGE_HINT_TAP_SLOP_CSS, scrollTargetX, type BlockBox } from "../../../../web/src/games/daijia/render/edgeHints";
import { NightRenderer } from "../../../../web/src/games/daijia/render/frame";
import { EDGE_MARGIN_TILES, MAX_MARGIN_TILES, bigBlockPitchTiles, computeMapFit, nearestBigColumnCenterX, verticalView, type MapFit, type MapFitInput } from "../../../../web/src/city/mapFit";
import type { HScroll } from "../../../../web/src/ui/scroll";
import { Perf, StatsHud } from "../../perf";
import type { Gfx } from "../../screen";
import type { TimedDriver } from "./timedDriver";
import { LONG_PRESS_MS, dueFrame, log, type ScreenCanvas, type WxRuntime } from "../../wxEnv";
import { DAY_HOME_ZOOM, MAP_ZOOM_OUT } from "./sim";

declare const wx: WxRuntime;

export interface Layout extends MapFit {
  input: MapFitInput;
  devW: number;
  devH: number;
  dpr: number;
}

export function computeLayout(
  info: ReturnType<WxRuntime["getSystemInfoSync"]>,
  dpr: number,
  blocks: CityData["blocks"],
): Layout {
  const devW = Math.round(info.windowWidth * dpr);
  const devH = Math.round(info.windowHeight * dpr);
  const sa = info.safeArea;
  const input: MapFitInput = {
    screenW: devW,
    screenH: devH,
    safeTop: sa ? sa.top * dpr : 0,
    safeBottom: sa ? (info.windowHeight - sa.bottom) * dpr : 0,
    safeLeft: sa ? sa.left * dpr : 0,
    safeRight: sa ? (info.windowWidth - sa.right) * dpr : 0,
    pitchTiles: bigBlockPitchTiles(blocks, "y"),
    colPitchTiles: bigBlockPitchTiles(blocks, "x"),
    vertical: verticalView(blocks, undefined, false, true),
    scrollX: nearestBigColumnCenterX(blocks),
    zoomOut: MAP_ZOOM_OUT,
    zoom: DAY_HOME_ZOOM,
  };
  const base = computeMapFit(input);
  const visW = base.visible.x1 - base.visible.x0;
  const visH = base.visible.y1 - base.visible.y0;
  const needMargin = Math.ceil(Math.max(0, visW / 2 - MW / 2, visH / 2 - MH / 2));
  input.fixedMargin = Math.min(MAX_MARGIN_TILES, Math.max(EDGE_MARGIN_TILES, needMargin + 1));
  const fit0 = computeMapFit(input);
  input.scrollY = Math.min(fit0.scrollYMax, Math.max(fit0.scrollYMin, fit0.scrollY));
  const fit = computeMapFit(input);
  return { ...fit, input, devW, devH, dpr };
}

export interface Stage {
  draw(now: number, snap: Snapshot, prev: Snapshot | null, k: number, fit: MapFit): void;
  ensureSeason(season: string): void;
  dispose?(): void;
  renderer: NightRenderer;
  kind: string;
  bakeMs: number;
}

export interface StageDeps {
  gfx: Gfx;
  edge: EdgeHintLayer;
  screen: ScreenCanvas;
  lay: Layout;
  city: CityData;
  peek: Snapshot;
  perf: Perf;
  driver: TimedDriver;
  startup: { wasmMs: number; bakeMs: number; firstFrameMs: number };
  caps: { fpsCap: number };
  stats: boolean;
}

export function setupStage(d: StageDeps): Stage {
  const { gfx, edge, screen, lay, city, peek, perf, driver, startup, caps, stats } = d;
  const platform = getPlatform();
  const tb = Date.now();
  let bakedSeason = peek.season;
  let layers = buildCityHD(city, bakedSeason, lay.margin);
  const bakeMs = Date.now() - tb;

  const hud = new StatsHud(lay.dpr);
  let menuBottom = 0;
  try {
    menuBottom = wx.getMenuButtonBoundingClientRect().bottom || 0;
  } catch {
    /* 无胶囊信息时仅按安全区 */
  }
  hud.x = lay.safe.x + 6 * lay.dpr;
  hud.y = Math.max(lay.safe.y, menuBottom * lay.dpr) + 6 * lay.dpr;
  const { mapCv, dc } = gfx;
  let frameNo = 0;

  const body = (fit: MapFit, kind: string, ds: DOMStringMap, extra: string[]): string[] => [
    `启动 wasm ${startup.wasmMs} 烘焙 ${startup.bakeMs} 首帧 ${startup.firstFrameMs} ms`,
    `sim ${perf.fmt("sim", 1)} 渲染 ${perf.fmt("render", 1)} ms`,
    `上传 ${perf.last.upN ?? 0}张 ${perf.fmt("upMs")}ms ${Math.round(perf.last.upKB ?? 0)}KB  累计 ${perf.last.upTotal ?? 0}张`,
    `GPU(finish) ${perf.fmt("gpu")}ms  CPU帧 ${perf.fmt("cpu", 1)}ms`,
    `限帧 ${caps.fpsCap || "无"}  渲染DPR ${lay.dpr}  sim步/帧 ${perf.last.steps ?? 0}`,
    `${ds.quads ?? "?"} 四边形 ${ds.calls ?? "?"} 提交`,
    `竖 ${fit.blocksV} 块（半+${Math.max(0, fit.blocksV - 2)}+半，含河${fit.blocksV < 6 ? "，街区排不足 6" : ""}） × 横 ${fit.blocksH.toFixed(1)} 列`,
    `${lay.devW}x${lay.devH} 地图×${lay.scale.toFixed(2)} ${kind}`,
    ...extra,
  ];

  if (dc && dc.gl) {
    const { renderer: glr, ctx: glctx } = dc.gl;
    const nr = new NightRenderer(mapCv as never, dc.ctx, city, layers, lay.margin);
    const makeTiles = () =>
      new TiledCity({
        margin: lay.margin,
        mw: MW,
        mh: MH,
        sources: { base: layers.base, lit: layers.lit, glowC: layers.glowC },
        makeCanvas: () => platform.createCanvas(),
        release: (c) => glr.release(c),
      });
    let tiled = makeTiles();
    nr.tiles = tiled;

    return {
      renderer: nr,
      kind: "WebGL",
      bakeMs,
      ensureSeason(season) {
        if (season === bakedSeason) return;
        bakedSeason = season;
        layers = buildCityHD(city, season, lay.margin);
        nr.setLayers(layers);
        tiled.dispose();
        tiled = makeTiles();
        nr.tiles = tiled;
      },
      dispose() {
        tiled.dispose();
      },
      draw(now, snap, prev, k, fit) {
        const t0 = platform.now();
        frameNo++;
        perf.frameNo = frameNo;
        const up0 = { n: glr.stats.uploads, ms: glr.stats.uploadMs, b: glr.stats.uploadBytes };
        const mw = mapCv.width;
        const mh = mapCv.height;
        glr.view = fit.view;
        nr.viewTiles = { x0: fit.visible.x0 - 0.25, y0: fit.visible.y0 - 0.25, x1: fit.visible.x1 + 0.25, y1: fit.visible.y1 + 0.25 };
        nr.setInterp(prev, k);
        const tr = platform.now();
        nr.render(now, snap, snap.season, snap.wx, snap.dark, snap.car, null);
        perf.set("render", platform.now() - tr);
        perf.set("sim", driver.simMs);
        perf.last.steps = driver.simCalls;
        driver.simMs = 0;
        driver.simCalls = 0;
        perf.set("upN", glr.stats.uploads - up0.n);
        perf.set("upMs", glr.stats.uploadMs - up0.ms);
        perf.set("upKB", (glr.stats.uploadBytes - up0.b) / 1024);
        perf.last.upTotal = glr.stats.uploads;
        if (frameNo % 30 === 1) {
          const tg = platform.now();
          glr.finish();
          perf.set("gpu", platform.now() - tg);
        }
        if (stats) {
          const ts = tiled.stats();
          const ds = mapCv.dataset;
          const detail = `${ds.quads ?? "?"}q/${ds.calls ?? "?"}c ${lay.devW}x${lay.devH} @${lay.dpr}x ×${lay.scale.toFixed(2)} sim ${perf.fmt("sim", 1)} render ${perf.fmt("render", 1)} up ${perf.last.upN}/${perf.fmt("upMs")}ms gpu ${perf.fmt("gpu")} cpu ${perf.fmt("cpu", 1)}`;
          const refreshed = hud.frame(detail, {
            perf: { last: perf.last, max: perf.max },
            startup,
            tiles: { v: ts.visible, n: ts.blocks, res: ts.resident, mb: Number((ts.residentBytes / 1048576).toFixed(1)) },
          });
          if (refreshed || frameNo === 1) {
            hud.setBody(
              body(fit, "WebGL", ds, [
                `横移 ${fit.scrollX.toFixed(1)} 格 [${fit.scrollMin.toFixed(1)}, ${fit.scrollMax.toFixed(1)}]`,
                `块 ${ts.visible}/${ts.blocks} 驻留 ${ts.resident} 层 ${(ts.residentBytes / 1048576).toFixed(1)}MB`,
              ]),
            );
          }
        }
        glr.view = null;
        mapCv.width = lay.devW;
        mapCv.height = lay.devH;
        glctx.setTransform(1, 0, 0, 1, 0, 0);
        glctx.globalAlpha = 1;
        glctx.globalCompositeOperation = "source-over";
        if (edge.placedHints.length > 0) {
          if (edge.paint()) glr.refresh(edge.canvas);
          glctx.drawImage(edge.canvas, 0, 0, lay.devW, lay.devH);
        }
        if (stats) {
          if (hud.paint()) glr.refresh(hud.canvas);
          glctx.drawImage(hud.canvas, hud.x, hud.y, hud.w * lay.dpr, hud.h * lay.dpr);
        }
        glctx.flush();
        mapCv.width = mw;
        mapCv.height = mh;
        perf.set("cpu", platform.now() - t0);
        if (frameNo === 1) startup.firstFrameMs = Math.round(platform.now() - t0);
      },
    };
  }

  const off = platform.createCanvas();
  const ctx2 = createDrawContext(off, { force: "2d" });
  const nr = new NightRenderer(off, ctx2.ctx, city, layers, lay.margin);
  const sc = screen.getContext("2d") as CanvasRenderingContext2D;
  return {
    renderer: nr,
    kind: "Canvas2D",
    bakeMs,
    ensureSeason(season) {
      if (season === bakedSeason) return;
      bakedSeason = season;
      layers = buildCityHD(city, season, lay.margin);
      nr.setLayers(layers);
    },
    draw(now, snap, prev, k, fit) {
      const t0 = platform.now();
      frameNo++;
      perf.frameNo = frameNo;
      const tr = platform.now();
      nr.setInterp(prev, k);
      nr.render(now, snap, snap.season, snap.wx, snap.dark, snap.car, null);
      perf.set("render", platform.now() - tr);
      perf.set("sim", driver.simMs);
      perf.last.steps = driver.simCalls;
      driver.simMs = 0;
      driver.simCalls = 0;
      sc.setTransform(1, 0, 0, 1, 0, 0);
      sc.fillStyle = "#000";
      sc.fillRect(0, 0, lay.devW, lay.devH);
      sc.imageSmoothingEnabled = false;
      sc.drawImage(off as unknown as CanvasImageSource, fit.view.x, fit.view.y, fit.view.w, fit.view.h);
      if (stats) {
        const refreshed = hud.frame(`${lay.devW}x${lay.devH} @${lay.dpr}x Canvas2D`, {
          perf: { last: perf.last, max: perf.max },
          startup,
        });
        if (refreshed || frameNo === 1) {
          hud.setBody(body(fit, "Canvas2D", {}, [`横移 ${fit.scrollX.toFixed(1)} 格 [${fit.scrollMin.toFixed(1)}, ${fit.scrollMax.toFixed(1)}]`]));
        }
      }
      if (edge.placedHints.length > 0) {
        edge.paint();
        sc.drawImage(edge.canvas as unknown as CanvasImageSource, 0, 0, lay.devW, lay.devH);
      }
      if (stats) {
        hud.paint();
        sc.drawImage(hud.canvas as unknown as CanvasImageSource, hud.x, hud.y, hud.w * lay.dpr, hud.h * lay.dpr);
      }
      perf.set("cpu", platform.now() - t0);
      if (frameNo === 1) startup.firstFrameMs = Math.round(platform.now() - t0);
    },
  };
}

/** 地图触摸手势：惯性横拖、轻点边缘提示跳转、长按切帧率上限。 */
export function makeMapTouch(o: { scroll: HScroll; lay: Layout; edge: EdgeHintLayer; dpr: number; onLongPress?: () => void }) {
  const { scroll, lay, edge, dpr } = o;
  const tilePx = TS * HD * lay.scale;
  const now = () => getPlatform().now();
  let lastX = 0;
  let downX = 0;
  let pressTimer: ReturnType<typeof setTimeout> | null = null;
  const cancelPress = () => {
    if (pressTimer !== null) clearTimeout(pressTimer);
    pressTimer = null;
  };
  let tapTarget: BlockBox | null = null;
  let tapStartX = 0;
  let tapStartY = 0;
  let tapMoved = false;

  return {
    down(x: number, y: number): void {
      lastX = downX = x;
      tapStartX = x;
      tapStartY = y;
      tapMoved = false;
      tapTarget = edge.hitTest(x * dpr, y * dpr)?.target ?? null;
      scroll.down();
      cancelPress();
      if (o.onLongPress) {
        pressTimer = setTimeout(() => {
          pressTimer = null;
          o.onLongPress?.();
        }, LONG_PRESS_MS);
      }
    },
    move(x: number, y: number): void {
      if (!scroll.isDragging) return;
      if (Math.abs(x - downX) > EDGE_HINT_TAP_SLOP_CSS) cancelPress();
      if (Math.abs(x - tapStartX) > EDGE_HINT_TAP_SLOP_CSS || Math.abs(y - tapStartY) > EDGE_HINT_TAP_SLOP_CSS) tapMoved = true;
      scroll.drag(-((x - lastX) * dpr) / tilePx, now());
      lastX = x;
    },
    up(): void {
      cancelPress();
      scroll.up(now());
      if (tapTarget && !tapMoved) scroll.animateTo(scrollTargetX(tapTarget, lay));
      tapTarget = null;
    },
  };
}

/** 首页白天地图二维拖动：X/Y 双轴跟手与惯性（触边硬停）。 */
export function makeHomeMapTouch(o: { scrollX: HScroll; scrollY: HScroll; scale: number; dpr: number }) {
  const tilePx = TS * HD * o.scale;
  const now = () => getPlatform().now();
  let lastX = 0;
  let lastY = 0;
  return {
    down(x: number, y: number): void {
      lastX = x;
      lastY = y;
      o.scrollX.down();
      o.scrollY.down();
    },
    move(x: number, y: number): void {
      if (!o.scrollX.isDragging && !o.scrollY.isDragging) return;
      const t = now();
      o.scrollX.drag(-((x - lastX) * o.dpr) / tilePx, t);
      o.scrollY.drag(-((y - lastY) * o.dpr) / tilePx, t);
      lastX = x;
      lastY = y;
    },
    up(): void {
      const t = now();
      o.scrollX.up(t);
      o.scrollY.up(t);
    },
  };
}
