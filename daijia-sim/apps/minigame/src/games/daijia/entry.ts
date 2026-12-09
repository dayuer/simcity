// 代驾分包入口（打包成 dist/daijia/game.js）：分包加载完就登记到主包，主包把屏幕交过来后
// 先启动零延迟的随机接单开屏动画（非 GIF、每次随机位置），再加载 wasm 引擎、连服务器与组装专属地图。

import { MW, parseCity, type CityData } from "../../../../web/src/city/city";
import { computeMapFit, type MapFit } from "../../../../web/src/city/mapFit";
import type { Snapshot, State } from "../../../../web/src/games/daijia/core/api/gen";
import { NightController } from "../../../../web/src/games/daijia/core/night/controller";
import { cityJsonOf, type WasmSim } from "../../../../web/src/games/daijia/core/night/driver";
import { nightSeedOf } from "../../../../web/src/games/daijia/core/save";
import { EdgeHintLayer } from "../../../../web/src/games/daijia/render/edgeHintDraw";
import { blockOnScreen, type HintOrder } from "../../../../web/src/games/daijia/render/edgeHints";
import { getPlatform } from "../../../../web/src/platform";
import { HScroll } from "../../../../web/src/ui/scroll";
import { registerGame, type GameHost } from "../../gameHost";
import { Perf } from "../../perf";
import type { Gfx } from "../../screen";
import { caps, log, nextFrame, report, setShareTitle, type ScreenCanvas, type WxRuntime } from "../../wxEnv";
import { loginAndDay } from "./sessionLoop";
import { NIGHT_SPEED, SAVE_SEED, loadSim } from "./sim";
import { createSplashAnim, type SplashController } from "./splashAnim";
import { computeLayout, makeMapTouch, setupStage } from "./stage";
import { TimedDriver } from "./timedDriver";

declare const wx: WxRuntime;
declare const __AUTOSCROLL__: boolean;
declare const __EDGE_TEST__: boolean;
declare const __LOGIN__: boolean;

let edgeTestSlot = -1;
let edgeTestList: HintOrder[] = [];

function edgeTestOrdersAt(now: number, t: number, fit: MapFit, blocks: CityData["blocks"]): HintOrder[] {
  const slot = Math.floor(now / 9000);
  if (slot !== edgeTestSlot) {
    edgeTestSlot = slot;
    const off = blocks.filter((b) => b.z !== "river" && !blockOnScreen(b, fit.visible));
    const b = off[slot % Math.max(1, off.length)];
    edgeTestList = b
      ? [0, 1, 2].map((k) => ({ id: 900000 + slot * 10 + k, state: "wait", vEnt: b.y0 * MW + b.x0, vUp: false, vName: "测试街区", fare: 60 + k * 10, kind: k === 0 ? "vip" : "normal", pat: 60, t0: t }))
      : [];
  }
  return edgeTestList;
}

/** 演示模式（MINIGAME_LOGIN!=1）：每次生成随机专属地图种子并循环运行夜晚地图。 */
async function runDemoNight(
  gfx: Gfx,
  screen: ScreenCanvas,
  devW: number,
  devH: number,
  dpr: number,
  info: ReturnType<WxRuntime["getSystemInfoSync"]>,
  sim: WasmSim,
  startup: { wasmMs: number; bakeMs: number; firstFrameMs: number },
  perf: Perf,
  splash: SplashController,
): Promise<void> {
  const demoSeed = ((Date.now() ^ Math.floor(Math.random() * 0xffffffff)) >>> 0) || 1;
  splash.setStatus("正在为您组装专属城市地图…", 0.68);
  await nextFrame();

  const stateJson = typeof sim.new_state_with_seed_json === "function" ? sim.new_state_with_seed_json(demoSeed) : sim.new_state_json();
  const state: State = JSON.parse(stateJson);
  const city: CityData = parseCity(cityJsonOf(sim, state.mapSeed ?? demoSeed));
  const ctx = { ownedSlots: [], fareBonusPct: 0 };
  const lay = computeLayout(info, dpr, city.blocks);
  log(`视口：缩放 ${lay.scale.toFixed(3)}，外扩 ${lay.margin} 格，地图种子 ${demoSeed}，烘焙整图 ${lay.mapW}x${lay.mapH}`);

  let night = 0;
  const driver = new TimedDriver(sim);
  const startNightAt = (n: number) => driver.newNight(state, ctx, nightSeedOf(SAVE_SEED, state.day + n));
  startNightAt(night);
  const peek = driver.snapshot();

  splash.setStatus("正在烘焙高清夜景街区…", 0.88);
  await nextFrame();

  const edge = new EdgeHintLayer(() => getPlatform().createCanvas());
  if (__EDGE_TEST__) (globalThis as Record<string, unknown>).__edgeDebug = () => edge.placedHints;
  const stage = setupStage({ gfx, edge, screen, lay, city, peek, perf, driver, startup, caps, stats: true });
  startup.bakeMs = stage.bakeMs;
  stage.renderer.startNight(peek.season, peek.wx);
  splash.setStatus("准备就绪", 1.0);
  await splash.finish(); // 开屏动画播完这一轮再进夜晚地图

  log(`地图就绪（${stage.kind}），边距 ${lay.margin} 格，烘焙 ${stage.bakeMs}ms`);
  report({
    type: "ready",
    kind: stage.kind,
    margin: lay.margin,
    blocksV: lay.blocksV,
    blocksH: lay.blocksH,
    mapW: lay.mapW,
    mapH: lay.mapH,
    wasmMs: startup.wasmMs,
    bakeMs: stage.bakeMs,
    devW,
    devH,
    dpr,
    scale: lay.scale,
    env: { platform: info.platform, system: info.system, model: info.model, SDK: info.SDKVersion },
  });

  const scroll = new HScroll(lay.scrollX, lay.scrollMin, lay.scrollMax);
  if (__EDGE_TEST__) (globalThis as Record<string, unknown>).__scrollX = () => scroll.x;
  const touch = makeMapTouch({
    scroll,
    lay,
    edge,
    dpr,
    onLongPress: () => {
      caps.fpsCap = caps.fpsCap === 30 ? 0 : 30;
      log(`帧率上限 ${caps.fpsCap || "无"}`);
    },
  });
  wx.onTouchStart((e) => {
    const t = e.touches[0];
    if (t) touch.down(t.clientX, t.clientY);
  });
  wx.onTouchMove((e) => {
    const t = e.touches[0];
    if (t) touch.move(t.clientX, t.clientY);
  });
  wx.onTouchEnd(() => touch.up());
  wx.onTouchCancel(() => touch.up());

  let lastFrameAt = 0;
  let lastDrawAt = 0;
  let autoPhase = 0;
  let autoStart = 0;
  let autoDir = -1;
  let autoReportAt = 0;
  let prev: Snapshot | null = null;
  let cur: Snapshot = peek;

  const begin = () => {
    const c: NightController = new NightController(driver, {
      onSnapshot: (s) => {
        if (cur.tick !== s.tick) prev = cur;
        cur = s;
      },
      onFrame: (t) => {
        if (__AUTOSCROLL__) {
          if (autoStart === 0) autoStart = t;
          const e = t - autoStart;
          if (autoPhase === 0 && e > 4000) {
            autoPhase = 1;
            scroll.down();
          } else if (autoPhase === 1) {
            const k = Math.floor((e - 4000) / 16);
            if (k < 14) scroll.drag(autoDir * 0.9, t);
            else {
              scroll.up(t);
              autoPhase = 2;
            }
          } else if (autoPhase === 2 && e > 9000) {
            autoPhase = 0;
            autoStart = t;
            autoDir = -autoDir;
          }
          if (t - autoReportAt > 500) {
            autoReportAt = t;
            report({ type: "scroll", x: Number(scroll.x.toFixed(2)), v: Number(scroll.v.toFixed(4)), phase: autoPhase });
          }
        }
        scroll.step(lastFrameAt ? Math.min(100, t - lastFrameAt) : 0);
        lastFrameAt = t;
        if (caps.fpsCap > 0 && lastDrawAt > 0 && t - lastDrawAt < 1000 / caps.fpsCap - 2) {
          driver.simMs = 0;
          driver.simCalls = 0;
          return;
        }
        lastDrawAt = t;
        const fit = computeMapFit({ ...lay.input, scrollX: scroll.x });
        const hintOrders = __EDGE_TEST__ ? [...cur.orders, ...edgeTestOrdersAt(t, cur.t, fit, city.blocks)] : cur.orders;
        edge.update(t, cur.t, hintOrders, city.blocks, fit, lay.devW, lay.devH, lay.dpr);
        stage.draw(t, cur, prev, c.speed > 0 ? c.subTick : 1, fit);
      },
      onEnd: () => {
        night++;
        startNightAt(night);
        const s = driver.snapshot();
        prev = null;
        cur = s;
        stage.ensureSeason(s.season);
        stage.renderer.startNight(s.season, s.wx);
        setTimeout(begin, 0);
      },
    });
    c.start();
    c.setSpeed(NIGHT_SPEED);
  };
  begin();
}

async function start({ gfx, screen, devW, devH, dpr, info }: GameHost): Promise<void> {
  const startup = { wasmMs: 0, bakeMs: 0, firstFrameMs: 0 };
  const perf = new Perf();
  setShareTitle("夜猫代驾：来开一家属于你的代驾公司");

  // 第 0 步：先启动纯实时随机小人接单开屏动画（非 GIF、每次随机位置），确保零白屏秒进画面
  let menuBottom = 0;
  try {
    menuBottom = wx.getMenuButtonBoundingClientRect().bottom;
  } catch {
    /* 拿不到胶囊位置就按状态栏处理 */
  }
  const sa = info.safeArea;
  const brush = new Promise<ReturnType<WxRuntime["createImage"]> | null>((resolve) => {
    const img = wx.createImage();
    img.onload = () => resolve(img);
    img.onerror = () => resolve(null);
    img.src = "daijia/images/chaoji.png";
  });
  const splash = createSplashAnim(gfx, screen, devW, devH, dpr, {
    top: Math.max(menuBottom, sa?.top ?? 0),
    bottom: sa ? Math.max(0, info.windowHeight - sa.bottom) : 0,
    brush,
  });
  splash.start();
  await nextFrame();
  await nextFrame();

  splash.setStatus("正在加载核心模拟引擎…", 0.38);
  await nextFrame();
  const tw = Date.now();
  const sim = await loadSim();
  startup.wasmMs = Date.now() - tw;

  if (__LOGIN__) {
    await loginAndDay(gfx, screen, devW, devH, dpr, info, sim, splash);
    return;
  }
  await runDemoNight(gfx, screen, devW, devH, dpr, info, sim, startup, perf, splash);
}

registerGame("daijia", { start });
