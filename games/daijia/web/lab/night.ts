// 夜晚压测预览：真 wasm + 真渲染器，灌入大量司机和（可选）放大的需求，看排队合并贴图、爆单奔赴和帧率。
// 参数：?hud=1 叠上夜晚 HUD（手机尺寸 375×812，可点；&zones=1 展开商圈抽屉）；?drivers=500 &demand=1（需求倍数，爆单用 30 左右）&strategy=global|nearest &speed=倍速（默认 1 = 正常速率：1 游戏分钟 = 1 秒，一晚约 12 分钟）&stop=定格在第几个 tick
// 需求倍数只在这个页面里放大 demand.base_orders 再装进 wasm，不动仓库里的配置。
import "../../../../platform/web/src/platform/register-web";
import cityText from "../../../../platform/config/city.jsonc?raw";
import cfgText from "../../config/daijia.jsonc?raw";
import { MW, parseCity, type CityData } from "../../../../platform/web/src/city/city";
import { buildCityHD } from "../../../../platform/web/src/city/cityHD";
import { createDrawContext } from "../../../../platform/web/src/gfx";
import { NightRenderer } from "../render/frame";
import { EDGE_MARGIN_TILES } from "../../../../platform/web/src/city/mapFit";
import { MIN_MS } from "../core/night/controller";
import type { Snapshot, State } from "../core/api/gen";
import type { Tables } from "../core/day/tables";
import { decisionView, nightStatus, zoneRows } from "../core/night/hudView";
import { zoneSlots } from "../hud/zones";
import { nextSpeed, nightRoot } from "../screens/night";
import { UiStage } from "../../../../platform/web/src/ui/stage";
import { canvasRasterizer } from "../../../../platform/web/src/ui/text";

const q = new URLSearchParams(location.search);
const nDrivers = Number(q.get("drivers") ?? 500);
const demand = Number(q.get("demand") ?? 1);
const strategy = q.get("strategy") ?? "global";
let speed = Number(q.get("speed") ?? 1);
/** ?stop=N：跑到第 N 个 tick 就定格（继续画，不再推进）。 */
const stopAt = Number(q.get("stop") ?? Infinity);

async function main() {
  const wasm = await import("../wasm/web/daijia.js");
  await wasm.default();
  // 只在本页放大需求；仓库里的配置不动。司机上线曲线用仓库配置（night.ramp_up_min / shift_min）
  const cfg = cfgText.replace(/("base_orders"\s*:\s*)([0-9.]+)/, (_m, a, b) => `${a}${Number(b) * demand}`);
  wasm.install_config(cityText, cfg);

  const st0 = JSON.parse(wasm.new_state_json()) as State;
  const tpl = st0.drivers[0]!;
  st0.drivers = Array.from({ length: nDrivers }, (_, i) => ({ ...tpl, id: 1000 + i, nights: 1, lastEarn: 400 }));
  st0.dispatchStrategy = strategy;
  wasm.new_night(JSON.stringify(st0), JSON.stringify({ ownedSlots: [], fareBonusPct: 0 }), 7);

  const city: CityData = parseCity(wasm.city_json());
  const snap0 = JSON.parse(wasm.snapshot_json()) as Snapshot;
  const margin = EDGE_MARGIN_TILES;
  const layers = buildCityHD(city, snap0.season, margin);
  const cv = document.getElementById("cv") as HTMLCanvasElement;
  cv.style.maxWidth = "100vw";
  cv.style.maxHeight = "100vh";
  const renderer = new NightRenderer(cv, createDrawContext(cv, {}).ctx, city, layers, margin);
  renderer.startNight(snap0.season, snap0.wx);

  const hud = document.getElementById("hud")!;

  // ?hud=1：真实的夜晚 HUD 叠在地图上（手机尺寸，可点；决策、跑完在这里是空动作）
  let hudStage: UiStage | null = null;
  let hudKey = "";
  let zonesOpen = q.get("zones") === "1";
  const tables = JSON.parse(wasm.tables_json()) as Tables;
  const zones = zoneSlots(city);
  if (q.get("hud") === "1") {
    const W = 375;
    const H = 812;
    const sc = 2;
    const ov = document.createElement("canvas");
    ov.width = W * sc;
    ov.height = H * sc;
    ov.style.cssText = `position:fixed;left:50%;margin-left:${-W / 2}px;top:0;width:${W}px;height:${H}px;touch-action:none`;
    document.body.appendChild(ov);
    const octx = ov.getContext("2d")!;
    hudStage = new UiStage({
      ctx: octx as never,
      rasterizer: canvasRasterizer(() => document.createElement("canvas"), sc),
      w: W,
      h: H,
      scale: sc,
      begin: () => octx.clearRect(0, 0, ov.width, ov.height),
      end: () => {},
    });
    const at = (e: PointerEvent) => {
      const r = ov.getBoundingClientRect();
      return [e.clientX - r.left, e.clientY - r.top] as const;
    };
    ov.addEventListener("pointerdown", (e) => hudStage!.down(...at(e), performance.now()));
    ov.addEventListener("pointermove", (e) => hudStage!.move(...at(e), performance.now()));
    ov.addEventListener("pointerup", (e) => hudStage!.up(...at(e), performance.now()));
  }
  const frames: number[] = [];
  let ticks = 0;
  let acc = 0;
  let lastNow = performance.now();
  let prev: Snapshot = snap0;
  let cur: Snapshot = snap0;
  let hudAt = 0;
  const TICK_MS = MIN_MS * 0.25; // 1 tick = 0.25 游戏分钟；1X 下 1 游戏分钟 = MIN_MS 毫秒
  const loop = (now: number) => {
    const t0 = performance.now();
    acc += Math.min(now - lastNow, 250) * speed; // 切后台回来不要一次追太多
    lastNow = now;
    while (acc >= TICK_MS && ticks < stopAt) {
      acc -= TICK_MS;
      wasm.tick();
      ticks += 1;
      prev = cur;
      cur = JSON.parse(wasm.snapshot_json()) as Snapshot;
    }
    if (ticks >= stopAt) acc = 0;
    const snap = cur;
    renderer.setInterp(prev, Math.min(acc / TICK_MS, 1));
    renderer.render(now, snap, snap.season, snap.wx, snap.dark, snap.car, null);
    if (hudStage) {
      const view = nightStatus(snap, 1, snap.cash, speed);
      const rows = zoneRows(snap, zones, () => 0);
      const dec = decisionView(snap);
      const key = [view.clockTime, view.nightNetText, view.speed, view.onRoadCount, view.idleCount, view.waitingCount, zonesOpen, rows.map((r) => r.surge).join(","), dec?.key].join("|");
      if (key !== hudKey) {
        hudKey = key;
        const stage = hudStage;
        stage.setRoot(
          nightRoot(
            { top: 12, panelW: 220, bottom: 20, view, zonesOpen, zones: rows, scrollY: (id) => stage.scrollY(id), dec, toast: null },
            { onCycleSpeed: () => (speed = nextSpeed(speed)), onFocusWaiting: () => {}, onSkip: () => {}, onToggleZones: () => (zonesOpen = !zonesOpen), onCallZone: () => {}, onDecide: () => {} },
          ),
        );
      }
      hudStage.tick(16);
      hudStage.redraw();
    }
    frames.push(performance.now() - t0);
    if (frames.length > 120) frames.shift();
    if (now - hudAt > 500) {
      hudAt = now;
      const avg = frames.reduce((a, b) => a + b, 0) / frames.length;
      const worst = Math.max(...frames);
      const hist = new Map<string, number>();
      for (const d of snap.drivers) hist.set(d.state, (hist.get(d.state) ?? 0) + 1);
      const states = [...hist].map(([k, v]) => `${k}=${v}`).join(" ");
      const waiting = snap.orders.filter((o) => o.state === "wait").length;
      const online = snap.drivers.filter((d) => d.state !== "off").length;
      // 诊断：等了超过 0.6 游戏分钟的订单里，5 格内有空闲 / 回程司机的有几个（正常应接近 0）
      const tileOf = (d: Snapshot["drivers"][number]) => d.path[Math.min(d.seg, d.path.length - 1)] ?? 0;
      const free = snap.drivers.filter((d) => d.state === "idle" || d.state === "returning").map(tileOf);
      const waitingOrders = snap.orders.filter((o) => o.state === "wait");
      const old = waitingOrders.filter((o) => snap.t - o.t0 > 0.6);
      const stuck = old.filter((o) => free.some((t) => Math.abs((t % MW) - (o.vEnt % MW)) + Math.abs(Math.floor(t / MW) - Math.floor(o.vEnt / MW)) <= 5));
      hud.textContent =
        `drivers=${nDrivers} strategy=${strategy} demand×${demand} tick=${ticks} 时刻=${Math.floor((1080 + ticks * 0.25) / 60) % 24}:${String(Math.floor((1080 + ticks * 0.25) % 60)).padStart(2, "0")} 在线=${online}\n` +
        `frame avg=${avg.toFixed(1)}ms worst=${worst.toFixed(1)}ms (sim+snapshot+render)\n` +
        `${states}\n` +
        `orders waiting=${waiting} total=${snap.orders.length}  等>0.6分钟=${old.length}  其中5格内有空闲司机=${stuck.length}`;
    }
    requestAnimationFrame(loop);
  };
  requestAnimationFrame(loop);
}
void main();
