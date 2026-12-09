// 正式玩法状态机：登录 → 白天（晨报 / 待办 / 经营 / 采购 / 战报）→ 跑夜（自动拍板降速）→ 结算 & 周报 → 终局重开。

import { MW, parseCity, type CityData } from "../../../../web/src/city/city";
import { bearerFetch } from "../../../../web/src/base/bearerFetch";
import { ApiError, GameApi } from "../../../../web/src/games/daijia/core/api/client";
import { DistrictWsClient } from "../../../../web/src/games/daijia/core/api/ws";
import type { Command, NightSummary, Snapshot, State } from "../../../../web/src/games/daijia/core/api/gen";
import { lowCashWarning } from "../../../../web/src/games/daijia/core/day/purchase";
import { dayInfoOf, nextHolidaysOf, setDayBundle } from "../../../../web/src/games/daijia/core/day/dayInfo";
import { DaySession } from "../../../../web/src/games/daijia/core/day/session";
import type { Tables } from "../../../../web/src/games/daijia/core/day/tables";
import { LoginError, runLogin, TokenStore } from "../../../../web/src/games/daijia/core/login";
import { markNoticeSeen, startMaintenancePoll, unseenNotice } from "../../../../web/src/games/daijia/core/opsNotice";
import type { WasmSim } from "../../../../web/src/games/daijia/core/night/driver";
import { cityJsonOf } from "../../../../web/src/games/daijia/core/night/driver";
import { decisionView, nightStatus, zoneRows } from "../../../../web/src/games/daijia/core/night/hudView";
import { NightRun } from "../../../../web/src/games/daijia/core/night/run";
import { getPlatform } from "../../../../web/src/platform";
import { settleView, type SettleView } from "../../../../web/src/games/daijia/core/summary/settleView";
import { pickAdTips } from "../../../../web/src/games/daijia/day/adTips";
import { zoneSlots } from "../../../../web/src/games/daijia/hud/zones";
import { EdgeHintLayer } from "../../../../web/src/games/daijia/render/edgeHintDraw";
import { scrollTargetX } from "../../../../web/src/games/daijia/render/edgeHints";
import { computeMapFit } from "../../../../web/src/city/mapFit";
import { HScroll } from "../../../../web/src/ui/scroll";
import { AD_SECONDS, AD_TIP_COUNT, adTipsRoot } from "../../../../web/src/games/daijia/screens/adTips";
import { dayRoot, type DayUi } from "../../../../web/src/games/daijia/screens/dayShell";
import { loginScreen, maintenanceScreen } from "../../../../web/src/games/daijia/screens/login";
import { nextSpeed, nightRoot } from "../../../../web/src/games/daijia/screens/night";
import { settleRoot, type WeeklySummaryCard } from "../../../../web/src/games/daijia/screens/settle";
import { NumberTween } from "../../../../web/src/ui/tween";
import { Perf } from "../../perf";
import { runUi, type Gfx, type TouchRouter } from "../../screen";
import { DAY_BACKDROP_T } from "./sim";
import { TimedDriver } from "./timedDriver";
import type { SplashController } from "./splashAnim";
import { computeLayout, makeHomeMapTouch, makeMapTouch, setupStage, type Layout, type Stage } from "./stage";
import { caps, dueFrame, log, nextFrame, report, setShareTitle, type ScreenCanvas, type WxRuntime } from "../../wxEnv";

declare const wx: WxRuntime;

interface NightEnv {
  mapSeed: number;
  stage: Stage;
  lay: Layout;
  city: CityData;
  edge: EdgeHintLayer;
  driver: TimedDriver;
  scroll: HScroll;
  touch: ReturnType<typeof makeMapTouch>;
  homeScrollX: HScroll;
  homeScrollY: HScroll;
  homeTouch: ReturnType<typeof makeHomeMapTouch>;
}

interface NightOutcome {
  net: number;
  summary: NightSummary;
  weather: string;
}

interface NightPlay {
  hudTop: number;
  hudW: number;
  sim: WasmSim;
  env: NightEnv;
  ui: ReturnType<typeof runUi>;
  api: GameApi;
  session: DaySession;
  tables: Tables;
  top: number;
  bottom: number;
}

/** 计算周日结算附带的本周复盘卡片（非周日返回 null）。 */
function buildWeeklySummary(sim: WasmSim, st: State): WeeklySummaryCard | null {
  const days = st.ledger?.days ?? [];
  const prevDay = st.day - 1;
  // 周日收工按真实星期判断（D8）：刚跑完的那晚是周日（DayInfo.weekday == 6）
  const playedWeekday = prevDay > 0 ? (JSON.parse(sim.day_info_json(JSON.stringify(st), prevDay)) as { info: { weekday: number } }).info.weekday : -1;
  if (prevDay <= 0 || playedWeekday !== 6 || days.length < 7) return null;
  const week = days.slice(-7);
  const wDone = week.reduce((a, d) => a + d.book.done, 0);
  const wLost = week.reduce((a, d) => a + d.book.lost, 0);
  const wNet = week.reduce((a, d) => a + d.net, 0);
  const rate = wDone + wLost > 0 ? Math.round((wDone * 100) / (wDone + wLost)) : 100;
  return {
    title: `第 ${Math.floor(prevDay / 7)} 周经营复盘`,
    lines: [
      `本周净利：${wNet >= 0 ? "+" : "-"}¥${Math.abs(Math.round(wNet)).toLocaleString("en-US")}`,
      `完成 ${wDone} 单 · 丢单 ${wLost} 单 · 完单率 ${rate}%`,
      `当前口碑 ★${(st.rating / 10).toFixed(1)} · 市场份额 ${Math.round((st.playerShare ?? 0) * 100)}%`,
    ],
  };
}

async function buildNightEnv(
  gfx: Gfx,
  screen: ScreenCanvas,
  dpr: number,
  info: ReturnType<WxRuntime["getSystemInfoSync"]>,
  sim: WasmSim,
  state: State,
  splash?: SplashController | null,
): Promise<NightEnv> {
  const mapSeed = state.mapSeed ?? 0;
  const city: CityData = parseCity(cityJsonOf(sim, mapSeed));
  const lay = computeLayout(info, dpr, city.blocks);
  const driver = new TimedDriver(sim);
  driver.newNight(state, { ownedSlots: [], fareBonusPct: 0 }, 1);
  const peek = driver.snapshot();
  if (splash) {
    splash.setStatus("正在为您组装专属城市…", 0.85);
  } else {
    gfx.showText(["加载中…", "组装专属城市底图"]);
  }
  await nextFrame();
  const startup = { wasmMs: 0, bakeMs: 0, firstFrameMs: 0 };
  const perf = new Perf();
  const edge = new EdgeHintLayer(() => getPlatform().createCanvas());
  const stage = setupStage({ gfx, edge, screen, lay, city, peek, perf, driver, startup, caps, stats: false });
  log(`夜晚地图就绪（${stage.kind}，seed=${mapSeed || "default"}），烘焙 ${stage.bakeMs}ms`);
  const scroll = new HScroll(lay.scrollX, lay.scrollMin, lay.scrollMax);
  const touch = makeMapTouch({ scroll, lay, edge, dpr });
  const homeScrollX = new HScroll(lay.scrollX, lay.scrollMin, lay.scrollMax);
  const homeScrollY = new HScroll(lay.scrollY, lay.scrollYMin, lay.scrollYMax);
  const homeTouch = makeHomeMapTouch({ scrollX: homeScrollX, scrollY: homeScrollY, scale: lay.scale, dpr });
  return { mapSeed, stage, lay, city, edge, driver, scroll, touch, homeScrollX, homeScrollY, homeTouch };
}

/** 跑一晚：开工 → 本地逐帧模拟 + HUD 叠加（拍板自动降速 1×）→ 收工提交。 */
async function runNightOnce(o: NightPlay): Promise<NightOutcome> {
  const { env, ui, api, session, tables, sim } = o;
  const { stage, city, edge, driver, scroll, touch, lay } = env;
  const platform = getPlatform();
  const zones = zoneSlots(city);
  let zonesOpen = false;
  let toastText: string | null = null;
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  let cur: Snapshot;
  let prev: Snapshot | null = null;
  let hudKey = "";
  let lastFrameAt = 0;
  let lastDrawAt = 0;
  let resolveDone!: (r: NightOutcome) => void;
  const done = new Promise<NightOutcome>((r) => {
    resolveDone = r;
  });

  const run = new NightRun({
    api,
    driver,
    hashOf: (r) => sim.state_hash_json(JSON.stringify(r.state)),
    onSnapshot: (s) => {
      if (cur && cur.tick !== s.tick) prev = cur;
      cur = s;
    },
    onFrame: (t) => frame(t),
    onEnd: () => settle(),
  });

  await run.begin();
  scroll.x = env.homeScrollX.x;
  cur = run.snap;
  stage.ensureSeason(cur.season);
  stage.renderer.ambient = false;
  stage.renderer.startNight(cur.season, cur.wx);
  report({ type: "night", phase: "start", day: run.day, cash: run.startCash });

  const showToast = (t: string) => {
    toastText = t;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toastText = null), 1800);
  };

  // 收工：先给玩家看本地算出的结算，操作日志在后台交给服务器重跑核对（白天命令和下一晚开工都会排在它后面）。
  const settle = () => {
    const local = run.local();
    const net = cur.cash - run.startCash;
    const day = run.day;
    void session.settleNight(local.state, () => run.finish()).then((out) => {
      if (out.ok) {
        report({ type: "night", phase: "finished", day, version: out.fin.version, net, hashMatch: out.fin.hashMatch, versionChanged: out.fin.versionChanged });
      } else {
        log("收工提交失败：", (out.error as Error).message);
        report({ type: "night", phase: "error", error: (out.error as Error).message });
      }
    });
    const weather = nightStatus(cur, day, run.startCash, 1).clockMeta.replace(/^第 \d+ 晚 · /, "");
    resolveDone({ net, summary: local.summary, weather });
  };

  let savedSpeedForDec: number | null = null;
  let lastDecKey: string | null = null;
  const actions = {
    onCycleSpeed: () => {
      savedSpeedForDec = null;
      run.setSpeed(nextSpeed(run.controller.speed));
    },
    onFocusWaiting: () => {
      const waiting = cur.orders.filter((x) => x.state === "wait").sort((a, b) => a.t0 - b.t0)[0];
      if (!waiting) return;
      const tx = waiting.vEnt % MW;
      const ty = Math.floor(waiting.vEnt / MW);
      const block = city.blocks.find((b) => tx >= b.x0 && tx <= b.x1 && ty >= b.y0 && ty <= b.y1);
      if (block) scroll.animateTo(scrollTargetX(block, lay));
    },
    onSkip: () => run.skipToEnd(),
    onToggleZones: () => (zonesOpen = !zonesOpen),
    onCallZone: (slot: number) => {
      const z = zones.find((x) => x.slot === slot);
      if (!z) return;
      const left = run.callZone(z.lot, z.slot);
      showToast(left === null ? `已调空闲司机去「${z.name}」` : `「${z.name}」冷却中，还要 ${left} 分钟`);
    },
    onDecide: (choice: number) => {
      void run.decide(choice);
      if (savedSpeedForDec !== null) {
        run.setSpeed(savedSpeedForDec);
        savedSpeedForDec = null;
      }
    },
  };

  const hud = () => {
    const view = nightStatus(cur, run.day, run.startCash, run.controller.speed);
    const rows = zoneRows(cur, zones, (sl) => run.controller.zoneCdLeft(sl));
    const dec = decisionView(cur);
    const curDecKey = dec ? dec.key : null;
    if (curDecKey && curDecKey !== lastDecKey && run.controller.speed > 1) {
      savedSpeedForDec = run.controller.speed;
      run.setSpeed(1);
    } else if (!curDecKey && savedSpeedForDec !== null) {
      run.setSpeed(savedSpeedForDec);
      savedSpeedForDec = null;
    }
    lastDecKey = curDecKey;

    const key = [
      view.clockTime,
      view.nightNetText,
      view.speed,
      view.onRoadCount,
      view.idleCount,
      view.waitingCount,
      zonesOpen,
      rows.map((r) => `${r.surge}/${r.cdLeft}`).join(","),
      dec ? `${dec.key}${dec.leftMin}` : "",
      toastText,
    ].join("|");
    if (key !== hudKey) {
      hudKey = key;
      ui.stage.setRoot(
        nightRoot(
          {
            top: o.hudTop,
            panelW: o.hudW,
            bottom: o.bottom,
            view,
            zonesOpen,
            zones: rows,
            scrollY: (id) => ui.stage.scrollY(id),
            dec,
            toast: toastText,
          },
          actions,
        ),
      );
    }
  };

  const frame = (t: number) => {
    const dt = lastFrameAt ? Math.min(100, t - lastFrameAt) : 0;
    scroll.step(dt);
    lastFrameAt = t;
    if (!dueFrame(t, lastDrawAt)) {
      ui.stage.tick(dt);
      return;
    }
    lastDrawAt = t;
    const fit = computeMapFit({ ...lay.input, scrollX: scroll.x });
    edge.update(t, cur.t, cur.orders, city.blocks, fit, lay.devW, lay.devH, lay.dpr);
    stage.draw(t, cur, prev, run.controller.speed > 0 ? run.controller.subTick : 1, fit);
    hud();
    ui.stage.tick(dt);
    ui.stage.redraw();
  };

  let owner: "ui" | "map" | null = null;
  const router: TouchRouter = {
    down(x, y) {
      owner = ui.stage.hits(x, y) ? "ui" : "map";
      if (owner === "ui") ui.stage.down(x, y, platform.now());
      else touch.down(x, y);
    },
    move(x, y) {
      if (owner === "ui") ui.stage.move(x, y, platform.now());
      else if (owner === "map") touch.move(x, y);
    },
    up(x, y) {
      if (owner === "ui") ui.stage.up(x, y, platform.now());
      else if (owner === "map") touch.up();
      owner = null;
    },
    cancel() {
      if (owner === "ui") ui.stage.cancel();
      else if (owner === "map") touch.up();
      owner = null;
    },
  };

  ui.setNight(true, router);
  try {
    return await done;
  } finally {
    ui.setNight(false, null);
    if (toastTimer) clearTimeout(toastTimer);
  }
}

/** 正式玩法主循环：登录 → 白天界面 → 开工跑夜 → 结算/周报 → 终局重开。 */
export async function loginAndDay(
  gfx: Gfx,
  screen: ScreenCanvas,
  devW: number,
  devH: number,
  dpr: number,
  info: ReturnType<WxRuntime["getSystemInfoSync"]>,
  sim: WasmSim,
  splash?: SplashController,
): Promise<void> {
  const platform = getPlatform();
  const tokens = new TokenStore(platform.storage);
  let onMaintenance: ((info: { text: string; until: number | null }) => void) | null = null;
  const api = new GameApi({
    fetch: platform.fetch.bind(platform),
    store: platform.storage,
    simVersion: sim.sim_version(),
    configHash: sim.config_hash(),
    getToken: tokens.get,
    hooks: {
      onMaintenance: (info) => onMaintenance?.(info),
    },
  });
  let ui: ReturnType<typeof runUi> | null = null;
  const ensureUi = () => {
    if (!ui) ui = runUi(gfx, screen, devW, devH, dpr, info.windowWidth, info.windowHeight);
    return ui;
  };
  const busy = (text: string) => {
    if (splash) {
      splash.setStatus(text, 0.58);
    } else {
      ensureUi().stage.setRoot(loginScreen({ kind: "busy", text }));
    }
  };
  const PHASE_TEXT = {
    checking: "正在连接服务器…",
    "wx-login": "正在连接服务器…",
    exchanging: "正在验证身份…",
    loading: "正在读取存档…",
  } as const;

  let onlineWs: DistrictWsClient | null = null;
  const closeOnlineWs = () => {
    onlineWs?.close();
    onlineWs = null;
  };
  wx.onShow(() => onlineWs?.reconnectNow());

  for (;;) {
    busy("正在连接服务器…");
    try {
      const me = await runLogin({ api, tokens, wxCode: () => platform.login!(), onPhase: (p) => busy(PHASE_TEXT[p]) });
      if (me.maintenance) {
        if (splash) {
          splash.stop();
          splash = undefined;
        }
        ensureUi().stage.setRoot(maintenanceScreen(me.maintenance));
        await new Promise<void>((done) => {
          startMaintenancePoll(api, () => done());
        });
        continue;
      }
      log(`登录成功 玩家 ${me.playerId} 第 ${me.state.day} 天`);
      report({ type: "login", ok: true, playerId: me.playerId, day: me.state.day });
      closeOnlineWs();
      onlineWs = new DistrictWsClient({
        url: "/ws",
        getToken: tokens.get,
        onSync: () => {},
        onEvent: () => {},
      });
      onlineWs.connect();

      let hudTop = (info.safeArea?.top ?? 0) + 4;
      let hudW = info.windowWidth;
      let menuBottom = 0;
      try {
        const r = wx.getMenuButtonBoundingClientRect();
        if (r.top > 0) hudTop = r.top;
        if (r.left > 0) hudW = Math.max(180, r.left - 44);
        menuBottom = r.bottom || 0;
      } catch {
        /* 无胶囊信息时仅按安全区 */
      }
      const bottom = info.safeArea ? Math.max(0, info.windowHeight - info.safeArea.bottom) : 0;
      const top = Math.max(info.safeArea?.top ?? 0, menuBottom) + 8;

      const tables = JSON.parse(sim.tables_json()) as Tables;
      const session = new DaySession({
        state: me.state,
        version: me.version,
        tables,
        sim,
        fetchImpl: bearerFetch(platform.fetch.bind(platform), tokens.get),
        onMaintenance: (info) => onMaintenance?.(info),
      });
      // 日历包（纪年日期、时代头条、合同开放期、明晚天气）：存档一变就用 wasm 重算，视图从 dayBundle() 读
      const refreshDayBundle = () => {
        const st = session.state;
        setDayBundle({
          view: dayInfoOf(sim, st, st.day),
          nextHol: nextHolidaysOf(sim, st, st.day, 1)[0] ?? null,
          tomorrowWx: dayInfoOf(sim, st, st.day + 1).info.weather,
        });
      };
      refreshDayBundle();
      session.onChange(refreshDayBundle); // 要排在 onChange(render) 之前注册
      const cash = new NumberTween(me.state.cash);
      let tab = 0;
      let panelOpen = false;
      let manageSub = -1;
      let shopSub = -1;
      let reportSub = -1;
      let company = me.companyName;
      const updateShare = () =>
        setShareTitle(company ? `我的代驾公司「${company}」，来比比谁开得好` : "夜猫代驾：来开一家属于你的代驾公司");
      updateShare();

      const hire = { deposit: true, training: false };
      let confirm: { title: string; body: string; yesText?: string; noText?: string; yes: () => void; no?: () => void } | null = null;
      const notice = unseenNotice(platform.storage, me.notice);
      if (notice) {
        confirm = {
          title: "官方公告",
          body: notice.text,
          yesText: "知道了",
          noText: "关闭",
          yes: () => markNoticeSeen(platform.storage, notice.id),
          no: () => markNoticeSeen(platform.storage, notice.id),
        };
      }
      let prompt: { title: string; body: string; value: string; maxLength: number; resolve: (v: string | null) => void } | null = null;
      let toastText: string | null = null;
      let toastTimer: ReturnType<typeof setTimeout> | null = null;
      let lastScreen = "";
      let reportedKey = "";
      let settle: SettleView | null = null;
      let settleWeekly: WeeklySummaryCard | null = null;
      let ad: { phase: "ready" | "running"; tips: string[]; secs: number; resolve: (claimed: boolean) => void } | null = null;
      let adTimer: ReturnType<typeof setInterval> | null = null;
      let lastAdFirstTip: string | undefined;
      let resolveNight: () => void = () => {};
      let starting = false;

      const showToast = (t: string) => {
        toastText = t;
        if (toastTimer) clearTimeout(toastTimer);
        toastTimer = setTimeout(() => ((toastText = null), render()), 1800);
        render();
      };

      let env: NightEnv = await buildNightEnv(gfx, screen, dpr, info, sim, session.state, splash);
      if (splash) {
        splash.setStatus("准备就绪", 1.0);
        await splash.finish(); // 开屏动画播完这一轮再进主界面
        splash = undefined;
      }
      const uiStage = ensureUi();
      const doResetSave = async () => {
        try {
          const res = await api.reset();
          session.chronicleSeen = false;
          session.adopt(res.state, res.version);
          settle = null;
          settleWeekly = null;
          tab = 0;
          panelOpen = false;
          manageSub = shopSub = reportSub = -1;
          lastScreen = "";
          if ((res.state.mapSeed ?? 0) !== env.mapSeed) {
            env.stage.dispose?.();
            env = await buildNightEnv(gfx, screen, dpr, info, sim, session.state);
          }
          showDayBackdrop();
          showToast("新公司已开张，新城市地图已就绪！");
        } catch (e) {
          showToast(`重开失败：${(e as Error).message}`);
        }
      };

      const askReset = () => {
        confirm = {
          title: "重开一家新公司？",
          body: "本局已经结束，确认后将保留你的账号和公司名，生成全新城市地图从第 1 天重新开张。",
          yesText: "立即重开",
          noText: "再看看战报",
          yes: () => void doResetSave(),
        };
        render();
      };

      const render = () => {
        if (ad) {
          uiStage.stage.setRoot(
            adTipsRoot(
              { top, bottom, phase: ad.phase, tips: ad.tips, secs: ad.secs },
              { onStart: () => startAd(), onCancel: () => endAd(false) },
            ),
          );
          return;
        }
        if (settle) {
          uiStage.stage.setRoot(
            settleRoot(settle, { top, bottom, scrollY: (id) => uiStage.stage.scrollY(id), weekly: settleWeekly }, {
              onContinue: () => {
                const isEnded = !!session.state.bankrupt;
                settle = null;
                settleWeekly = null;
                uiStage.stage.resetScroll("settle-scroll");
                lastScreen = "";
                if (isEnded) askReset();
                else render();
              },
            }),
          );
          return;
        }
        const key = `${session.screen.k}:${panelOpen ? "panel" : "home"}:${session.state.day}:${session.state.morningQ.length}:${tab}:${manageSub}:${shopSub}:${reportSub}`;
        if (key !== lastScreen) {
          lastScreen = key;
          uiStage.stage.resetScroll("morning-scroll");
          uiStage.stage.resetScroll("page-scroll");
        }
        cash.to(session.state.cash, platform.now());
        if (key !== reportedKey) {
          reportedKey = key;
          report({ type: "day", screen: session.screen.k, panel: panelOpen, day: session.state.day, version: session.version });
        }
        const dui: DayUi = {
          review: JSON.parse(sim.review_json(JSON.stringify(session.state))) as unknown,
          tab,
          panelOpen,
          top,
          bottom,
          cash: cash.value,
          company,
          toast: toastText,
          scrollY: (id) => uiStage.stage.scrollY(id),
          manageSub,
          shopSub,
          reportSub,
          hire,
          confirm: confirm ? { title: confirm.title, body: confirm.body, yesText: confirm.yesText, noText: confirm.noText } : null,
          prompt: prompt ? { title: prompt.title, body: prompt.body, value: prompt.value } : null,
        };
        uiStage.stage.setRoot(
          dayRoot(session, dui, {
            onPick,
            onBuff: (i) => run({ type: "pickBuff", i }),
            onReset: askReset,
            onTab: (i) => ((tab = i), render()),
            onOpenPanel: () => ((panelOpen = true), render()),
            onClosePanel: () => ((panelOpen = false), (manageSub = shopSub = reportSub = -1), render()),
            onNight: () => {
              if (starting) return;
              starting = true;
              resolveNight();
            },
            onManageSub: (i) => ((manageSub = i), render()),
            onShopSub: (i) => ((shopSub = i), render()),
            onReportSub: (i) => ((reportSub = i), render()),
            onRename: () => void rename(),
            onPrompt: (ok) => finishPrompt(ok),
            onHireOpt: (k) => ((hire[k] = !hire[k]), render()),
            onCmd: (cmd) => run(cmd),
            onBuy: (cmd, name, cost) => ask(cmd, name, cost),
            onConfirm: (yes) => {
              const c = confirm;
              confirm = null;
              if (yes) c?.yes();
              else c?.no?.();
              render();
            },
          }),
        );
      };

      const askText = (title: string, body: string, initial: string, maxLength: number) =>
        new Promise<string | null>((resolve) => {
          prompt = { title, body, value: initial, maxLength, resolve };
          wx.showKeyboard({ defaultValue: initial, maxLength, multiple: false, confirmHold: false, confirmType: "done" });
          render();
        });
      const finishPrompt = (ok: boolean) => {
        const p = prompt;
        if (!p) return;
        prompt = null;
        try {
          wx.hideKeyboard({});
        } catch {
          /* 键盘已收起 */
        }
        p.resolve(ok ? p.value.trim() : null);
        render();
      };
      wx.onKeyboardInput((e) => {
        if (prompt) {
          prompt.value = e.value;
          render();
        }
      });
      wx.onKeyboardConfirm((e) => {
        if (prompt) {
          prompt.value = e.value;
          finishPrompt(true);
        }
      });

      const endAd = (claimed: boolean) => {
        if (adTimer) clearInterval(adTimer);
        adTimer = null;
        const a = ad;
        ad = null;
        a?.resolve(claimed);
        render();
      };
      const startAd = () => {
        const a = ad;
        if (!a || a.phase === "running") return;
        a.phase = "running";
        a.secs = 0;
        render();
        void api.adStart().catch(() => {}).then(() => {
          if (ad !== a) return;
          const t0 = platform.now();
          adTimer = setInterval(() => {
            if (ad !== a) return;
            a.secs = (platform.now() - t0) / 1000;
            render();
            if (a.secs < AD_SECONDS) return;
            if (adTimer) clearInterval(adTimer);
            adTimer = null;
            api.adClaim().then(
              () => endAd(true),
              () => {
                showToast("没领到，请再试一次");
                endAd(false);
              },
            );
          }, 250);
        });
      };
      const runAdTips = () =>
        new Promise<boolean>((resolve) => {
          const tipsPicked = pickAdTips(AD_TIP_COUNT, Math.random, lastAdFirstTip);
          lastAdFirstTip = tipsPicked[0];
          ad = { phase: "ready", tips: tipsPicked, secs: 0, resolve };
          render();
        });

      const rename = async () => {
        const v = await askText("改公司名", "2–8 个字，汉字、字母、数字", company ?? "", 8);
        if (v === null || v === "" || v === company) return;
        try {
          await api.setName(v);
          company = v;
          updateShare();
          showToast("改好了");
        } catch (e) {
          const code = e instanceof ApiError ? e.code : "";
          showToast(
            code === "bad_name"
              ? "这个名字不能用：2–8 个字，汉字字母数字，不能含敏感词"
              : code === "wx_unavailable"
                ? "暂时无法检查名字，请稍后再试"
                : "改名失败，请重试",
          );
        }
        render();
      };

      const CMD_ERR_TEXT: Record<string, string> = {
        not_enough_cash: "现金不足",
        bad_event: "该事件今天已处理",
        bad_lawsuit: "该官司已处理",
        bad_driver: "司机状态已变化",
        op_locked: "该运营手段暂未解锁",
        ads_full: "今日广告次数已满",
        recruit_full: "今日招聘广告已满",
        bankrupt: "公司已破产",
      };

      const run = (cmd: Command) => {
        const r = session.apply(cmd);
        if (!r.ok) showToast(CMD_ERR_TEXT[r.error] ?? r.error);
      };
      const ask = (cmd: Command, name: string, cost: number) => {
        const warn = lowCashWarning(session.state, tables, name, cost);
        if (!warn) return run(cmd);
        confirm = { title: "钱可能不够", body: warn, yes: () => run(cmd) };
        render();
      };
      const onPick = (i: number) => {
        const k = session.screen.k;
        if (k === "chapterIntro") run({ type: "ackChapter" });
        else if (k === "review") run({ type: "reviewAck" });
        else if (k === "chronicle") session.ackChronicle(); // 大事记只看一次，下一屏是跳年页
        else if (k === "jump") run({ type: "ackJump" });
        else if (k === "bankrupt") {
          if (i === 0) run({ type: "restartChapter" });
          else if (i === 1) run({ type: "acceptBankrupt" });
          else askReset();
          return;
        } else run({ type: "pickCard", choice: i });
      };

      session.onChange(render);
      uiStage.onFrame((now) => {
        if (cash.active) {
          cash.step(now);
          render();
        }
      });

      let daySnap: Snapshot;
      let lastHomeT = 0;
      let dayOwner: "ui" | "map" | null = null;
      uiStage.setDayRouter({
        down(x, y) {
          const canDragHome = !panelOpen && session.screen.k === "manage" && !settle && !ad && !confirm && !prompt;
          const stageBox = uiStage.stage.rectOf("home-stage");
          const inStage = stageBox !== null && x >= stageBox.x && x < stageBox.x + stageBox.w && y >= stageBox.y && y < stageBox.y + stageBox.h;
          dayOwner = canDragHome && inStage && !uiStage.stage.hits(x, y) ? "map" : "ui";
          if (dayOwner === "map") env.homeTouch.down(x, y);
          else uiStage.stage.down(x, y, platform.now());
        },
        move(x, y) {
          if (dayOwner === "map") env.homeTouch.move(x, y);
          else if (dayOwner === "ui") uiStage.stage.move(x, y, platform.now());
        },
        up(x, y) {
          if (dayOwner === "map") env.homeTouch.up();
          else if (dayOwner === "ui") uiStage.stage.up(x, y, platform.now());
          dayOwner = null;
        },
        cancel() {
          if (dayOwner === "map") env.homeTouch.up();
          else if (dayOwner === "ui") uiStage.stage.cancel();
          dayOwner = null;
        },
      });
      const showDayBackdrop = () => {
        env.driver.newNight(session.state, { ownedSlots: [], fareBonusPct: 0 }, 1);
        daySnap = { ...env.driver.snapshot(), dark: 0, t: DAY_BACKDROP_T };
        env.stage.ensureSeason(daySnap.season);
        env.stage.renderer.ambient = true;
        env.stage.renderer.startNight(daySnap.season, daySnap.wx);
        lastHomeT = 0;
        uiStage.setBackdrop((now) => {
          const dt = lastHomeT ? Math.min(100, now - lastHomeT) : 0;
          lastHomeT = now;
          env.homeScrollX.step(dt);
          env.homeScrollY.step(dt);
          const fit = computeMapFit({
            ...env.lay.input,
            scrollX: env.homeScrollX.x,
            scrollY: env.homeScrollY.x,
          });
          env.stage.draw(now, daySnap, null, 1, fit);
        });
      };
      showDayBackdrop();
      render();

      let pendingStart = false;
      let maintenanceInfo: { text: string; until: number | null } | null = null;
      onMaintenance = (info) => {
        maintenanceInfo = info;
        resolveNight();
      };
      for (;;) {
        if (!pendingStart) await new Promise<void>((done) => (resolveNight = done));
        if (maintenanceInfo) break;
        pendingStart = false;
        await session.flush();
        if (maintenanceInfo) break;
        try {
          uiStage.setBackdrop(null);
          const res = await runNightOnce({ sim, env, ui: uiStage, api, session, tables, top, bottom, hudTop, hudW });
          settle = settleView(res.summary, res.weather, { insurance: tables.insurance });
          settleWeekly = buildWeeklySummary(sim, session.state);
          uiStage.stage.resetScroll("settle-scroll");
        } catch (e) {
          uiStage.setNight(false, null);
          log("开夜失败：", (e as Error).message);
          report({ type: "night", phase: "error", error: (e as Error).message });
          if (e instanceof ApiError && e.status === 503 && e.code === "maintenance") {
            break;
          } else if (e instanceof ApiError && e.code === "night_running") {
            try {
              const fin = await api.settleRunningNight(e.body);
              session.adopt(fin.result.state, fin.version);
              showToast("上一晚已补结算，再点「开工」开始今晚");
            } catch (e2) {
              showToast(`无法结算上一晚：${(e2 as Error).message}`);
            }
          } else if (e instanceof ApiError && e.code === "no_charges") {
            if (await runAdTips()) {
              showToast("领到 1 晚，马上开工");
              pendingStart = true;
              starting = true;
            }
          } else if (e instanceof ApiError && e.status === 426) {
            showToast("游戏版本和服务器不一致，暂时不能开工，请更新后再试");
          } else {
            showToast(`无法开工：${(e as Error).message}`);
          }
        } finally {
          showDayBackdrop();
          panelOpen = false;
          starting = pendingStart;
          lastScreen = "";
          render();
        }
      }
      onMaintenance = null;
      closeOnlineWs();
      if (maintenanceInfo) {
        ensureUi().stage.setRoot(maintenanceScreen(maintenanceInfo));
        await new Promise<void>((done) => {
          startMaintenancePoll(api, () => done());
        });
        continue;
      }
    } catch (e) {
      closeOnlineWs();
      if (splash) {
        splash.stop();
        splash = undefined;
      }
      const text = e instanceof LoginError ? e.message : "登录失败，请重试";
      log("登录失败：", (e as Error).message);
      report({ type: "login", ok: false, error: (e as Error).message });
      await new Promise<void>((retry) => ensureUi().stage.setRoot(loginScreen({ kind: "error", text, onRetry: retry })));
    }
  }
}
