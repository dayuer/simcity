// 代驾剧本入口（从首页进来，平台已经注册）：离线单机的完整循环——开场 → 晨间卡/经营页（弹窗） → 夜晚 → 结算（弹窗） → 又一个白天。
// 联网后白天命令改走 /api/daijia/cmd（b9 的 API 层），现在先走 WASM 的 apply_command_json。

// @ts-ignore vite 的 ?raw 导入：演示 / 截图模式没有后端时用仓库里这份配置
import demoCityConfig from "../../../platform/config/city.jsonc?raw";
import demoGameConfig from "../config/daijia.jsonc?raw";
import { ApiError, GameApi, type Command, type MeResp, type NightSummary, type Snapshot, type State } from "./core/api";
import {
  formatMaintenanceUntil,
  markNoticeSeen,
  startMaintenancePoll,
  unseenNotice,
} from "./core/opsNotice";
import { renderLoginScreen, renderSettingsSheet, startSessionOrLogin } from "./api/login";
import { chronicleSeen, markChronicleSeen, resetChronicleSeen } from "./screens/chronicle";
import type { Review } from "./core/api/gen";
import type { WasmSim } from "./core/night/driver";
import { WasmDriver, cityJsonOf } from "./core/night/driver";
import { NightController } from "./core/night/controller";
import { isMaintenance, submitNight } from "./core/night/submit";
import { H, MH, MW, parseCity, TS, W, type CityData, type CityLayers } from "../../../platform/web/src/city/city";
import { buildCityHD } from "../../../platform/web/src/city/cityHD";
import { NightRenderer } from "./render/frame";
import { EDGE_MARGIN_TILES } from "../../../platform/web/src/city/mapFit";
import { DayCmdQueue } from "./core/day/api";
import { buildDriverDialogItems } from "./core/day/driverEvents";
import { buildLawsuitDialogItems } from "./core/day/lawsuit";
import { buildPlatformDialogItems } from "./core/day/platform";
import { allyPanelView, allyPartners, renderAllyPanel } from "./hud/allyPanel";
import { ledgerPanelView, renderLedgerPanel } from "./hud/ledgerPanel";
import { screenFor } from "./core/day/flow";
import { shiftSuggestion } from "./core/day/schedule";
import { BoardDom, boardView } from "./day/board";
import { MorningDom, morningView } from "./day/morning";
import { ProcureDom, procureView } from "./day/procure";
import { installGameplayConfig, stashGameConfigJsonc } from "./core/simConfig";
import { dayInfoOf, nextHolidaysOf, setDayBundle } from "./core/day/dayInfo";
import { SEASON_NAMES } from "./core/day/date";
import { effectiveFarePlan, farePlanExamples, fareTierText, hireCostOf, incomeMult, nightFixedCost, type Tables } from "./core/day/tables";
import { SettleDom, settleView } from "./summary/settle";
import { renderWeeklyReport, weeklyReportView } from "./summary/weekly";
import { shareReviewCard, shareSettleCard } from "./share";
import { titleOf } from "./day/board";
import { batchContinues, clearGame, loadGame, nightSeedOf, recordWeekNight, saveGame, weekLogFromState, type Save } from "./core/save";
import { audio } from "./audio";
import { createDrawContext, type GfxKind } from "../../../platform/web/src/gfx";
import { installAudioUi, renderAudioSettings } from "./audio/ui";
import { closeSheet, el, keepScroll, openSheet } from "../../../platform/web/src/ui/sheet";
import {
  buildCashRunwayWarningItem,
  callPanelView,
  createPanelTabs,
  createRibbonHeader,
  dashboardView,
  renderDashboardPanel,
  computeMapFit,
  mapToScreen,
  DialogQueue,
  focusPanelView,
  MapMarkersLayer,
  NightHudController,
  preNightHudView,
  renderDispatcherDialog,
  renderOpsPanel,
  renderPlatformPanel,
  renderPreNightHud,
  renderRankPanel,
  renderReportsPanel,
  renderShopPanel,
  renderTurfPanel,
  renderZoneCallPanel,
  renderZoneFocusPanel,
  zoneSlots,
  type DialogItem,
  type ShopTab,
  type ZoneMarker,
} from "./hud";
import { dispatchPanelView, renderDispatchPanel } from "./hud/dispatchPanel";
import { pickAdTips } from "./day/adTips";
import { defaultWsUrl, DistrictWsClient, type WsClientState } from "./core/api/ws";
import {
  challengeTurf,
  DistrictSheetDom,
  DistrictStore,
  DISTRICT_LOCKED_TEXT,
  fetchDistrict,
  isDistrictUnlocked,
  markReportsRead,
  renderRankTab,
  renderReportsTab,
  ReportModalDom,
  syncRivalRiders,
  type DistrictTab,
  type ReportView,
  type RivalRider,
  type TurfView,
} from "./district";

document.title = "夜鹰代驾";
const mapStage = document.getElementById("mapStage")!;
const mapSlot = document.getElementById("mapSlot")!;
const cv = document.getElementById("cv") as HTMLCanvasElement;
/** `?gfx=gl|2d` 强制选绘制后端，方便对照和排查；不写就自动（优先 WebGL）。 */
const gfxForce: GfxKind | undefined = (() => {
  const v = new URLSearchParams(location.search).get("gfx");
  return v === "gl" || v === "2d" ? v : undefined;
})();
const outskirtsCv = document.getElementById("outskirts") as HTMLCanvasElement;
const outskirtsDark = document.getElementById("outskirtsDark")!;
const mapMarkersEl = document.getElementById("mapMarkers")!;
const nightFloatsEl = document.getElementById("nightFloats")!;
const hudTop = document.getElementById("hudTop")!;
const hudMid = document.getElementById("hudMid")!;
const hudDialog = document.getElementById("hudDialog")!;
const hudBottom = document.getElementById("hudBottom")!;
const toastEl = document.getElementById("toast")!;

const hhmm = (t: number) => {
  const m = Math.floor(t) % 1440;
  return String(Math.floor(m / 60)).padStart(2, "0") + ":" + String(m % 60).padStart(2, "0");
};
const fmtY = (n: number) => (n < 0 ? "-¥" : "¥") + Math.abs(Math.round(n)).toLocaleString("en-US");

/** 演示 / 截图模式（?auto ?end ?shot ?day）：不起后端也能开局，看的是同一份配置。 */
function isDemoMode(): boolean {
  const p = new URLSearchParams(location.search);
  return p.has("auto") || p.has("end") || p.has("shot") || p.has("day");
}

async function loadSim(): Promise<WasmSim> {
  // 浏览器用 web 胶水；Node 测试环境会走别的入口，不进这里
  const mod = await import("./wasm/web/daijia.js");
  await mod.default();
  // wasm 没有内置默认数值。正式模式从服务器取两份配置（城市 + 剧本）并核对合成哈希；
  // 演示 / 截图模式没有后端，直接用仓库里这两份（和服务器发的是同一对文件）
  configHash = isDemoMode() ? mod.install_config(demoCityConfig, demoGameConfig) : await installGameplayConfig(mod);
  if (isDemoMode()) stashGameConfigJsonc(demoGameConfig);
  return mod as unknown as WasmSim;
}

interface Night {
  layers: CityLayers;
  renderer: NightRenderer;
  controller: NightController;
}

let cur: Night | null = null;
let lotsMeta: { name: string; z: string }[] = [];
let tables: Tables | null = null;
let mod: WasmSim | null = null;
/** 当前装进 wasm 的玩法配置哈希（开夜时带给服务器核对）。 */
let configHash: string | undefined;

/** 当前存档（标题屏之后一直有）。 */
let save: Save = { state: null as unknown as State, saveSeed: 1 };
/** 联网模式下的服务端存档版本号；null 表示离线单机。 */
let onlineVersion: number | null = null;
/** 玩家公司名（仅用于分享图等展示，不暴露个人标识）。 */
let companyName: string | null = null;
/** 夜晚储备数（来自 /api/me；离线时取配置里的上限）。 */
let nightCharges = 0;
/** 下一次回复 1 晚储备的 Unix 毫秒时间戳。 */
let nextChargeAt: number | null = null;
/** 「跑完 ×N」剩余连跑晚数。 */
let batchRemaining = 0;
/** 今晚开局现金（用于 HUD 显示「今晚 +¥x」）。 */
let nightStartCash = 0;
/** 「买完只剩……」确认要买的动作。 */
let pendingBuy: (() => void) | null = null;
/** 开局卡选完后的第一次经营页标题是「开张前的准备」（原型的 showManage(first)）。 */
let manageFirstShot = false;

const districtStore = new DistrictStore();
let districtWs: DistrictWsClient | null = null;
let districtWsState: WsClientState = "idle";
let districtOpen = false;
let districtTab: DistrictTab = "turfs";
let districtBusySlot: number | null = null;
let districtNotice: { text: string; ok: boolean } | null = null;
let reportOpen = false;
let reportBusy = false;
let reportError: string | null = null;
let roadTiles: number[] = [];
let rivalRiders: RivalRider[] = [];
let backdropRenderer: NightRenderer | null = null;
let backdropSnap: Snapshot | null = null;
let backdropRaf = 0;
let cityData: CityData | null = null;

// 地图固定（不能拖）：横向铺满，纵向缩放可以和横向不同（见 computeMapFit）
let mapScale = 1;
let mapScaleY = 1;
let mapDisplayW = W;
let mapDisplayH = H;
let mapOffsetX = 0;
let mapOffsetY = 0;

const dialogQueue = new DialogQueue();
installAudioUi(document, audio);
dialogQueue.onShow = (it) => {
  if (it.kind === "stolen") audio.play("stolen");
  else if (it.kind === "cashWarning") audio.play("cashWarn");
};
// 配音：对话框成为屏幕上正在显示的那个时才出声（排在后面的不抢着说话）
dialogQueue.onHead = (it) => audio.dialogVoice(it);
const mapMarkersLayer = new MapMarkersLayer();
const nightHud = new NightHudController();
nightHud.setDialogHeadListener((it) => audio.dialogVoice(it));
let toastTimer: number | null = null;

function showToast(msg: string) {
  toastEl.textContent = msg;
  toastEl.hidden = false;
  if (toastTimer !== null) window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    toastEl.hidden = true;
  }, 2200);
}

function applyMapTransform() {
  // 地图画布铺满整个可视窗口：城市本体对齐 mapOffset，四周按需要外扩 worldMargin 格（同一套 4 倍画风续上）
  updateWorldMargin();
  const m = worldMargin * TS * mapScale;
  cv.style.width = `${mapDisplayW + 2 * m}px`;
  cv.style.height = `${mapDisplayH + 2 * m}px`;
  cv.style.left = `${mapOffsetX - m}px`;
  cv.style.top = `${mapOffsetY - m}px`;
  mapMarkersLayer.reposition(mapOffsetX, mapOffsetY, mapScale, mapScaleY);
}

/** 城市四周要外扩几格才能铺满可视窗口（多留 2 格，车在画面外出现 / 消失）。 */
let worldMargin = EDGE_MARGIN_TILES;
function updateWorldMargin() {
  outskirtsCv.hidden = true;
  outskirtsDark.hidden = true;
  const vw = mapStage.clientWidth || window.innerWidth;
  const vh = mapStage.clientHeight || window.innerHeight;
  const tile = TS * mapScale;
  if (!(tile > 0)) return;
  const tx0 = Math.floor(-mapOffsetX / tile);
  const ty0 = Math.floor(-mapOffsetY / tile);
  const tx1 = Math.ceil((vw - mapOffsetX) / tile);
  const ty1 = Math.ceil((vh - mapOffsetY) / tile);
  const need = Math.max(0, -tx0, -ty0, tx1 - MW, ty1 - MH);
  const m = Math.min(40, Math.max(EDGE_MARGIN_TILES, need + 2));
  if (m === worldMargin) return;
  worldMargin = m;
  backdropRenderer?.rebuildWorld(m);
  cur?.renderer.rebuildWorld(m);
}
/** 原来的郊区层已经并进地图画布了，这里不用再同步。 */
function syncOutskirts(_season: string, _dark: number) {}

/** 地图舞台只占上下两条 HUD 之间的那块（#mapSlot 的上下边），左右铺满窗口。 */
const sideHudMq = window.matchMedia("(orientation: landscape) and (max-height: 540px)");
/** 地图舞台：竖屏铺满整个窗口（HUD 悬浮在上面）；横屏手机只占 HUD 右边那块。 */
function placeMapStage() {
  if (sideHudMq.matches) {
    const r = mapSlot.getBoundingClientRect();
    mapStage.style.top = "0px";
    mapStage.style.height = "100%";
    mapStage.style.left = `${Math.round(r.left)}px`;
    mapStage.style.right = "0px";
  } else {
    mapStage.style.top = "0px";
    mapStage.style.height = "100%";
    mapStage.style.left = "0px";
    mapStage.style.right = "0px";
  }
}

// 上下 HUD 的预留高度按实际内容定（任务卡多一行、窄屏折行都会变高），保证地图按真正露出来的区域算缩放，
// 6 个街区不会被看板压住。同一个屏幕尺寸下只增不减：白天的看板最高，算过一次之后夜里、对话框开合都不再变，地图不跳。
const hudTopArea = document.getElementById("hudTopArea")!;
const hudBotArea = document.getElementById("hudBotArea")!;
let reserveTop = 0;
let reserveBot = 0;
let reserveKey = "";
function fitHudReserves() {
  const key = `${window.innerWidth}x${window.innerHeight}`;
  if (key !== reserveKey) {
    reserveKey = key;
    reserveTop = 0;
    reserveBot = 0;
    document.documentElement.style.removeProperty("--hud-top");
    document.documentElement.style.removeProperty("--hud-bot");
  }
  const contentH = (area: HTMLElement) => {
    let h = 0;
    let n = 0;
    for (const ch of Array.from(area.children) as HTMLElement[]) {
      if (ch.hidden || ch.id === "hudDialog" || !ch.childElementCount) continue;
      if (getComputedStyle(ch).position === "absolute" || getComputedStyle(ch).display === "contents") continue;
      h += ch.getBoundingClientRect().height;
      n++;
    }
    return Math.ceil(h + Math.max(0, n - 1) * 6);
  };
  // 上限：上栏最多占屏高 34%、下栏 26%。内容再多也不再压缩地图（之前开工前的指标条把地图压到 0.4 倍）
  const top = Math.min(contentH(hudTopArea), Math.round(window.innerHeight * 0.34));
  const bot = Math.min(contentH(hudBotArea), Math.round(window.innerHeight * 0.26));
  const cssTop = hudTopArea.getBoundingClientRect().height;
  const cssBot = hudBotArea.getBoundingClientRect().height;
  let changed = false;
  if (top > Math.max(reserveTop, cssTop) + 1) {
    reserveTop = top;
    document.documentElement.style.setProperty("--hud-top", `${top}px`);
    changed = true;
  }
  if (bot > Math.max(reserveBot, cssBot) + 1) {
    reserveBot = bot;
    document.documentElement.style.setProperty("--hud-bot", `${bot}px`);
    changed = true;
  }
  if (changed) layout();
}
window.addEventListener("resize", () => fitHudReserves());

// 布局时缓存（每帧要用，不在动画帧里读 DOM 布局）
let slotTopInStage = 0;
let slotBottomInStage = 0;
let stageWidth = 0;
function layout() {
  placeMapStage();
  // 缩放和位置按「上下 HUD 之间露出来的那块」算（6 个街区落在里面），再换算到全屏舞台坐标
  const stageR = mapStage.getBoundingClientRect();
  const slotR = mapSlot.getBoundingClientRect();
  slotTopInStage = slotR.top - stageR.top;
  slotBottomInStage = slotR.bottom - stageR.top;
  stageWidth = stageR.width;
  const safeW = stageR.width;
  const safeTop = slotR.top - stageR.top;
  const fit = computeMapFit(safeW, slotR.height, W, H);
  mapScale = fit.scale;
  mapScaleY = fit.scale;
  mapDisplayW = fit.displayW;
  mapDisplayH = fit.displayH;
  mapOffsetX = fit.offsetX;
  mapOffsetY = fit.offsetY + Math.round(safeTop);
  applyMapTransform();
}
window.addEventListener("resize", () => layout());
new ResizeObserver(() => layout()).observe(mapSlot);

function updateDayHud(_st: State) {
  // 开工前 HUD 由 renderPreNightHud 驱动
}

// 夜里：地图每个动画帧画一次（两 tick 之间插值，顺滑）；HUD 每个 tick 更新一次。
let nightPrevSnap: Snapshot | null = null;
let lastZoneRefreshMin = -1;
let nightCurSnap: Snapshot | null = null;
let lastAccidentKey = "0";
function onNightFrame(n: Night, now: number) {
  const snap = nightCurSnap;
  if (!snap) return;
  n.renderer.setInterp(nightPrevSnap, n.controller.speed > 0 ? n.controller.subTick : 1);
  n.renderer.render(now, snap, snap.season, snap.wx, snap.dark, snap.car, null);
  syncOutskirts(snap.season, n.renderer.lastDark);
}

function onSnapshot(snap: Snapshot, n: Night, day: number) {
  if (nightCurSnap && nightCurSnap.tick !== snap.tick) nightPrevSnap = nightCurSnap;
  nightCurSnap = snap;
  // 一键跑完时同步推进几千个 tick：中间不画 HUD，收工时 onEnd 用最后一帧补画一次
  if (n.controller.skipping) return;
  audio.handleSnapshot(nightPrevSnap, snap);
  // 每 5 游戏分钟刷新一次商圈（冷却到点的要恢复成可点）；出了事故立刻插标记
  const minBucket = Math.floor(snap.t / 5);
  const accidentKey = `${snap.accidents.length}`;
  if (minBucket !== lastZoneRefreshMin || accidentKey !== lastAccidentKey) {
    lastZoneRefreshMin = minBucket;
    lastAccidentKey = accidentKey;
    renderNightZones();
  }
  nightHud.emitIncomeFloats(
    snap,
    nightFloatsEl,
    (d) => n.renderer.driverPos(d),
    mapOffsetX,
    mapOffsetY,
    mapScale,
    mapScaleY,
  );
  drawNightHud(snap, n, day);
}

/** 夜里顶栏、状态胶囊、拍板框和底部操作台。 */
function drawNightHud(snap: Snapshot, n: Night, day: number) {
  nightHud.render(
    { top: hudTop, mid: hudMid, dialog: hudDialog, bottom: hudBottom },
    snap,
    day,
    tables!,
    nightStartCash,
    n.controller.speed,
    {
      onSetSpeed: (sp) => {
        n.controller.setSpeed(sp);
        audio.setSkipping(sp >= 4); // 4X 加速时音乐不跟着快，主旋律先收掉
        onSnapshot(driverSnapshotOr(n, snap), n, day);
      },
      onFocusWaiting: (mapPos) => {
        // 地图固定不动：在等得最久的单那里闪一个定位圈
        const p = mapToScreen(mapPos.x, mapPos.y, mapOffsetX, mapOffsetY, mapScale, mapScaleY);
        const ping = document.createElement("span");
        ping.className = "map-ping";
        ping.style.left = `${Math.round(p.x)}px`;
        ping.style.top = `${Math.round(p.y)}px`;
        nightFloatsEl.append(ping);
        window.setTimeout(() => ping.remove(), 1600);
      },
      onSkipToEnd: () => {
        n.controller.skipToEnd();
      },
      onDecide: (choice) => {
        n.controller.send({ type: "decide", tick: n.controller.tickNow - 1, choice });
        n.controller.resume();
      },
    },
  );
}

function driverSnapshotOr(_n: Night, fallback: Snapshot): Snapshot {
  return activeNightDriver ? activeNightDriver.snapshot() : fallback;
}
let activeNightDriver: WasmDriver | null = null;

/** 应用一条白天命令并保存；联网时通过 DayCmdQueue 按版本号串行发 /api/daijia/cmd，409 冲突时用服务端存档覆盖。 */
const PURCHASE_CMDS = new Set(["hire", "train", "buyUpgrade"]);

function runCmd(cmd: Command): boolean {
  const out = JSON.parse(mod!.apply_command_json(JSON.stringify(save.state), JSON.stringify(cmd)));
  if (out.error) {
    audio.play("deny");
    return false;
  }
  if (PURCHASE_CMDS.has(cmd.type)) audio.play("purchase");
  else if (cmd.type === "pickBuff") {
    audio.play("fanfare");
    audio.say("buff_pick");
  }
  save.state = out.state;
  saveGame(save);
  if (dayQueue) {
    void dayQueue.enqueue(cmd);
  }
  return true;
}

/** 买东西前看一眼：钱刚够时会弹「买完只剩……」确认（原型的 showBuyConfirm）。 */
function buyWithConfirm(name: string, cost: number, extraNeed: number, buy: () => void, onCancel?: () => void) {
  const need = nightFixedCost(save.state, tables!) + extraNeed;
  if (cost > 0 && save.state.cash >= cost && save.state.cash - cost < need) {
    pendingBuy = buy;
    const sh = openSheet();
    sh.className = "sheet";
    sh.style.padding = "0";
    sh.style.background = "transparent";
    sh.style.border = "0";
    sh.style.boxShadow = "none";
    const confirmQ = new DialogQueue();
    confirmQ.enqueue({
      id: "buy-confirm",
      kind: "confirm",
      speaker: "调度员 小周",
      text: `老板，买「${name}」（${fmtY(cost)}）后账上只剩 ${fmtY(save.state.cash - cost)}，而今晚收工至少要付 ${fmtY(need)}（开着的运营手段）。万一今晚生意不好会亏空，确定要买吗？`,
      primaryLabel: "还是要买",
      secondaryLabel: "先不买",
      onPrimary: () => {
        const p = pendingBuy;
        pendingBuy = null;
        closeSheet();
        if (p) p();
        else showDayScreen();
      },
      onSecondary: () => {
        pendingBuy = null;
        closeSheet();
        if (onCancel) onCancel();
        else showDayScreen();
      },
    });
    const host = el("div", "");
    renderDispatcherDialog(host, confirmQ, () => {
      if (!confirmQ.isOpen()) {
        pendingBuy = null;
        closeSheet();
        if (onCancel) onCancel();
      }
    });
    sh.append(host);
    return;
  }
  buy();
}

let activeShopTab: ShopTab = "sys";

function openShopSheet() {
  const sh = openSheet();
  renderShopPanel(sh, procureView(save.state, tables!), save.state, activeShopTab, {
    onTab: (tab) => {
      activeShopTab = tab;
      openShopSheet();
    },
    onBuyUpgrade: (key) => {
      const u = tables!.ups.find((x) => x.key === key)!;
      buyWithConfirm(
        u.n,
        u.cost,
        0,
        () => {
          runCmd({ type: "buyUpgrade", key });
          openShopSheet();
        },
        openShopSheet,
      );
    },
    onHire: ({ deposit, training }) => {
      buyWithConfirm(
        "招一个司机",
        hireCostOf(save.state.take, tables!),
        0,
        () => {
          runCmd({ type: "hire", senior: false, deposit, training });
          openShopSheet();
        },
        openShopSheet,
      );
    },
    onRecruitAd: () => {
      buyWithConfirm(
        `投招募广告（${tables!.retention.recruitNights} 晚）`,
        tables!.retention.recruitCost,
        0,
        () => {
          runCmd({ type: "recruitAd" });
          openShopSheet();
        },
        openShopSheet,
      );
    },
    onHireSenior: ({ deposit, training }) => {
      buyWithConfirm(
        "招一个熟手司机",
        tables!.seniorHireCost,
        0,
        () => {
          runCmd({ type: "hire", senior: true, deposit, training });
          openShopSheet();
        },
        openShopSheet,
      );
    },
    onSetShift: (id, off) => {
      runCmd({ type: "setShift", driver: id, off });
      keepScroll(sh, openShopSheet);
    },
    onSetNoRemote: (id, on) => {
      runCmd({ type: "setDriverNoRemote", driver: id, on });
      keepScroll(sh, openShopSheet);
    },
    onSetTierTake: (tier, i) => {
      runCmd({ type: "setTierTake", tier, i });
      openShopSheet();
    },
    onRecommendEbike: () => {
      runCmd({ type: "recommendEbike", force: false });
      openShopSheet();
    },
    onTrain: (id) => {
      buyWithConfirm(
        "培训司机",
        300,
        0,
        () => {
          runCmd({ type: "train", driver: id });
          openShopSheet();
        },
        openShopSheet,
      );
    },
    onOpenManagerPost: () => {
      const cost = tables!.staff.managerSetupCost;
      buyWithConfirm(
        "开设司管岗位",
        cost,
        0,
        () => {
          runCmd({ type: "buyUpgrade", key: "manager" });
          openShopSheet();
        },
        openShopSheet,
      );
    },
    onHireManager: () => {
      const cost = tables!.staff.managerHireCost;
      buyWithConfirm(
        "再雇一名司管",
        cost,
        0,
        () => {
          runCmd({ type: "hireManager" });
          openShopSheet();
        },
        openShopSheet,
      );
    },
    onFireManager: () => {
      runCmd({ type: "fireManager" });
      keepScroll(sh, openShopSheet);
    },
    onSetCs: (n) => {
      const add = Math.max(0, n - save.state.staff.cs);
      if (add > 0) {
        buyWithConfirm(
          `加 ${add} 名客服`,
          add * tables!.staff.csHireCost,
          0,
          () => {
            runCmd({ type: "setCs", n });
            openShopSheet();
          },
          openShopSheet,
        );
        return;
      }
      runCmd({ type: "setCs", n });
      keepScroll(sh, openShopSheet);
    },
    onClose: () => {
      closeSheet();
      renderPreNightAll();
    },
  });
}

function openPlatformSheet() {
  const sh = openSheet();
  renderPlatformPanel(sh, save.state, tables!, {
    onSignChannel: (channel) => {
      runCmd({ type: "signChannel", channel });
      keepScroll(sh, openPlatformSheet);
    },
    onFormAlliance: (rivalId) => {
      runCmd({ type: "formAlliance", rival_id: rivalId });
      keepScroll(sh, openPlatformSheet);
    },
    onBreakAlliance: (rivalId) => {
      runCmd({ type: "breakAlliance", rival_id: rivalId });
      keepScroll(sh, openPlatformSheet);
    },
    onAcquireRival: (rivalId) => {
      runCmd({ type: "acquireRival", rival_id: rivalId });
      keepScroll(sh, openPlatformSheet);
    },
    onClose: () => {
      closeSheet();
      renderPreNightAll();
    },
  });
}

type BizTab = "dash" | "ledger" | "ops" | "dispatch" | "price" | "ally";

/** 经营面板：看板（核心指标）、账本（走势、热力图、财报）、活动（运营开关）、调度（策略/溢价上限）、价格方案，放在一个面板的页签里。 */
function openBizSheet(tab: BizTab = "dash") {
  const sh = openSheet();
  const tabBar = createPanelTabs(
    document,
    [
      { key: "dash", label: "看板" },
      { key: "ledger", label: "账本" },
      { key: "ops", label: "活动" },
      { key: "dispatch", label: "调度" },
      { key: "price", label: "价格方案" },
      // 结过盟才出现「盟友」页签
      ...(allyPartners(save.state).length > 0 ? [{ key: "ally", label: "盟友" }] : []),
    ],
    tab,
    (k) => openBizSheet(k as BizTab),
  );
  if (tab === "dispatch") {
    sh.className = "sheet px-panel hud-overlay-panel";
    sh.replaceChildren(createRibbonHeader(document, "经 营", () => closeSheet()), tabBar);
    const body = el("div", "hud-panel-body");
    renderDispatchPanel(body, dispatchPanelView(save.state, tables!), {
      onSetStrategy: (key) => {
        runCmd({ type: "setDispatchStrategy", key });
        keepScroll(sh, () => openBizSheet("dispatch"));
      },
      onSetSurgeCap: (pct) => {
        runCmd({ type: "setSurgeCap", pct });
        keepScroll(sh, () => openBizSheet("dispatch"));
      },
    });
    sh.append(body);
    return;
  }
  if (tab === "ally") {
    sh.className = "sheet px-panel hud-overlay-panel";
    sh.replaceChildren(createRibbonHeader(document, "经 营", () => closeSheet()), tabBar);
    const body = el("div", "hud-panel-body");
    renderAllyPanel(body, allyPanelView(save.state, tables!), () => openPlatformSheet());
    sh.append(body);
    return;
  }
  if (tab === "ledger") {
    sh.className = "sheet px-panel hud-overlay-panel";
    sh.replaceChildren(createRibbonHeader(document, "经 营", () => closeSheet()), tabBar);
    const body = el("div", "hud-panel-body");
    renderLedgerPanel(body, ledgerPanelView(save.state));
    sh.append(body);
    return;
  }
  if (tab === "dash") {
    const head = el("div", "");
    head.append(createRibbonHeader(document, "经 营", () => closeSheet()), tabBar);
    renderDashboardPanel(sh, dashboardView(save.state, tables!, reviewOf(save.state), save.weekLog), head);
    return;
  }
  if (tab === "ops") {
    renderOpsPanel(sh, save.state, tables!, {
      title: "经 营",
      tabBar,
      onToggleOp: (key) => {
        runCmd({ type: "toggleOp", key });
        keepScroll(sh, () => openBizSheet("ops"));
      },
      onSetPartnerRebate: (partner, i) => {
        runCmd({ type: "setPartnerRebate", i, partner });
        openBizSheet("ops");
      },
      onClose: () => {
        closeSheet();
        renderPreNightAll();
      },
    });
    return;
  }
  sh.className = "sheet px-panel hud-overlay-panel";
  sh.replaceChildren(createRibbonHeader(document, "经 营", () => closeSheet()), tabBar);
  const body = el("div", "hud-panel-body");
  const plans = tables!.farePlans;
  const activePlan = effectiveFarePlan(save.state, tables!);
  body.append(el("h3", "", "价格方案"), el("p", "sub", fareTierText(activePlan, tables!)));
  const planSeg = el("div", "seg");
  plans.forEach((p, i) => {
    const ex = farePlanExamples(p, tables!);
    const b = el("button", (save.state.farePlan ?? 1) === i ? "px-btn" : "px-btn-sec", `${p.n}（起步 ¥${p.base.join("/")} · ${ex.shortText} / ${ex.longText}）`);
    b.type = "button";
    b.dataset.action = "set-fare-plan";
    b.dataset.plan = String(i);
    b.addEventListener("click", () => {
      runCmd({ type: "setFarePlan", i });
      openBizSheet("price");
    });
    planSeg.append(b);
  });
  body.append(planSeg);
  sh.append(body);
}

function openOpsSheet() {
  openBizSheet("ops");
}

/** 树大招风威胁情报面板（DS-298）。 */
function openThreatSheet() {
  const sh = openSheet();
  sh.className = "sheet px-panel hud-overlay-panel";
  sh.replaceChildren(createRibbonHeader(document, "威 胁 情 报", () => closeSheet()));
  const body = el("div", "hud-panel-body");

  const st = save.state;
  const threat = st.threat ?? 0;
  let level = "低 · 安全";
  let toneClass = "pos";
  if (threat >= 0.6) {
    level = "高 · 极度危险（对手针对出招）";
    toneClass = "neg";
  } else if (threat >= 0.25) {
    level = "中 · 警戒（对手开始关注）";
    toneClass = "warn";
  }

  const overview = el("div", "px-panel", "");
  overview.style.padding = "10px";
  overview.style.marginBottom = "10px";
  overview.innerHTML = `
    <div style="font-size:14px;color:var(--amber);font-family:var(--f-disp);margin-bottom:6px">树大招风 · 威胁度指标</div>
    <div style="font-size:12px;color:var(--text);line-height:1.4">当前全城单量份额: <b class="num">${(st.playerShare * 100).toFixed(1)}%</b></div>
    <div style="font-size:12px;color:var(--text);line-height:1.4">综合威胁度指数: <b class="num ${toneClass}">${(threat * 100).toFixed(1)}%</b>（${level}）</div>
    <div style="font-size:11px;color:var(--dim);margin-top:6px;line-height:1.3">说明：单量份额越高、排名越靠前，同城对手与万象平台对你的敌意越强。威胁度 ≥ 60% 时，对手出招将精准针对你最赚钱的商圈并重金挖角拔尖司机。</div>
  `;
  body.append(overview);

  // 谁在盯你
  const hRivals = el("h3", "", "盯梢对手动向");
  body.append(hRivals);
  const activeRivals = (st.rivals ?? []).filter((r) => !r.acquired && !r.retired);
  if (activeRivals.length === 0) {
    body.append(el("p", "sub", "当前暂无活跃同城对手"));
  } else {
    for (const r of activeRivals) {
      const card = el("div", "px-panel rival-card");
      const styleName = r.style === "price" ? "价格屠夫" : r.style === "merchant" ? "商户关系户" : "服务口碑派";
      let statusTxt = "常规竞争巡视中";
      if (r.inPriceWar) statusTxt = "🔥 正在向我司发动价格战！";
      else if (r.priceWarCooldown > 0) statusTxt = `价格战休战中（余 ${r.priceWarCooldown} 晚）`;
      card.innerHTML = `
        <div class="rival-card-header">
          <span class="rival-card-name">${r.name}</span>
          <span class="rival-card-style">${styleName}</span>
        </div>
        <div style="font-size:11px;color:var(--text);margin-top:4px">
          份额: ${(r.share * 100).toFixed(1)}% · 车队: ${r.drivers}人 · 状态: ${statusTxt}
        </div>
      `;
      body.append(card);
    }
  }

  // 上一招/最新战役新闻
  const hNews = el("h3", "", "最近战役与动态情报");
  body.append(hNews);
  const newsList = (st.rivalNews ?? []).slice(0, 5);
  if (newsList.length === 0) {
    body.append(el("p", "sub", "暂无同城战报记录"));
  } else {
    for (const n of newsList) {
      const row = el("div", "px-panel", n);
      row.style.padding = "6px 8px";
      row.style.fontSize = "11px";
      row.style.marginBottom = "4px";
      body.append(row);
    }
  }

  sh.append(body);
}

/** 战报面板：战报、排行两个页签（都要先解锁片区）。 */
function openWarSheet(tab: "reports" | "rank" = "reports") {
  if (!isDistrictUnlocked(save.state)) {
    showToast(DISTRICT_LOCKED_TEXT);
    return;
  }
  const sh = openSheet();
  const tabBar = createPanelTabs(
    document,
    [
      { key: "reports", label: "战报" },
      { key: "rank", label: "排行" },
    ],
    tab,
    (k) => openWarSheet(k as "reports" | "rank"),
  );
  if (tab === "rank") {
    renderRankPanel(sh, {
      title: "战 报",
      tabBar,
      data: districtStore.data,
      myPlayerId: districtStore.myPlayerId,
      rivals: save.state.rivals,
      playerShare: save.state.playerShare,
      onClose: () => closeSheet(),
    });
    return;
  }
  renderReportsPanel(sh, {
    title: "战 报",
    tabBar,
    reports: districtStore.unreadReports,
    onCounterAttack: (rep) => {
      closeSheet();
      void handleCounterAttack(rep);
    },
    onMarkAllRead: () => {
      const maxId = districtStore.clearReports();
      if (maxId !== null) void markReportsRead(maxId).catch(() => {});
      openWarSheet("reports");
      renderPreNightAll();
    },
    onClose: () => closeSheet(),
  });
}

// 看广告补一晚：储备用完时看 30 秒广告，马上开下一晚。
// 计时以服务器为准（/api/ad/start → 满 30 秒 /api/ad/claim）；离线试玩只在本地 +1。
// 现在放的是一个广告位，每次随机抽几条经营代驾公司的小知识轮播（文案在 day/adTips.ts）；接真广告平台时只换这块内容。
const AD_SECONDS = 30;
const AD_TIP_COUNT = AD_SECONDS / 6;
let lastAdFirstTip: string | undefined;
let adTimer: number | null = null;
function openAdSheet() {
  const sh = openSheet();
  sh.replaceChildren();
  const title = el("h2", "", "广告 · 看完马上开下一晚");
  const box = el("div", "ad-slot px-panel");
  const tips = pickAdTips(AD_TIP_COUNT, Math.random, lastAdFirstTip);
  lastAdFirstTip = tips[0];
  const tip = el("p", "ad-tip", tips[0]!);
  box.append(el("div", "ad-tag", "广告位"), tip);
  const bar = el("div", "ad-bar");
  const fill = el("i", "");
  bar.append(fill);
  const left = el("p", "sub ad-left", `${AD_SECONDS} 秒后可领取`);
  const close = el("button", "px-btn-sec", "不看了");
  close.addEventListener("click", () => {
    if (adTimer !== null) window.clearInterval(adTimer);
    adTimer = null;
    closeSheet();
  });
  sh.append(title, box, bar, left, el("div", "choice"));
  sh.lastElementChild!.append(close);

  const t0 = Date.now();
  let started: Promise<unknown> = Promise.resolve();
  if (onlineVersion !== null && gameApi) started = gameApi.adStart().catch(() => {});
  if (adTimer !== null) window.clearInterval(adTimer);
  adTimer = window.setInterval(() => {
    const secs = (Date.now() - t0) / 1000;
    fill.style.width = `${Math.min(100, (secs / AD_SECONDS) * 100)}%`;
    tip.textContent = tips[Math.min(tips.length - 1, Math.floor(secs / 6))]!;
    left.textContent = secs < AD_SECONDS ? `${Math.ceil(AD_SECONDS - secs)} 秒后可领取` : "正在领取…";
    if (secs < AD_SECONDS) return;
    window.clearInterval(adTimer!);
    adTimer = null;
    void started.then(() => claimAdNight());
  }, 250);
}

async function claimAdNight() {
  try {
    if (onlineVersion !== null && gameApi) {
      const out = await gameApi.adClaim();
      nightCharges = out.nightCharges;
      nextChargeAt = out.nextChargeAt;
    } else {
      nightCharges = Math.max(1, nightCharges);
    }
  } catch {
    closeSheet();
    showToast("广告没看完，没领到，请再试一次");
    renderPreNightAll();
    return;
  }
  closeSheet();
  showToast("领到 1 晚，马上开工");
  void startNight();
}

/** 经营看板：用户数、司机时薪、丢单率……每个数配一句话说明它代表什么。 */
function openDashboardSheet() {
  openBizSheet("dash");
}

function openCompanySheet() {
  const sh = openSheet();
  const bv = boardView(save.state, tables!, {
    companyName,
    charges: nightCharges,
    stolenReports: [],
  });
  sh.append(
    el("h2", "", bv.companyName),
    el("p", "sub", `${bv.title} · ${bv.dayLabel}`),
    el("p", "", `收益倍率：${bv.mult}`),
    el("p", "sub", `司机 ${save.state.drivers.length} 人 · 今晚固定开销 ${fmtY(bv.fixedCost)}`),
  );
  renderAudioSettings(sh, audio);
  const ch = el("div", "choice");
  if (onlineVersion !== null && gameApi) {
    const setBtn = el("button", "px-btn", "账号与设置");
    setBtn.addEventListener("click", () => showSettingsScreen());
    ch.append(setBtn);
  }
  const closeBtn = el("button", "px-btn-sec", "关闭");
  closeBtn.addEventListener("click", () => closeSheet());
  ch.append(closeBtn);
  sh.append(ch);
}

function openChapterSheet() {
  // 历史线任务 8：章头 = 第 N 章 · 章名 + 评级目标逐行 + 名号
  const st = save.state;
  const chDef = st.ch < tables!.chapters.length ? tables!.chapters[st.ch] : null;
  const sh = openSheet();
  sh.append(el("h2", "", chDef ? `第 ${chDef.n} 章 · ${chDef.t}` : tables!.freePlay.t));
  const cmpText = (c: "lt" | "gt") => (c === "lt" ? "低于" : "高于");
  for (const g of chDef?.goals ?? []) {
    sh.append(el("p", "", `${tables!.metrics[g.metric]?.n ?? g.metric} ${cmpText(g.cmp)} ${g.v}`));
  }
  if (!chDef?.goals.length) sh.append(el("p", "", "自由经营，没有评级目标。"));
  sh.append(el("p", "sub", `第 ${st.day} 晚 · ${titleOf(st, tables!)}`));
  const closeBtn = el("button", "px-btn-sec", "关闭");
  closeBtn.addEventListener("click", () => closeSheet());
  sh.append(closeBtn);
}

function confirmBatchNight(count: number) {
  const sh = openSheet();
  sh.append(
    el("h2", "", `连跑 ${count} 晚`),
    el("p", "", "拍板全按默认处理，自动调度并连续跑完这几晚。确认开始吗？"),
  );
  const ch = el("div", "choice");
  const ok = el("button", "px-btn", `确认跑完 ×${count}`);
  ok.addEventListener("click", () => {
    closeSheet();
    batchRemaining = Math.max(0, count - 1);
    void startNight(true);
  });
  const no = el("button", "px-btn-sec", "先不跑");
  no.addEventListener("click", () => closeSheet());
  ch.append(ok, no);
  sh.append(ch);
}

/** 今天已经答过排班建议（照常上也别反复弹；一天只问一次）。 */
const shiftSuggestDone = new Set<number>();

function buildPreNightDialogItems(): DialogItem[] {
  const st = save.state;
  const items: DialogItem[] = [];

  for (const rep of districtStore.unreadReports.filter((r) => r.won)) {
    items.push({
      id: `stolen-${rep.id}`,
      kind: "stolen",
      text: `老板，${rep.slotName}刚被 ${rep.attackerName} 抢走了！要不要立刻派人抢回来？`,
      primaryLabel: "抢回来",
      secondaryLabel: "先记着",
      onPrimary: () => {
        void handleCounterAttack(rep);
      },
      onSecondary: () => {
        const maxId = districtStore.clearReports(rep.id > 0 ? rep.id : undefined);
        if (maxId !== null) void markReportsRead(maxId).catch(() => {});
      },
    });
  }

  if (screenFor(st).k === "card") {
    const cvData = morningView(st, tables!, reviewOf(st), st.prevM);
    if (cvData.options && cvData.options.length >= 2) {
      items.push({
        id: `card-${st.day}-${cvData.title}`,
        kind: "morningCard",
        text: `老板，${cvData.text}`,
        primaryLabel: cvData.options[0]!,
        secondaryLabel: cvData.options[1]!,
        tertiaryLabel: cvData.options[2],
        onPrimary: () => {
          runCmd({ type: "pickCard", choice: 0 });
          renderPreNightAll();
        },
        onSecondary: () => {
          runCmd({ type: "pickCard", choice: 1 });
          renderPreNightAll();
        },
        onTertiary: cvData.options[2]
          ? () => {
              runCmd({ type: "pickCard", choice: 2 });
              renderPreNightAll();
            }
          : undefined,
      });
    }
  }

  // 排班建议（rw-spec §12 2.5）：冷夜/淡季单少、人又富余时，小周建议让谁歇一晚
  const suggest = screenFor(st).k === "manage" ? shiftSuggestion(st, tables!) : null;
  if (suggest) {
    if (!shiftSuggestDone.has(st.day)) items.push({
      id: `shift-${st.day}`,
      kind: "understaffed",
      text: `老板，今晚单少，${suggest.name} 这两天也累了。让他歇一晚，养养精神？`,
      primaryLabel: "让他休",
      secondaryLabel: "照常上",
      onPrimary: () => {
        shiftSuggestDone.add(st.day);
        runCmd({ type: "setShift", driver: suggest.driverId, off: true });
        renderPreNightAll();
        showToast(`${suggest.name}今晚休息`);
      },
      onSecondary: () => {
        shiftSuggestDone.add(st.day);
        renderPreNightAll();
      },
    });
  }

  const cashWarn = buildCashRunwayWarningItem(st, tables!, openOpsSheet);
  if (cashWarn) items.push(cashWarn);

  if (screenFor(st).k === "manage") {
    items.push(
      ...buildDriverDialogItems(st, (kind, choice, driverId) => {
        runCmd({ type: "resolveDriverEvent", kind, choice, driver_id: driverId ?? null });
        renderPreNightAll();
      }),
    );
  }

  // 跨周官司（W4/DS-217）：还没选策略的官司排进调度员对话框，三选一
  items.push(
    ...buildLawsuitDialogItems(st, (choice) => {
      runCmd({ type: "lawsuit", choice });
      renderPreNightAll();
    }, tables!),
  );

  // 大平台进城/退潮（W6/DS-226）：小周提醒打开平台与联盟面板
  items.push(...buildPlatformDialogItems(st, openPlatformSheet));

  const needDrivers = Math.max(4, Math.min(12, Math.round(4 + st.users / 250)));
  if (st.drivers.length < needDrivers) {
    items.push({
      id: `staff-${st.day}`,
      kind: "understaffed",
      text: `明晚单多，司机 ${st.drivers.length} 个，大概要 ${needDrivers} 个，要不要去车行招人？`,
      primaryLabel: "去招人",
      secondaryLabel: "先这样",
      onPrimary: () => openShopSheet(),
    });
  }

  return items;
}

function renderPreNightAll() {
  if (cur !== null) return;
  const st = save.state;
  hudTop.hidden = false;
  hudMid.hidden = false;
  hudBottom.hidden = false;
  mapMarkersEl.hidden = false;
  nightFloatsEl.hidden = true;
  nightFloatsEl.replaceChildren();

  const nextChargeMin =
    nextChargeAt !== null ? Math.max(1, Math.ceil((nextChargeAt - Date.now()) / 60000)) : null;
  refreshDayBundle(st);
  const v = preNightHudView(st, tables!, {
    companyName,
    charges: nightCharges,
    nextChargeMin,
    unreadReportsCount: districtStore.unreadReports.length,
  });
  renderPreNightHud(hudTop, hudMid, hudBottom, v, {
    onOpenCompany: openCompanySheet,
    onOpenThreat: openThreatSheet,
    onOpenChapter: openChapterSheet,
    onOpenPlatform: openPlatformSheet,
    onOpenShop: openShopSheet,
    // 顶栏客服积压红点：直接进车行的「系统」页（司管卡 / 客服卡都在这，DS-288）
    onOpenStaff: () => {
      activeShopTab = "sys";
      openShopSheet();
    },
    onOpenReports: () => openWarSheet("reports"),
    onOpenDashboard: openDashboardSheet,
    onStartNight: () => {
      closeSheet();
      void startNight();
    },
    onBatchNight: (n) => confirmBatchNight(n),
    onWatchAd: () => openAdSheet(),
  });

  dialogQueue.sync(buildPreNightDialogItems());
  renderDispatcherDialog(hudDialog, dialogQueue, () => {
    renderPreNightAll();
  });
  fitHudReserves();

  const unlocked = isDistrictUnlocked(st);
  // 白天也能点商圈设重点（rw-spec §3.1）：地图上的青色星标
  const zones: ZoneMarker[] = cityData
    ? zoneSlots(cityData).map((z) => ({ ...z, focused: st.focus.includes(z.slot) }))
    : [];
  mapMarkersLayer.render(
    mapMarkersEl,
    {
      city: cityData,
      unlocked,
      districtData: districtStore.data,
      myPlayerId: districtStore.myPlayerId,
      stolenReports: districtStore.unreadReports.filter((r) => r.won),
      hasIncident: dialogQueue.length() > 0,
      zones,
      onSelectTurf: (t) => showTurfDetailSheet(t),
      onSelectIncident: () => {
        const curItem = dialogQueue.current();
        if (!curItem) dialogQueue.reopen();
        renderDispatcherDialog(hudDialog, dialogQueue, () => renderPreNightAll());
      },
      onSelectZone: (z) => showZoneFocusSheet(z),
    },
    mapOffsetX,
    mapOffsetY,
    mapScale,
  );
}

/** 白天地图上点商圈：设/取消重点商圈（rw-spec §3.1）。 */
function showZoneFocusSheet(z: { slot: number; name: string }) {
  const sh = openSheet();
  sh.replaceChildren();
  renderZoneFocusPanel(sh, focusPanelView(z, save.state.focus), {
    onSetFocus: (slots) => {
      closeSheet();
      runCmd({ type: "setFocus", slots });
      renderPreNightAll();
      showToast(slots.includes(z.slot) ? `${z.name}已设为重点商圈` : `${z.name}不再是重点`);
    },
    onClose: () => closeSheet(),
  });
}

/** 夜里地图上点商圈：调最近的空闲司机过去（Input::CallZone，同商圈 15 分钟冷却）。 */
function showZoneCallSheet(z: ZoneMarker) {
  if (!cur) return;
  const night = cur;
  const cdLeft = night.controller.zoneCdLeft(z.slot);
  const sh = openSheet();
  sh.replaceChildren();
  renderZoneCallPanel(sh, callPanelView(z, cdLeft), {
    onCall: () => {
      const left = night.controller.callZone(z.lot, z.slot);
      if (left === null) audio.play("callZone");
      closeSheet();
      showToast(left === null ? `已调最近的空闲司机去${z.name}` : `${z.name}刚叫过人，还要等 ${left} 分钟`);
      renderNightZones();
    },
    onClose: () => closeSheet(),
  });
}

/** 夜里的商圈标记：只画商圈（地盘旗帜留到白天）。 */
function renderNightZones() {
  if (!cur || !cityData) return;
  const zones: ZoneMarker[] = zoneSlots(cityData).map((z) => ({
    ...z,
    focused: save.state.focus.includes(z.slot),
    cdLeftMin: cur!.controller.zoneCdLeft(z.slot),
    surge: cur!.controller.zoneSurge(z.slot),
  }));
  mapMarkersLayer.render(
    mapMarkersEl,
    {
      city: cityData,
      unlocked: false,
      districtData: null,
      myPlayerId: null,
      stolenReports: [],
      hasIncident: false,
      zones,
      accidents: nightCurSnap?.accidents ?? [],
      onSelectTurf: () => {},
      onSelectIncident: () => {},
      onSelectZone: (z) => showZoneCallSheet(z),
    },
    mapOffsetX,
    mapOffsetY,
    mapScale,
  );
}

function showTurfDetailSheet(turf: TurfView) {
  const sh = openSheet();
  renderTurfPanel(sh, {
    turf,
    myPlayerId: districtStore.myPlayerId,
    tokens: districtStore.tokens,
    online: onlineVersion !== null,
    onChallenge: (slot) => {
      closeSheet();
      void handleChallenge(slot);
    },
    onClose: () => closeSheet(),
  });
}

/** 白天的屏（复盘 / BUFF / 章节开场弹窗 + 全屏地图开工前 HUD）。 */
/** 章节开场短乐句和开场白已经放过的 `${day}:${ch}`（showDayScreen 会被反复调用，同一章只放一次）。 */
let lastChapterStinger = "";
/** 里程碑语音已经说过的 `msIdx`（待选 BUFF 的界面会被反复渲染）。 */
let lastMilestoneSaid = "";

/** 复盘卡数据：sim 算（历史线任务 8），客户端不再自己算指标口径。 */
function reviewOf(st: State): Review {
  try {
    return JSON.parse(mod!.review_json(JSON.stringify(st))) as Review;
  } catch {
    return { ch: st.ch, nights: st.stat.nights, goals: [], metrics: {} };
  }
}

function showDayScreen() {
  const st = save.state;
  audio.music("day");
  updateDayHud(st);
  if (onlineVersion !== null) refreshDistrictGate();

  const screen = screenFor(st, chronicleSeen());
  if (screen.k === "chapterIntro") {
    const key = `${st.day}:${st.ch}`;
    if (key !== lastChapterStinger) {
      lastChapterStinger = key;
      audio.stinger("chapter");
      audio.say(`chapter_${st.ch + 1}`);
    }
  }
  // 里程碑：State.buffOffer 非空 = 刚达到里程碑、待选三选一 BUFF
  if (screen.k === "buff") {
    const key = `ms:${st.msIdx}`;
    if (key !== lastMilestoneSaid) {
      lastMilestoneSaid = key;
      audio.say("milestone");
    }
  }
  renderPreNightAll();
  const isWarCard =
    Boolean(st.morningQ?.length > 0) &&
    ["priceWar", "poachWave", "platformWar"].includes(st.morningQ[0].k);
  if (screen.k === "manage" || (screen.k === "card" && !isWarCard)) {
    manageFirstShot = false;
    closeSheet();
    return;
  }

  const sh = openSheet();
  const morning = new MorningDom({
    onPick: (choice) => {
      if (screen.k === "review") runCmd({ type: "reviewAck" });
      else if (screen.k === "chronicle") {
        markChronicleSeen(); // 大事记只看一次，下一屏是跳年页（任务 20）
        showDayScreen();
        return;
      } else if (screen.k === "jump") runCmd({ type: "ackJump" });
      else if (screen.k === "chapterIntro") runCmd({ type: "ackChapter" });
      else if (screen.k === "bankrupt") {
        if (choice === 0) runCmd({ type: "restartChapter" });
        else if (choice === 1) runCmd({ type: "acceptBankrupt" });
        else newGame(); // 全部重开（/api/reset 的本地演示路径）
        return;
      } else runCmd({ type: "pickCard", choice });
      showDayScreen();
    },
    onBuff: (i) => {
      runCmd({ type: "pickBuff", i });
      showDayScreen();
    },
    onShare: (v) => {
      void shareReviewCard(companyName, v);
    },
  });
  morning.render(sh, morningView(st, tables!, reviewOf(st), st.prevM));
}

function showSettle(
  r: { state: State; summary: NightSummary },
  nightWx: string,
  weekRes?: { isSunday: boolean; report: import("./core/save").WeekLog },
) {
  audio.music("settle");
  const sh = openSheet();
  const dom = new SettleDom(
    () => {
      if (r.state.bankrupt) {
        newGame();
      } else if (weekRes?.isSunday) {
        const wsh = openSheet();
        renderWeeklyReport(
          wsh,
          weeklyReportView({
            ...weekRes.report,
            state: r.state,
            nextHint: calendarNextHint(r.state),
          }),
          () => showDayScreen(),
        );
      } else {
        showDayScreen();
      }
    },
    (v) => {
      void shareSettleCard(companyName, v);
    },
  );
  const view = settleView(r.summary, nightWx, { ebikeComm: save.state.ebikeComm, insurance: tables!.insurance });
  dom.render(sh, view);
  audio.playSettle(view.rows.length + 1);
}

function newGame() {
  clearGame();
  save = {
    state: JSON.parse(mod!.new_state_json()),
    saveSeed: (Math.random() * 4294967296) >>> 0,
  };
  saveGame(save);
  manageFirstShot = false;
  resetChronicleSeen();
  showDayScreen();
}

function continueGame() {
  const s = loadGame();
  if (s) {
    save = s;
    showDayScreen();
  } else {
    newGame();
  }
}

/** 地图背景：白天也在跑（霓虹、水波、烟雾、对手骑手实时动画），夜里切为夜晚控制器驱动。 */
function initBackdrop() {
  const st = save.state;
  const city: CityData = parseCity(cityJsonOf(mod!, st.mapSeed));
  cityData = city;
  lotsMeta = city.lots.map((l) => ({ name: l.name, z: l.z }));
  const peekDriver = new WasmDriver(mod!);
  const peekSt = st.bankrupt ? { ...st, bankrupt: false } : st;
  peekDriver.newNight(peekSt, { ownedSlots: [], fareBonusPct: 0 }, nightSeedOf(save.saveSeed, st.day));
  const peek = peekDriver.snapshot();
  backdropSnap = peek;
  const layers = buildCityHD(city, peek.season, worldMargin);
  roadTiles = city.roadTiles;
  const renderer = new NightRenderer(cv, createDrawContext(cv, { force: gfxForce }).ctx, city, layers, worldMargin);
  backdropRenderer = renderer;
  renderer.ambient = true;
  renderer.setRivalRiders(rivalRiders);
  renderer.startNight(peek.season, peek.wx);
  renderer.render(performance.now(), peek, peek.season, peek.wx, peek.dark, peek.car, null);
  layout();

  if (backdropRaf) cancelAnimationFrame(backdropRaf);
  const tickBackdrop = (now: number) => {
    if (cur === null && backdropRenderer && backdropSnap) {
      backdropRenderer.render(now, backdropSnap, backdropSnap.season, backdropSnap.wx, 0, backdropSnap.car, null);
      syncOutskirts(backdropSnap.season, backdropRenderer.lastDark);
    }
    backdropRaf = requestAnimationFrame(tickBackdrop);
  };
  backdropRaf = requestAnimationFrame(tickBackdrop);
}

/** 服务器说还有一晚在跑（409 night_running）：按本地记录补结算，弹出结算面板，再让玩家重新点开始今晚。 */
async function settleStaleNight(e: ApiError) {
  if (!gameApi) return;
  showToast("上一晚还没结算，正在补结算…");
  try {
    const fin = await gameApi.settleRunningNight(e.body);
    save.state = fin.result.state;
    onlineVersion = fin.version;
    dayQueue?.setVersion(fin.version);
    // 补结算的这一晚也要记进周账：周日刷新页面回来，周报不能少这一晚（DS-246）
    const weekRes = recordWeekNight(save, fin.result.summary);
    saveGame(save);
    showSettle(fin.result, "上一晚（补结算）", weekRes);
  } catch (err) {
    renderPreNightAll();
    showToast(err instanceof Error ? `无法结算上一晚：${err.message}` : "无法结算上一晚");
  }
}

/** 周报的「下周提示」：下一个真实节日（wasm），没有节日时给平常周的建议。 */
function calendarNextHint(st: import("./core/api/gen").State): string | undefined {
  const hol = nextHolidaysOf(mod!, st, st.day, 1)[0];
  if (hol?.name) return `下一个节日：${hol.name}（${hol.date}），聚餐和散场潮会抬升单量，注意排班。`;
  return undefined;
}

/** 用 wasm 算好这一阶段的日历包（今晚 + 下一个节日 + 明晚天气），视图从这里读。 */
function refreshDayBundle(st: import("./core/api/gen").State): void {
  setDayBundle({
    view: dayInfoOf(mod!, st, st.day),
    nextHol: nextHolidaysOf(mod!, st, st.day, 1)[0] ?? null,
    tomorrowWx: dayInfoOf(mod!, st, st.day + 1).info.weather,
  });
}

async function startNight(autoSkip = false) {
  if (dayQueue) await dayQueue.flush();
  refreshDayBundle(save.state);
  const params = new URLSearchParams(location.search);
  let state = save.state;
  let nightCtx: import("./core/api/gen").NightCtx = { ownedSlots: [], fareBonusPct: 0 };
  let seed = params.has("seed")
    ? Number(params.get("seed")) >>> 0
    : nightSeedOf(save.saveSeed, state.day);

  if (onlineVersion !== null && gameApi) {
    try {
      const started = await gameApi.startNight();
      state = started.start;
      nightCtx = started.ctx;
      seed = started.seed;
      save.state = state;
      saveGame(save);
    } catch (e) {
      batchRemaining = 0;
      // 服务器上还有一晚没结算（夜里刷新了页面、收工提交时碰上服务器重启）：先把它补结算
      if (e instanceof ApiError && e.code === "night_running") {
        await settleStaleNight(e);
        return null;
      }
      renderPreNightAll();
      showToast(e instanceof Error ? `无法开夜：${e.message}` : "无法开夜");
      return null;
    }
  }

  refreshDayBundle(state);
  nightStartCash = state.cash;
  const city: CityData = parseCity(cityJsonOf(mod!, state.mapSeed));
  lotsMeta = city.lots.map((l) => ({ name: l.name, z: l.z }));

  const driver = new WasmDriver(mod!);
  driver.newNight(state, nightCtx, seed);
  activeNightDriver = driver;
  nightHud.reset();
  audio.resetNight();
  audio.music("night");
  audio.say("night_start");

  // 城市画哪个季节：先看一眼今晚的天气
  const peek = driver.snapshot();
  const layers = buildCityHD(city, peek.season, worldMargin);
  roadTiles = city.roadTiles;
  const renderer = new NightRenderer(cv, createDrawContext(cv, { force: gfxForce }).ctx, city, layers, worldMargin);
  // 路上的车、停车楼、江边的人从白天背景接过来，不重新铺
  if (backdropRenderer) renderer.adoptStreet(backdropRenderer);
  renderer.setRivalRiders(rivalRiders);
  renderer.startNight(peek.season, peek.wx);

  const n: Night = {
    layers,
    renderer,
    controller: null as never,
  };

  n.controller = new NightController(driver, {
    onSnapshot: (snap) => onSnapshot(snap, n, state.day),
    onFrame: (now) => onNightFrame(n, now),
    onCheckpoint: (cps) => {
      if (onlineVersion !== null && gameApi) gameApi.recordCheckpoints(cps);
    },
    onEnd: () => {
      audio.play("dueEnd");
      audio.say("night_end");
      audio.setSkipping(false);
      audio.setWeather(null);
      nightPrevSnap = null;
      nightCurSnap = null;
      const last = driver.snapshot();
      // 「跑完今晚」是同步跳过的，中间没画 HUD：收工这一刻补画一次，顶栏显示收工时间和今晚收入
      drawNightHud(last, n, state.day);
      const seaN = SEASON_NAMES[last.season] ?? "";
      const nightWx = `${last.date}${last.holiday ? " · " + last.holiday : ""} · ${seaN} · ${last.weather} ${last.temp[0]}–${last.temp[1]}°`;
      const localRes = driver.finish();
      // 收工：白天背景接着用夜里这条街，车不跳回开夜前的位置
      backdropRenderer?.adoptStreet(n.renderer);
      cur = null;
      activeNightDriver = null;
      const continueBatchOrSettle = (res: { state: State; summary: NightSummary }) => {
        const weekRes = recordWeekNight(save, res.summary);
        saveGame(save);
        if (batchContinues(batchRemaining, res.state, weekRes)) {
          batchRemaining -= 1;
          void startNight(true);
        } else {
          batchRemaining = 0;
          showSettle(res, nightWx, weekRes);
        }
      };
      if (onlineVersion !== null && gameApi && dayQueue) {
        for (const inp of n.controller.inputs) {
          gameApi.recordInput(inp);
        }
        gameApi.recordCheckpoints(n.controller.checkpoints);
        // 收工：先给玩家看本地算出的结算（和服务器是同一份 sim），操作日志在后台交给服务器重跑核对。
        // 提交排在白天命令队列里：之后的白天命令和下一晚开工（startNight 先 flush）都会等它交完。
        const api = gameApi;
        const queue = dayQueue;
        const clientHash = mod!.state_hash_json(JSON.stringify(localRes.state));
        nightCharges = Math.max(0, nightCharges - 1);
        void queue.after(async () => {
          const out = await submitNight(() => api.finishNight(clientHash));
          if (out.ok) {
            onlineVersion = out.fin.version;
            queue.setVersion(out.fin.version);
            if (out.fin.hashMatch === false) {
              // 本地和服务器重跑对不上：以服务器为准（极少见，有 hash_mismatch 指标在数）
              save.state = out.fin.result.state;
              saveGame(save);
              if (cur === null) showDayScreen();
              showToast("昨晚的账已按服务器核对结果更正");
            }
          } else if (!isMaintenance(out.error)) {
            showToast("昨晚的结算还没交上去，下次开工时会自动补交");
          }
        });
        save.state = localRes.state;
        saveGame(save);
        continueBatchOrSettle(localRes);
      } else {
        save.state = localRes.state;
        saveGame(save);
        continueBatchOrSettle(localRes);
      }
    },
  });
  cur = n;
  hudTop.hidden = false;
  hudMid.hidden = false;
  hudDialog.hidden = true;
  hudBottom.hidden = false;
  mapMarkersEl.hidden = false; // 夜里保留商圈标记：点商圈就是「调人过去」
  nightFloatsEl.hidden = false;
  fitHudReserves();
  layout();
  n.controller.start();
  renderNightZones();
  // 演示参数：end=1 或连跑模式直接跑完整晚
  if (params.has("end") || autoSkip) {
    n.controller.skipToEnd();
    return n;
  }
  if (params.has("shot")) {
    const stopAt = Number(params.get("shot") || 1120);
    let guard = 0;
    while (driver.snapshot().t < stopAt && !driver.snapshot().dueEnd && guard++ < 12000) {
      n.controller.stepOnce();
    }
    n.controller.setSpeed(0);
    onSnapshot(driver.snapshot(), n, state.day);
  }
  return n;
}

/** 开场（原型的 showIntro：星球大战式的黑底黄字）。 */
function showTitle(hasSave: boolean) {
  const sh = openSheet(true);
  sh.append(el("div", "sw-title", "夜鹰代驾"));
  sh.append(el("p", "sw-ep", "第一集 · 江城"));
  const crawl = el("div", "sw-crawl");
  for (const line of ["每到夜里，喝了酒的人都在等司机。", "你开了一家代驾公司。", "招司机、定价钱、盯热区，单子交给调度员小周。"]) {
    crawl.append(el("p", "", line));
  }
  sh.append(crawl);
  sh.append(el("p", "sub sw-note", "账上连着几晚是负数，公司就倒闭。"));
  const row = el("div", "row2");
  if (hasSave) {
    const cont = el("button", "ghost", `继续第 ${loadGame()!.state.day} 晚`);
    cont.addEventListener("click", () => {
      closeSheet();
      continueGame();
    });
    row.append(cont);
  } else {
    row.append(el("span", ""));
  }
  const fresh = el("button", "btn", "开一家新公司");
  fresh.addEventListener("click", () => {
    closeSheet();
    newGame();
  });
  row.append(fresh);
  sh.append(row);
}

function applyOnlineRiders() {
  if (!districtStore.data) return;
  rivalRiders = syncRivalRiders(rivalRiders, districtStore.data.online, districtStore.myPlayerId, roadTiles);
  cur?.renderer.setRivalRiders(rivalRiders);
  backdropRenderer?.setRivalRiders(rivalRiders);
}

async function syncDistrictData() {
  try {
    const resp = await fetchDistrict();
    districtStore.applyDistrict(resp);
    applyOnlineRiders();
    if (districtOpen) renderDistrictSheet();
    if (cur === null) renderPreNightAll();
  } catch {
    // 网络异常由 WS 重连或手动刷新处理
  }
}

function renderDistrictSheet() {
  const sh = openSheet();
  const dom = new DistrictSheetDom({
    onTab: (tab) => {
      districtTab = tab;
      renderDistrictSheet();
    },
    onChallenge: (slot) => {
      void handleChallenge(slot);
    },
    onRefresh: () => {
      void syncDistrictData();
    },
    onClose: () => {
      districtOpen = false;
      if (cur) closeSheet();
      else showDayScreen();
    },
  });
  dom.render(sh, {
    data: districtStore.data,
    myPlayerId: districtStore.myPlayerId,
    tokens: districtStore.tokens,
    tab: districtTab,
    busySlot: districtBusySlot,
    notice: districtNotice,
    wsState: districtWsState,
  });
}

function showDistrictScreen() {
  if (!isDistrictUnlocked(save.state)) return;
  districtOpen = true;
  districtNotice = null;
  renderDistrictSheet();
  void syncDistrictData();
}

async function handleChallenge(slot: number) {
  if (districtBusySlot !== null) return;
  districtBusySlot = slot;
  renderDistrictSheet();
  const res = await challengeTurf(slot);
  districtBusySlot = null;
  if (res.ok) {
    districtStore.applyChallengeOutcome(res.data);
    districtNotice = {
      text: res.data.won
        ? `成功夺下「${res.data.slotName}」（战力 ${res.data.attackerPower} vs ${res.data.defenderPower}）`
        : `挑战「${res.data.slotName}」未成功（战力 ${res.data.attackerPower} vs ${res.data.defenderPower}）`,
      ok: res.data.won,
    };
  } else {
    districtNotice = { text: res.message, ok: false };
  }
  renderDistrictSheet();
}

function renderReportModal(report: ReportView) {
  const sh = openSheet();
  const dom = new ReportModalDom({
    onCounterAttack: (r) => {
      void handleCounterAttack(r);
    },
    onDismiss: (r) => {
      void dismissReport(r);
    },
  });
  dom.render(sh, report, districtStore.unreadReports.length, reportBusy, reportError);
}

function showReportModal(report: ReportView) {
  reportOpen = true;
  reportBusy = false;
  reportError = null;
  renderReportModal(report);
}

async function dismissReport(report: ReportView) {
  const maxId = districtStore.clearReports(report.id > 0 ? report.id : undefined);
  if (maxId !== null) {
    void markReportsRead(maxId).catch(() => {});
  }
  if (districtStore.unreadReports.length > 0) {
    showReportModal(districtStore.unreadReports[0]!);
    return;
  }
  reportOpen = false;
  if (districtOpen) renderDistrictSheet();
  else if (cur) closeSheet();
  else showDayScreen();
}

async function handleCounterAttack(report: ReportView) {
  if (reportBusy) return;
  reportBusy = true;
  reportError = null;
  renderReportModal(report);
  const res = await challengeTurf(report.slot);
  reportBusy = false;
  if (res.ok) {
    districtStore.applyChallengeOutcome(res.data);
    const maxId = districtStore.clearReports();
    if (maxId !== null) {
      void markReportsRead(maxId).catch(() => {});
    }
    reportOpen = false;
    districtOpen = true;
    districtTab = "turfs";
    if (res.data.won) audio.say("retaken");
    districtNotice = {
      text: res.data.won
        ? `抢回「${res.data.slotName}」！（战力 ${res.data.attackerPower} vs ${res.data.defenderPower}）`
        : `反击「${res.data.slotName}」未成功（战力 ${res.data.attackerPower} vs ${res.data.defenderPower}）`,
      ok: res.data.won,
    };
    renderDistrictSheet();
    void syncDistrictData();
  } else {
    reportError = res.message;
    renderReportModal(report);
  }
}

let gameApi: GameApi | null = null;
let dayQueue: DayCmdQueue | null = null;

function ensureOnlineWs() {
  if (districtWs) return;
  districtWs = new DistrictWsClient({
    url: defaultWsUrl(globalThis.location),
    onSync: () => {
      if (isDistrictUnlocked(save.state)) void syncDistrictData();
    },
    onEvent: (ev) => {
      if (!isDistrictUnlocked(save.state)) return;
      const rep = districtStore.applyWsEvent(ev);
      if (ev.t === "presence") applyOnlineRiders();
      if (districtOpen) renderDistrictSheet();
      if (cur === null) renderPreNightAll();
      if (rep) showReportModal(rep);
    },
    onStateChange: (st) => {
      districtWsState = st;
      if (districtOpen) renderDistrictSheet();
    },
  });
  districtWs.connect();
}

function refreshDistrictGate() {
  ensureOnlineWs();
  if (!isDistrictUnlocked(save.state)) return;
  void syncDistrictData();
}

function initDistrictOnline(remote: MeResp) {
  if (typeof remote.playerId === "number") {
    districtStore.setMe({
      playerId: remote.playerId,
      companyName: remote.companyName ?? null,
      tokens: remote.tokens ?? 0,
      nextTokenAt: remote.nextTokenAt ?? null,
      reports: remote.reports ?? [],
    });
  }
  refreshDistrictGate();
}

function showLoginScreen() {
  if (!gameApi) return;
  onlineVersion = null;
  dayQueue = null;
  companyName = null;
  districtOpen = false;
  reportOpen = false;
  districtWs?.close();
  districtWs = null;
  const sh = openSheet();
  void renderLoginScreen(sh, gameApi, enterOnlineGame);
}

function showSettingsScreen() {
  if (!gameApi) return;
  const sh = openSheet();
  renderSettingsSheet(sh, gameApi, {
    onClose: () => {
      if (cur) closeSheet();
      else showDayScreen();
    },
    onLoggedOut: () => showLoginScreen(),
  });
}

let stopMaintenancePoll: (() => void) | null = null;

function showMaintenanceScreen(info: { text: string; until: number | null }) {
  if (!gameApi) return;
  districtWs?.close();
  districtWs = null;
  const sh = openSheet();
  const children: HTMLElement[] = [
    el("h2", "", "系统维护中"),
    el("p", "sub", info.text || "系统正在例行维护，请稍候。"),
  ];
  const untilText = formatMaintenanceUntil(info.until);
  if (untilText) {
    children.push(el("p", "sub", untilText));
  }
  children.push(el("p", "sub", "维护结束后将自动回到游戏。"));
  sh.replaceChildren(...children);

  if (!stopMaintenancePoll) {
    stopMaintenancePoll = startMaintenancePoll(gameApi, (freshMe) => {
      stopMaintenancePoll = null;
      closeSheet();
      enterOnlineGame(freshMe);
    });
  }
}

function showNoticeSheet(id: string, text: string) {
  const sh = openSheet();
  const btn = el("button", "btn pri", "知道了");
  btn.addEventListener("click", () => {
    markNoticeSeen(globalThis.localStorage, id);
    closeSheet();
  });
  const row = el("div", "row");
  row.appendChild(btn);
  sh.replaceChildren(
    el("h2", "", "官方公告"),
    el("p", "sub", text),
    row,
  );
}

function enterOnlineGame(remote: MeResp) {
  if (remote.maintenance) {
    showMaintenanceScreen(remote.maintenance);
    return;
  }
  onlineVersion = remote.version;
  companyName = remote.companyName ?? null;
  nightCharges = remote.nightCharges;
  nextChargeAt = remote.nextChargeAt ?? null;
  // 在线存档以服务端为准，但 weekLog 只在本地：优先从 State 推导（playerWeekOrders + ledger），
  // 推不出保留本地，绝不丢——否则刷新/重登后周报和「本周单量」就错了（DS-246）
  const local = loadGame();
  save = { state: remote.state, saveSeed: local?.saveSeed ?? 42, weekLog: weekLogFromState(remote.state, local?.weekLog) };
  saveGame(save);
  dayQueue = new DayCmdQueue({
    version: remote.version,
    onSync: (ver, st) => {
      onlineVersion = ver;
      save.state = st;
      saveGame(save);
    },
    onConflict: (ver, st) => {
      onlineVersion = ver;
      save.state = st;
      saveGame(save);
      showDayScreen();
      showToast("存档已与服务器同步");
    },
    onMaintenance: (info) => {
      showMaintenanceScreen(info);
    },
    onError: (err) => {
      showToast(`命令同步失败：${err}`);
    },
  });
  showDayScreen();
  initDistrictOnline(remote);
  const notice = unseenNotice(globalThis.localStorage, remote.notice);
  if (notice) {
    showNoticeSheet(notice.id, notice.text);
  }
}

async function boot() {
  try {
    mod = await loadSim();
    tables = JSON.parse(mod.tables_json()) as Tables;
    nightCharges = tables.charges.cap;
    const params = new URLSearchParams(location.search);
    if (params.has("auto") || params.has("end") || params.has("shot")) {
      // 演示模式：直接从固定种子开一家，跑夜晚
      save = {
        state: JSON.parse(mod.new_state_json()),
        saveSeed: params.has("seed") ? Number(params.get("seed")) >>> 0 : 42,
      };
      initBackdrop();
      // 启动时 index.html 里的「正在加载模拟核心…」弹窗要收掉，否则挡住夜里画面
      closeSheet();
      void startNight();
    } else if (params.has("day")) {
      // 演示模式：白天弹窗（若有本地存盘且有效则保留，否则新开一家选好开局卡停在第 1 天）
      const local = loadGame();
      if (local && local.state && typeof local.state.day === "number") {
        save = local;
      } else {
        save = { state: JSON.parse(mod.new_state_json()), saveSeed: 42 };
        save.state = JSON.parse(
          mod.apply_command_json(JSON.stringify(save.state), JSON.stringify({ type: "ackChapter" })),
        ).state;
        save.state = JSON.parse(
          mod.apply_command_json(JSON.stringify(save.state), JSON.stringify({ type: "pickCard", choice: 1 })),
        ).state;
      }
      if (params.has("cash")) save.state = { ...save.state, cash: Number(params.get("cash")) || 0 };
      saveGame(save);
      manageFirstShot = true;
      initBackdrop();
      showDayScreen();
    } else {
      save = { state: JSON.parse(mod.new_state_json()), saveSeed: 42 };
      initBackdrop();
      gameApi = new GameApi({
        fetch: (url, init) => globalThis.fetch(url, { ...init, credentials: "same-origin" }),
        store: globalThis.localStorage,
        simVersion: mod.sim_version?.() ?? 7,
        configHash,
        hooks: {
          onUnauthorized: () => showLoginScreen(),
          onMaintenance: (info) => showMaintenanceScreen(info),
          onReload: () => {
            const sh = openSheet();
            sh.replaceChildren(
              el("p", "sub", "游戏数值或版本已更新，请刷新页面后再继续（Ctrl/Cmd+Shift+R）。"),
            );
          },
        },
      });
      const sh = openSheet();
      await startSessionOrLogin(sh, gameApi, {
        onAuthenticated: enterOnlineGame,
      });
    }
  } catch (e) {
    const sh = document.getElementById("sheet")!;
    sh.replaceChildren(el("p", "sub", "游戏核心加载失败：" + String(e)));
  }
}

void boot();
