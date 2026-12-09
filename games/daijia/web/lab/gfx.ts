// gfx 对照台（开发用，不进正式构建）：固定随机种子，用真实 wasm 模拟到夜里，渲染一帧。
// 页面：/gfx-lab.html?gfx=2d|gl 。window.__gfx.capture() 重新渲染最后一帧并立刻把画布导出成 PNG
// （WebGL 画布不保留绘制缓冲，必须在同一个任务里读）。
// 配置直接读仓库里的 config/city.jsonc 和 config/games/daijia.jsonc，不依赖后端。

import "../../../../platform/web/src/platform/register-web";
import type { Snapshot } from "../core/api/gen";
import { buildCityHD } from "../../../../platform/web/src/city/cityHD";
import { parseCity, type CityData } from "../../../../platform/web/src/city/city";
import { createDrawContext, type GfxKind } from "../../../../platform/web/src/gfx";
import { NightRenderer } from "../render/frame";
import { EDGE_MARGIN_TILES } from "../../../../platform/web/src/city/mapFit";
// @ts-ignore vite 的 ?raw 导入；有没有 vite/client 类型声明都不影响
import defaultCityConfig from "../../../../platform/config/city.jsonc?raw";
import defaultGameConfig from "../../config/daijia.jsonc?raw";

function mulberry32(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

interface Sim {
  default: () => Promise<unknown>;
  install_config: (city: string, game: string) => string;
  new_state_json: () => string;
  new_night: (state: string, ctx: string, seed: number) => void;
  tick: () => boolean;
  snapshot_json: () => string;
  city_json: () => string;
}

async function main() {
  const q = new URLSearchParams(location.search);
  const force = (q.get("gfx") as GfxKind | null) ?? undefined;
  Math.random = mulberry32(12345); // 车流、烟雾、雨丝都用 Math.random；种子固定两边才可比

  const sim = (await import("../wasm/web/daijia.js")) as unknown as Sim;
  await sim.default();
  sim.install_config(defaultCityConfig as string, defaultGameConfig as string);
  const city = parseCity(sim.city_json());
  sim.new_night(sim.new_state_json(), JSON.stringify({ ownedSlots: [], fareBonusPct: 0 }), 20261121);
  for (let i = 0; i < 1200; i++) sim.tick(); // 18:00 + 1200×0.25 分钟 ≈ 23:00，已经天黑，有订单有司机
  const snap = JSON.parse(sim.snapshot_json()) as Snapshot;

  const cv = document.getElementById("cv") as HTMLCanvasElement;
  const { ctx, kind } = createDrawContext(cv, { force });
  const renderer = new NightRenderer(cv, ctx, city, buildCityHD(city, snap.season, EDGE_MARGIN_TILES), EDGE_MARGIN_TILES);
  renderer.startNight(snap.season, snap.wx);

  const frame = (i: number) =>
    renderer.render(1000 + i * 16, snap, snap.season, snap.wx, snap.dark, snap.car, null);
  for (let i = 0; i < 90; i++) frame(i); // 先跑 90 帧，让车流铺开

  (window as unknown as { __gfx: unknown }).__gfx = {
    kind,
    capture() {
      frame(90);
      return { url: cv.toDataURL("image/png"), width: cv.width, height: cv.height, quads: cv.dataset.quads ?? null, calls: cv.dataset.calls ?? null };
    },
  };
  document.documentElement.dataset.ready = "1";
}

void main();
