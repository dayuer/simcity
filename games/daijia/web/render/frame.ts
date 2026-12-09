// 每帧的动态层：夜幕、骑手、订单气泡、封桥、选中、天气粒子、路口车辆。
// 骑手/订单位置来自 sim 的 Snapshot；粒子、路口车辆是纯视觉（Math.random 即可）。

import type { Snapshot } from "../core/api/gen";
import { stepRivalRiders, type RivalRider } from "../core/district/riders";
import { planDriverSprites } from "./driverSprites";
import { corners, drawCar, drawPoliceLights, gfxFlush, glow, headlight, softDisc, hexA, outlineSprite, pin, px, rect, sprite, text, text5, text5W, textW, type Ctx2D } from "../../../../platform/web/src/gfx/pixel";
import { DRIVER_SCALE, SCOOT, scooterOrigin, SCOOT_P, SCOOT_P_REST, SCOOT_P_RIVALS } from "../art/scooter";
import { H, MW, TS, W, type CityData, type CityLayers } from "../../../../platform/web/src/city/city";
import { MIN_MS } from "../core/night/controller";
import {
  advance,
  blockedAhead,
  boxClear,
  moveInOcc,
  edgeEntries,
  edgeExits,
  entryFree,
  intersections,
  lanePos,
  legalRoute,
  occupancy,
  signalAt,
} from "../../../../platform/web/src/city/traffic";
import { buildCityHD, HD } from "../../../../platform/web/src/city/cityHD";
import { drawCarHD, quarter, type CarVariant } from "../../../../platform/web/src/city/sprites4x";
import type { LayerName, TileRect, TiledCity } from "../../../../platform/web/src/gfx/tiles";
import { Garage } from "./garage";
import { findParkingLot, parkingGeo } from "../../../../platform/web/src/city/parking";
import { Riverside } from "../../../../platform/web/src/city/people";
import { EDGE_MARGIN_TILES } from "../../../../platform/web/src/city/mapFit";

const CAR_COLS = ["#e9ecf2", "#1d1f26", "#b8bec9", "#9b2a2a", "#2a4f8f", "#c9c2b0", "#3a5d4a", "#e0b33a", "#5a5f6e"];

/** 各季节入夜的天黑参数（原型 DUSK）。 */
const DUSK: Record<string, [number, number]> = {
  spring: [0.22, 19 * 60], summer: [0.1, 19.75 * 60], autumn: [0.3, 18.8 * 60], winter: [0.5, 18.25 * 60],
};

/** 路上的车辆（纯视觉）：只沿路面格子走，速度按游戏时间算。 */
interface Traffic {
  path: number[]; seg: number; frac: number; col: string; sp: number; police?: boolean;
  /** 还在城外、离入口还有几格（开进城之前在郊区那段路上直行）。 */
  pre?: number;
  /** 已经开出城、在郊区那段路上又开了几格（开够 EDGE_MARGIN_TILES 才消失）。 */
  post?: number;
  /** 停车楼的车：toGarage 从城边开来进楼；fromGarage 从楼里出来去店门口或出城。 */
  kind?: "toGarage" | "fromGarage";
  /** fromGarage 的终点是店门口（到了在门口停下、淡出），不是出城口。 */
  toVenue?: boolean;
  /** 到了店门口那格路：从路上拐进店门口的地块（离开路面），进了地块再淡出。t 0 → 1。 */
  into?: { x0: number; y0: number; x1: number; y1: number; t: number };
  /** 上一帧画在哪（验收「车不凭空出现 / 消失」用）；没有就是这一帧刚出现。 */
  last?: { x: number; y: number };
  /** 是交接来的（停车楼放出来的、开场铺的），出现在城里是正常的。 */
  handed?: boolean;
}

/** 粒子（雨/雪/花瓣/落叶，纯视觉）。 */
interface Particle { x: number; y: number; ph: number; s: number; v: number }

const clamp = (v: number, a: number, b: number) => (v < a ? a : v > b ? b : v);

/** 路上的车每游戏分钟走几格：和 sim 里代驾开车一样（config drivers.car_speed = 4 格/分钟，v52 起）。 */
export const TRAFFIC_TILES_PER_MIN = 4;
/** 畅通路格的通行成本（sim 的 path::FREE，是成本的单位，不是玩法数值）。 */
const ROAD_FREE_COST = 10;
/** 路况三档的叠色（缓行黄、拥堵橙、严重红）。 */
const JAM_COLORS = ["#ffd34d", "#ff9a3c", "#ff4a3c"];
/** 路况色块的最大不透明度（严重档）。 */
const JAM_ALPHA = 0.24;
/** 路况换档时淡入淡出用的真实时间（毫秒）。 */
const JAM_FADE_MS = 1200;
/** 同时在路上的装饰车辆数。 */
const TRAFFIC_N = 12;
/** 爆单期间路上的警车数。 */
const POLICE_N = 2;
/** 交警查酒驾的爆单持续 120 分钟；剩余时长不超过这个数的爆单才算交警（直播带火是 240 分钟）。 */
const POLICE_BOOST_MAX_MIN = 150;

/** 车 / 司机在路线上的像素位置：按交通规则包算（靠右、在自己车道里、四车道分上下行）。 */
function posOf(a: { path: number[]; seg: number; frac: number; pre?: number; post?: number }) {
  // 城外那一段：沿入口 / 出口的车道方向直线外推
  if (a.pre && a.pre > 0) {
    const p = lanePos(a.path, 0, 0);
    return { ...p, x: p.x - p.dx * a.pre * TS, y: p.y - p.dy * a.pre * TS };
  }
  if (a.post !== undefined && a.path.length >= 2) {
    const p = lanePos(a.path, a.path.length - 2, 1);
    return { ...p, x: p.x + p.dx * a.post * TS, y: p.y + p.dy * a.post * TS };
  }
  return lanePos(a.path, a.seg, a.frac);
}

export class NightRenderer {
  private traffic: Traffic[] = [];
  /** 这一帧封着的格子（封桥）：装饰车和装饰骑手都不进。 */
  private closedNow = new Set<number>();
  /** 东方小区停车楼（纯画面）：楼里停了几辆、进出闸那几步。 */
  private garage: Garage | null = null;
  /** 停车楼门口那格路、店门口那些格路（出楼的车开去这些地方）。 */
  private garageEnt = -1;
  private venueEnts: number[] = [];
  /** 店门口那格路 → 拐进去停在地块里的那一点。 */
  private venueDoor = new Map<number, { x: number; y: number }>();
  /** 多久后再从城边叫一辆车来停（游戏分钟）。 */
  private garageArriveIn = 0;
  /** 这一晚的季节（窗口变了重画图层时用）。 */
  private season = "summer";
  /** 江边花园的人（纯画面）。 */
  private riverside: Riverside;
  /** 验收用：车在城里突然冒出来 / 突然没了的次数（正常应为 0）。 */
  pops = 0;
  /** 路况：每格正在显示的档位（0–3 的小数，向快照里的档位渐变）。 */
  private jam = new Map<number, number>();
  /** 路况：每格当前的通行成本（装饰车流按它减速）。 */
  private jamCost = new Map<number, number>();
  private jamNow: number | null = null;
  private particles: Particle[] = [];
  private smokes: { x: number; y: number; life: number }[] = [];
  /** 世界坐标成单收入飘字（+¥XX），Web 与微信小游戏共享。 */
  private floats: { x: number; y: number; text: string; born: number }[] = [];
  private lastDoneCount = 0;
  private lastCashSeen = 0;
  private prevDrivingPos = new Map<number, { x: number; y: number }>();
  private fx: "rain" | "snow" | "petal" | "leaf" | null = null;
  private stormFlash = 0;
  private rivalRiders: RivalRider[] = [];
  private roadSet: Set<number>;
  /** 两个 tick 之间的插值：上一个快照和这一帧在两 tick 之间的进度（0–1）。 */
  private prevSnap: Snapshot | null = null;
  /** 上一快照的司机按 id 索引：driverPos 每帧每个司机都要查，线性 find 在几百上千司机时是 O(n²)。 */
  private prevDrivers = new Map<number, Snapshot["drivers"][number]>();
  private subTick = 1;
  /** 换季时更新 4x 城市图层（由小游戏 / Web 在跨季重烘后调用）。 */
  setLayers(layers: CityLayers): void {
    this.layers = layers;
  }

  /** 设置这一帧的插值（夜里每帧调用；不调用就直接画快照位置）。 */
  setInterp(prev: Snapshot | null, k: number): void {
    if (prev !== this.prevSnap) this.prevDrivers = new Map((prev?.drivers ?? []).map((d) => [d.id, d]));
    this.prevSnap = prev;
    this.subTick = clamp(k, 0, 1);
  }
  /** 白天背景城市（没有游戏时钟）：路上的车按 1X 真实时间走。 */
  ambient = false;
  private lastT: number | null = null;
  private lastNow: number | null = null;
  /** 最近一帧的夜幕浓度（郊区层跟着变暗）。 */
  lastDark = 0;
  /** 每个订单气泡的命中框（点选用）。 */
  bubbleRects = new Map<number, { x: number; y: number; w: number; h: number }>();

  constructor(
    private cv: Pick<HTMLCanvasElement, "width" | "height"> & { dataset: DOMStringMap },
    private ctx: Ctx2D,
    private city: CityData,
    private layers: CityLayers,
    /** 城市四周往外扩了几格（底图按这个画好了，铺满可视窗口）。 */
    private margin = EDGE_MARGIN_TILES,
  ) {
    // 画布像素是世界坐标的 HD 倍（4 倍精度地图）；下面画东西仍用世界坐标（每格 8 单位）
    cv.width = (W + 2 * margin * TS) * HD;
    cv.height = (H + 2 * margin * TS) * HD;
    ctx.imageSmoothingEnabled = false;
    this.roadSet = new Set(city.roadTiles);
    this.buildSignals();
    this.riverside = new Riverside(city.blocks);
    const pk = findParkingLot(city.lots);
    if (pk) {
      this.garage = new Garage(parkingGeo(pk));
      this.garageEnt = pk.ent;
      this.venueEnts = city.venues.map((i) => city.lots[i].ent).filter((e) => e !== pk.ent && this.roadSet.has(e));
      for (const i of city.venues) {
        const l = city.lots[i];
        // 和 city.ts 画地块的内框一致（四周留 3 像素）：从出入口那条边往里开 5 像素
        const edge = l.up ? l.y0 * TS + 3 : (l.y1 + 1) * TS - 3;
        this.venueDoor.set(l.ent, { x: l.ex * TS + 4, y: l.up ? edge + 5 : edge - 5 });
      }
    }
  }

  // ---- 交通：规则在 ./traffic（规则包），这里只负责生成车、推进和画 ----
  private xs!: ReturnType<typeof intersections>;
  private entries: { tile: number; heading: number }[] = [];
  private exits: number[] = [];
  /** 信号灯用的游戏时钟（分钟），跟车一样按游戏时间走。 */
  private sigClock = 0;
  /** 这一帧是不是在交警查酒驾的爆单时段：是的话放警车进城。 */
  private boostActive = false;
  private boostSeenUntil: number | null = null;
  private policeBoost = false;

  private buildSignals() {
    this.xs = intersections(this.roadSet);
    this.entries = edgeEntries(this.roadSet);
    this.exits = edgeExits(this.roadSet);
  }

  private light(id: number) {
    return signalAt(this.sigClock, (id * 0.37) % 1);
  }

  /** 从城市四边某个空着的入口开进来，去另一边的出口；入口都占着返回 null。 */
  private spawnCar(): Traffic | null {
    const occ = occupancy(this.traffic);
    for (let k = 0; k < 20; k++) {
      const e = this.entries[Math.floor(Math.random() * this.entries.length)];
      if (!e || !entryFree(e.tile, e.heading, occ)) continue;
      const x = this.exits[Math.floor(Math.random() * this.exits.length)];
      const p = legalRoute(this.roadSet, e.tile, x, e.heading);
      if (p && p.length > 6 && !p.some((t) => this.closedNow.has(t))) {
        // 警车只在爆单时出现（交警查酒驾 → 代驾单暴涨）：爆单期间路上保持两辆，平时一辆都不放
        const police = this.boostActive && this.traffic.filter((t) => t.police).length < POLICE_N;
        return {
          path: p, seg: 0, frac: 0, police,
          col: police ? "#eef1f6" : CAR_COLS[Math.floor(Math.random() * CAR_COLS.length)],
          sp: 0.85 + Math.random() * 0.25,
          pre: this.margin + 1,
        };
      }
    }
    return null;
  }

  /**
   * 停车楼：隔一阵从城边叫一辆车开来停（按交通规则开到门口那格路）；
   * 楼里的车出来后开到门口那格路，等那格空了并进车流，开去某家店门口或出城。
   */
  private stepGarage(gameMin: number, carK: number) {
    const g = this.garage!;
    const inbound = this.traffic.filter((a) => a.kind === "toGarage").length;
    this.garageArriveIn -= gameMin;
    if (this.garageArriveIn <= 0 && inbound < 3 && g.wantsArrival(inbound)) {
      const occ = occupancy(this.traffic);
      for (let k = 0; k < 10; k++) {
        const e = this.entries[Math.floor(Math.random() * this.entries.length)];
        if (!e || !entryFree(e.tile, e.heading, occ)) continue;
        const p = legalRoute(this.roadSet, e.tile, this.garageEnt, e.heading);
        if (!p || p.length < 4) continue;
        this.traffic.push({
          path: p, seg: 0, frac: 0, kind: "toGarage",
          col: CAR_COLS[Math.floor(Math.random() * CAR_COLS.length)],
          sp: 0.85 + Math.random() * 0.25,
          pre: this.margin + 1,
        });
        break;
      }
      this.garageArriveIn = 1 + Math.random() * 2;
    }
    const plan = (): number[] | null => {
      // 七成开去店里，三成出城
      const toVenue = this.venueEnts.length > 0 && Math.random() < 0.7;
      const target = toVenue
        ? this.venueEnts[Math.floor(Math.random() * this.venueEnts.length)]
        : this.exits[Math.floor(Math.random() * this.exits.length)];
      if (target === undefined) return null;
      return legalRoute(this.roadSet, this.garageEnt, target, 0);
    };
    const ready = g.update(gameMin, carK, plan);
    if (ready.length === 0) return;
    const occ = occupancy(this.traffic.filter((a) => a.post === undefined && !a.into));
    const venues = new Set(this.venueEnts);
    for (const r of ready) {
      const t0 = r.path[0];
      if (occ.at.get(t0)?.length || occ.to.get(t0)?.length) continue; // 门口那格有车，等一等
      this.traffic.push({
        path: r.path, seg: 0, frac: 0, kind: "fromGarage",
        toVenue: venues.has(r.path[r.path.length - 1]),
        handed: true,
        col: r.col,
        sp: 0.85 + Math.random() * 0.25,
      });
      g.handedOff(r.path);
    }
  }

  /** 画红绿灯：每个路口四角各一个灯头（左上那颗管东西向，右下那颗管南北向）。 */
  private drawSignals(c: Ctx2D, nk: number) {
    const col = { g: "#3ee07a", y: "#ffd24a", r: "#ff4a4a" } as const;
    for (let id = 0; id < this.xs.list.length; id++) {
      const tiles = this.xs.list[id];
      const st = this.light(id);
      const txs = tiles.map((g) => g % MW);
      const tys = tiles.map((g) => Math.floor(g / MW));
      const x0 = Math.min(...txs) * TS - 2;
      const y0 = Math.min(...tys) * TS - 2;
      const x1 = (Math.max(...txs) + 1) * TS;
      const y1 = (Math.max(...tys) + 1) * TS;
      for (const [cx, cy] of [[x0, y0], [x1, y0], [x0, y1], [x1, y1]] as const) {
        // 灯箱（4 倍像素）：深色外壳，左上一盏管东西向，右下一盏管南北向
        quarter(c, () => {
          rect(c, cx * 4, cy * 4, 7, 7, "#15161c");
          rect(c, cx * 4, cy * 4, 7, 1, "#2a2c34");
          rect(c, cx * 4 + 1, cy * 4 + 1, 3, 3, col[st.ew]);
          rect(c, cx * 4 + 4, cy * 4 + 4, 2, 2, col[st.ns]);
        });
        if (nk > 0.2) {
          c.globalCompositeOperation = "lighter";
          c.globalAlpha = 0.35 * nk;
          rect(c, cx - 1, cy - 1, 2, 2, col[st.ew]);
          rect(c, cx + 1, cy + 1, 2, 2, col[st.ns]);
          c.globalAlpha = 1;
          c.globalCompositeOperation = "source-over";
        }
      }
    }
  }

  setRivalRiders(riders: RivalRider[]): void {
    this.rivalRiders = riders;
  }

  /** 开一晚时重置视觉状态（路口车辆、粒子按天气重建）。 */
  /** 可视窗口变了：按新的外扩格数重画图层（季节用开场时的）。 */
  rebuildWorld(margin: number): void {
    this.setWorld(margin, buildCityHD(this.city, this.season, margin));
  }

  /** 换一套按新外扩格数画好的图层，画布跟着变大变小。 */
  setWorld(margin: number, layers: CityLayers): void {
    this.margin = margin;
    this.layers = layers;
    this.tiles = null; // 分块按旧的外扩格数切的，要重新建
    this.cv.width = (W + 2 * margin * TS) * HD;
    this.cv.height = (H + 2 * margin * TS) * HD;
    this.ctx.imageSmoothingEnabled = false;
  }

  /**
   * 分块地图（小游戏用）：设了就只画和 viewTiles 相交的块，不设就整张底图一次画完（网页）。
   * viewTiles 是当前视口的世界格范围，由入口每帧更新。
   */
  tiles: TiledCity | null = null;
  viewTiles: TileRect | null = null;
  /** 画一层底图：分块时逐块 drawImage（块在世界单位里的位置 = 格 × TS，边界都是整数），否则整张。 */
  private drawLayer(c: Ctx2D, name: LayerName, wb: { x: number; y: number; w: number; h: number }) {
    const t = this.tiles;
    if (!t || !this.viewTiles) {
      c.drawImage(this.layers[name], wb.x, wb.y, wb.w, wb.h);
      return;
    }
    // 每帧第一层（base）开头做一次「本帧用到哪些块、淘汰谁」，后两层复用
    const vis = name === "base" ? t.beginFrame(this.viewTiles) : t.visibleBlocks(this.viewTiles);
    for (const b of vis) {
      const img = t.canvasOf(b, name) as unknown as HTMLCanvasElement;
      c.drawImage(img, b.rect.x0 * TS, b.rect.y0 * TS, (b.rect.x1 - b.rect.x0) * TS, (b.rect.y1 - b.rect.y0) * TS);
    }
  }

  /** 世界（城市 + 外扩）在世界坐标里的范围。 */
  private bounds() {
    const mp = this.margin * TS;
    return { x: -mp, y: -mp, w: W + 2 * mp, h: H + 2 * mp };
  }

  /**
   * 接手另一个渲染器的整条街（白天背景 ↔ 夜里）：路上的车、停车楼、江边的人、红绿灯时钟原样接过来，
   * 车接着在原来的位置开，不会一下子全换位置。
   */
  adoptStreet(o: NightRenderer): void {
    this.traffic = o.traffic;
    this.garage = o.garage;
    this.garageArriveIn = o.garageArriveIn;
    this.riverside = o.riverside;
    this.sigClock = o.sigClock;
  }

  startNight(season: string, wx: string) {
    this.season = season;
    this.boostActive = false;
    this.boostSeenUntil = null;
    this.policeBoost = false;
    // 接手了别的渲染器的车流就接着开（警车也照常开出城，不凭空消失）；只有第一次（页面刚打开、路上还没有车）才铺一层车
    for (let i = this.traffic.length > 0 ? TRAFFIC_N : 0; i < TRAFFIC_N; i++) {
      const car = this.spawnCar();
      if (!car) break;
      const seg = Math.floor(Math.random() * Math.max(1, car.path.length - 3));
      if (!occupancy(this.traffic).at.get(car.path[seg])?.length) car.seg = seg;
      car.pre = 0; // 开场铺好的车已经在城里
      car.handed = true;
      this.traffic.push(car);
    }
    this.lastT = null;
    this.lastNow = null;
    this.fx = wx === "rain" || wx === "storm" ? "rain" : wx === "snow" ? "snow"
      : (wx === "sun" || wx === "cloud") && season === "spring" ? "petal"
        : (wx === "sun" || wx === "cloud") && season === "autumn" ? "leaf" : null;
    const counts: Record<string, number> = { rain: wx === "storm" ? 220 : 110, snow: 150, petal: 26, leaf: 30 };
    const n = this.fx ? counts[this.fx] ?? 0 : 0;
    this.particles = [];
    for (let i = 0; i < n; i++) {
      this.particles.push({
        x: this.bounds().x + Math.random() * this.bounds().w, y: this.bounds().y + Math.random() * this.bounds().h, ph: Math.random() * 6.28,
        s: Math.random() < 0.25 ? 2 : 1,
        v: this.fx === "rain" ? (wx === "storm" ? 3.4 + Math.random() * 1.4 : 2.4 + Math.random() * 1.2)
          : this.fx === "snow" ? 0.25 + Math.random() * 0.35 : 0.15 + Math.random() * 0.2,
      });
    }
    this.smokes = [];
    this.stormFlash = 0;
  }

  darkness(season: string, t: number, wxDark: number): number {
    const [d0, de] = DUSK[season] ?? DUSK.spring;
    const NIGHT_START = 18 * 60;
    const d = t < de ? d0 + (0.65 - d0) * ((t - NIGHT_START) / (de - NIGHT_START)) : t < 27 * 60 ? 0.65 : 0.65 - 0.17 * ((t - 27 * 60) / 60);
    return clamp(d + wxDark, 0, 0.78);
  }

  /** 画一帧。sel：选中的订单 id / 司机 id。 */
  /** 路况叠色：快照里的档位变了就在 JAM_FADE_MS 内渐变过去，不闪。 */
  private drawJams(now: number, snap: Snapshot) {
    const target = new Map<number, number>();
    this.jamCost.clear();
    for (const [tile, level, cost] of snap.congestion ?? []) {
      target.set(tile, level);
      this.jamCost.set(tile, cost);
    }
    const step = this.jamNow === null ? 3 : (Math.max(0, now - this.jamNow) / JAM_FADE_MS) * 3;
    this.jamNow = now;
    for (const tile of target.keys()) if (!this.jam.has(tile)) this.jam.set(tile, 0);
    const c = this.ctx;
    for (const [tile, shown] of this.jam) {
      const want = target.get(tile) ?? 0;
      const v = shown < want ? Math.min(want, shown + step) : Math.max(want, shown - step);
      if (v <= 0) {
        this.jam.delete(tile);
        continue;
      }
      this.jam.set(tile, v);
      c.globalAlpha = (JAM_ALPHA * v) / 3;
      rect(c, (tile % MW) * TS, Math.floor(tile / MW) * TS, TS, TS, JAM_COLORS[Math.max(0, Math.ceil(v) - 1)]);
    }
    c.globalAlpha = 1;
  }

  render(now: number, snap: Snapshot, season: string, wx: string, wxDark: number, carK: number, sel: { k: "o" | "d"; id: number } | null) {
    const c = this.ctx;
    const t = snap.t;
    c.globalCompositeOperation = "source-over";
    c.globalAlpha = 1;
    // 画布铺满整个世界（城市 + 四周外扩）；城市本体的左上角在世界坐标 (0, 0)
    c.setTransform(1, 0, 0, 1, 0, 0);
    c.clearRect(0, 0, this.cv.width, this.cv.height);
    const wb = this.bounds();
    c.setTransform(HD, 0, 0, HD, -wb.x * HD, -wb.y * HD);
    c.imageSmoothingEnabled = false;
    this.drawLayer(c, "base", wb);

    // 水面反光（细的一道）
    for (const s of this.layers.shimmer) {
      if (Math.sin(now / 520 + s.ph) > 0.55) rect(c, s.x, s.y + 0.25, 2, 0.5, "#6aa2d6");
    }

    this.drawJams(now, snap);

    // 路口车辆（天黑前）
    const tps: { x: number; y: number; dx: number; dy: number }[] = [];
    const policePs: { x: number; y: number; dx: number; dy: number }[] = [];
    // 这一帧过了多少游戏分钟：夜里按 snap.t 走（暂停就停、倍速就快）；
    // 白天的背景城市没有游戏时钟，按 1X 的真实时间走。
    let gameMin: number;
    if (this.ambient) {
      gameMin = this.lastNow === null ? 0 : Math.min(0.5, (now - this.lastNow) / MIN_MS);
    } else {
      // 连续的游戏时间：快照的 t 加上两 tick 之间走过的部分（1 tick = 0.25 分钟）
      const tNow = t + (this.prevSnap ? this.subTick * 0.25 : 0);
      gameMin = this.lastT === null ? 0 : Math.max(0, Math.min(5, tNow - this.lastT));
      this.lastT = tNow;
    }
    if (this.ambient) this.lastT = t;
    this.lastNow = now;
    this.sigClock += gameMin;
    // 开出城的车不占城边出口那一格（不挡后车）
    const occ = occupancy(this.traffic.filter((a) => a.post === undefined && !a.into));
    const xOf = (tile: number) => this.xs.byTile.get(tile);
    const inBox = (tile: number) => this.xs.byTile.has(tile);
    const lightFor = (xid: number, horiz: boolean) => (horiz ? this.light(xid).ew : this.light(xid).ns);
    this.closedNow = new Set(snap.closed);
    const closedNow = this.closedNow;
    const arrived: Traffic[] = [];
    for (const a of this.traffic) {
      // 到了店门口：拐进店门口的地块（已经不占路面），进去以后淡出
      if (a.into) {
        a.into.t += gameMin * carK * 1.6;
        if (a.into.t >= 1) arrived.push(a);
        continue;
      }
      let dist = a.sp * TRAFFIC_TILES_PER_MIN * carK * gameMin;
      // 堵着的路格开得慢（和 sim 里按通行成本减速一致）
      dist *= ROAD_FREE_COST / (this.jamCost.get(a.path[a.seg]) ?? ROAD_FREE_COST);
      // 城外进城那段：直行，不看灯、不让行
      if (a.pre && a.pre > 0) {
        const used = Math.min(a.pre, dist);
        a.pre -= used;
        dist -= used;
      }
      // 已经开出城：顺着郊区的路再开几格就不画了
      if (a.post !== undefined) {
        a.post += dist;
        if (a.post >= this.margin + 1) arrived.push(a);
        continue;
      }
      if (dist <= 0) continue;
      const prevAt = a.path[a.seg];
      const prevTo = a.path[a.seg + 1];
      const done = advance(a, dist, {
        lightFor,
        xOf,
        // 封桥：不进封着的格子（已经在里面的车可以开出来）
        blocked: (ag, nxt, dir) =>
          (closedNow.has(nxt) && !closedNow.has(ag.path[ag.seg]!)) || blockedAhead(ag, nxt, dir, occ, inBox),
        canEnterBox: (ag, xid) => boxClear(ag, this.xs.list[xid], occ),
      });
      moveInOcc(occ, a, prevAt, prevTo);
      if (done) {
        if (a.kind === "toGarage" && this.garage) {
          // 开到停车楼门口：交给停车楼，开进门洞
          this.garage.admit(a.col, lanePos(a.path, a.path.length - 2, 1));
          arrived.push(a);
        } else if (a.toVenue && this.venueDoor.has(a.path[a.path.length - 1])) {
          const from = lanePos(a.path, a.path.length - 2, 1);
          const door = this.venueDoor.get(a.path[a.path.length - 1])!;
          a.into = { x0: from.x, y0: from.y, x1: door.x, y1: door.y, t: 0 };
          const here = occ.at.get(a.path[a.seg]);
          const k = here ? here.indexOf(a) : -1;
          if (here && k >= 0) here.splice(k, 1);
        } else {
          a.post = 0;
        }
      }
    }
    // 开到城边出口的车开出城，再从某个入口放新车进来
    const inCity = (q?: { x: number; y: number }) => !!q && q.x > 1 && q.x < W - 1 && q.y > 1 && q.y < H - 1;
    for (const a of arrived) {
      // 正常离开：开出城（post）、开进停车楼（交给停车楼）、拐进店里淡出（into）。其它在城里消失的都算凭空消失
      const ok = a.post !== undefined || a.kind === "toGarage" || a.into !== undefined;
      if (!ok && inCity(a.last)) this.pops++;
    }
    if (arrived.length) this.traffic = this.traffic.filter((a) => !arrived.includes(a));
    // 只有「交警夜查酒驾」那种爆单才放警车（sim 的夜间事件，持续 120 分钟）；
    // 博主直播带来的单量上涨持续 240 分钟，不是交警，不放警车。快照里只有结束时间，第一次看到时按剩余时长区分。
    if (snap.boostUntil !== this.boostSeenUntil) {
      this.boostSeenUntil = snap.boostUntil;
      this.policeBoost = snap.boostUntil !== null && snap.boostUntil - snap.t <= POLICE_BOOST_MAX_MIN;
    }
    this.boostActive = !this.ambient && this.policeBoost && snap.boostUntil !== null && snap.t < snap.boostUntil;
    // 爆单一开始，警车马上从城边开进来（可以超出平时的车辆数）
    const policeNow = this.traffic.filter((a) => a.police).length;
    const want = TRAFFIC_N + (this.boostActive ? Math.max(0, POLICE_N - policeNow) : 0);
    while (this.traffic.filter((a) => !a.kind).length < want) {
      const car = this.spawnCar();
      if (!car) break;
      this.traffic.push(car);
    }
    this.cv.dataset.pops = String(this.pops);
    this.cv.dataset.police = String(this.traffic.filter((a) => a.police).length);
    if (this.garage) {
      this.stepGarage(gameMin, carK);
      // 调试/验收用：楼里几辆 / 正开来停的 / 出楼在路上的
      this.cv.dataset.garage = `${this.garage.count}/${this.traffic.filter((x) => x.kind === "toGarage").length}/${this.traffic.filter((x) => x.kind === "fromGarage").length}`;
    }
    this.riverside.update(gameMin);
    this.riverside.draw(c);
    if (this.garage) for (const p of this.garage.draw(c, now)) tps.push(p);
    for (const a of this.traffic) {
      let p = posOf(a);
      if (a.into) {
        const t = Math.min(1, a.into.t);
        // 先横着对准门口，再竖着拐进去；后半段淡出
        const x = a.into.x0 + (a.into.x1 - a.into.x0) * Math.min(1, t * 3);
        const y = a.into.y0 + (a.into.y1 - a.into.y0) * Math.max(0, (t - 0.2) / 0.8);
        const dy = Math.sign(a.into.y1 - a.into.y0);
        p = { x, y, dx: t < 0.2 ? Math.sign(a.into.x1 - a.into.x0) || 0 : 0, dy: t < 0.2 ? 0 : dy };
        if (t < 0.2 && p.dx === 0) p.dy = dy;
        c.globalAlpha = t < 0.6 ? 1 : Math.max(0, (1 - t) / 0.4);
      } else tps.push(p);
      if (!a.last && !a.handed && inCity(p)) this.pops++; // 不是从城外开进来的，凭空出现
      a.last = { x: p.x, y: p.y };
      const carVar: CarVariant = a.police ? "police" : a.col === "#1d1f26" || a.col === "#5a5f6e" ? "suv" : "sedan";
      drawCarHD(c, p.x, p.y, p.dx, p.dy, a.col, carVar);
      c.globalAlpha = 1;
      if (a.police) {
        drawPoliceLights(c, p.x, p.y, p.dx, p.dy, now, 0);
        policePs.push(p);
      }
    }

    // 夜幕（傍晚 18:00–19:30 带暖橘紫暮色过渡，入夜后沉入深蓝夜幕）
    const dk = this.darkness(season, t, wxDark);
    this.lastDark = dk;
    const nk = clamp((dk - 0.15) / 0.5, 0, 1);
    const dusk = clamp(1 - Math.abs(dk - 0.24) / 0.22, 0, 1);
    const rSky = Math.round(9 + dusk * 44);
    const gSky = Math.round(12 + dusk * 16);
    const bSky = Math.round(40 + dusk * 8);
    c.fillStyle = `rgba(${rSky},${gSky},${bSky},${dk})`;
    c.fillRect(wb.x, wb.y, wb.w, wb.h);
    c.globalAlpha = nk;
    this.drawLayer(c, "lit", wb);
    c.globalAlpha = 1;
    c.globalCompositeOperation = "lighter";
    c.globalAlpha = nk * 0.9;
    this.drawLayer(c, "glowC", wb);
    c.globalAlpha = 1;
    for (const p of tps) headlight(c, p.x, p.y, p.dx, p.dy, nk);
    // 警车顶灯在夜幕之上再画一遍：灯本身更亮，天黑时带红蓝光晕
    for (const p of policePs) drawPoliceLights(c, p.x, p.y, p.dx, p.dy, now, Math.max(0.35, nk));
    c.globalCompositeOperation = "source-over";
    this.drawSignals(c, nk);
    this.garage?.drawSign(c);
    c.globalCompositeOperation = "lighter";

    // 霓虹
    for (const ne of this.layers.neons) {
      const flick = !ne.steady && Math.sin(now / 90 + ne.ph * 7) > 0.93;
      if (flick) continue;
      const pulse = 0.75 + 0.25 * Math.sin(now / 600 + ne.ph);
      c.globalAlpha = 0.35 * pulse * nk;
      rect(c, ne.x - 2, ne.y - 2, textW(ne.s) + 4, 9, ne.col);
      c.globalAlpha = 1;
    }
    c.globalCompositeOperation = "source-over";
    for (const ne of this.layers.neons) {
      if (!ne.s.trim()) continue;
      if (!ne.steady && Math.sin(now / 90 + ne.ph * 7) > 0.93) continue;
      text(c, ne.s, ne.x, ne.y, ne.col);
    }
    for (const [lx, ly] of this.layers.lanterns) {
      px(c, lx, ly, Math.sin(now / 400 + lx) > 0 ? "#ff5a3c" : "#ff2a1c");
    }

    // 烧烤摊的烟
    if (this.layers.smokes.length && Math.random() < 0.5) {
      const s = this.layers.smokes[Math.floor(Math.random() * this.layers.smokes.length)];
      this.smokes.push({ x: s.x + Math.random() * 2, y: s.y, life: 1 });
    }
    this.smokes = this.smokes.filter((p) => (p.life -= 0.012) > 0);
    for (const p of this.smokes) {
      p.y -= 0.12;
      p.x += Math.sin(p.life * 9) * 0.08;
      c.globalAlpha = p.life * 0.5;
      rect(c, Math.round(p.x), Math.round(p.y), 1, 1, "#c9c7d2");
    }
    c.globalAlpha = 1;

    // 封桥的护栏
    for (const i of snap.closed) {
      const x = (i % MW) * TS;
      const y = Math.floor(i / MW) * TS;
      for (let k = 0; k < 8; k += 2) {
        rect(c, x + k, y + 3, 2, 2, ((k >> 1) + i) % 2 ? "#ff5a3c" : "#f4f1e8");
      }
      if (Math.floor(now / 400 + i) % 2) px(c, x + 1, y + 1, "#ffb02e");
    }

    // 选中路线
    let selD: Snapshot["drivers"][number] | null = null;
    let selO: Snapshot["orders"][number] | null = null;
    if (sel?.k === "d") selD = snap.drivers.find((d) => d.id === sel.id) ?? null;
    if (sel?.k === "o") {
      selO = snap.orders.find((o) => o.id === sel.id) ?? null;
      if (selO && selO.d != null) selD = snap.drivers.find((d) => d.id === selO!.d) ?? null;
    }
    if (selD && !["idle", "off", "rest"].includes(selD.state)) {
      this.drawPathDots(selD.path, selD.seg + 1, selD.state === "driving" ? "#ffb02e" : "#43d3c8", now);
    }
    const pinFor = selO ?? (selD && selD.order != null ? snap.orders.find((o) => o.id === selD!.order) ?? null : null);
    if (pinFor) pin(c, (pinFor.destEnt % MW) * TS + 4, Math.floor(pinFor.destEnt / MW) * TS + 4, now);

    // 其他车队的装饰骑手（纯视觉，低精度经典像素小人，放大 19%）
    if (this.rivalRiders.length > 0) {
      // 骑手 speed≈0.05，×36 ≈ 1.8 格/游戏分钟，和 sim 里骑车一样（按游戏时间走，暂停就停）
      stepRivalRiders(this.rivalRiders, this.roadSet, gameMin * 36 * carK, MW, closedNow);
      const rivalScale = 1.19;
      for (const r of this.rivalRiders) {
        const p = posOf({ path: [r.prevTile, r.tile], seg: 0, frac: r.frac });
        const o = scooterOrigin(p.x, p.y, rivalScale);
        const flip = p.dx < 0;
        const pal = SCOOT_P_RIVALS[r.paletteIdx % SCOOT_P_RIVALS.length]!;
        outlineSprite(c, SCOOT, o.x, o.y, flip, "rgba(10,8,20,.65)", rivalScale);
        sprite(c, SCOOT, pal, o.x, o.y, flip, rivalScale);
      }
    }

    // 司机：同一位置排队的空闲 / 休息司机合成一张贴图并记人数，贴图总数封顶（见 driverSprites.ts）
    const vipDriverIds = new Set(snap.orders.filter((o) => o.kind === "vip" && o.d != null).map((o) => o.d!));
    const plan = planDriverSprites(
      snap.drivers.filter((d) => d.state !== "off" && d.state !== "away"),
      (d) => this.driverPos(d),
      { selectedId: selD?.id ?? null },
    );
    for (const sp of plan.sprites) {
      const d = sp.d;
      const p = sp.pos;
      if (d.state === "rest") {
        const o = scooterOrigin(p.x, p.y, DRIVER_SCALE);
        outlineSprite(c, SCOOT, o.x, o.y, false, "rgba(10,8,20,.85)", DRIVER_SCALE);
        sprite(c, SCOOT, SCOOT_P_REST, o.x, o.y, false, DRIVER_SCALE);
      } else if (d.state === "driving") {
        c.globalCompositeOperation = "lighter";
        headlight(c, p.x, p.y, p.dx, p.dy, nk);
        c.globalCompositeOperation = "source-over";
        const isVip = vipDriverIds.has(d.id);
        drawCarHD(c, p.x, p.y, p.dx, p.dy, isVip ? "#1d1f26" : CAR_COLS[0], isVip ? "vip" : "sedan");
        // 代驾公司的车：车顶一颗闪的琥珀色顶灯
        c.fillStyle = Math.floor(now / 300) % 2 ? "#ffb02e" : "#ffe2a0";
        c.fillRect(p.x - 0.5, p.y - 0.5, 1, 1);
      } else {
        const bob = d.state === "idle" ? Math.floor(now / 500 + d.id) % 2 : 0;
        const o = scooterOrigin(p.x, p.y, DRIVER_SCALE);
        const flip = p.dx < 0;
        outlineSprite(c, SCOOT, o.x, o.y - bob, flip, "rgba(10,8,20,.85)", DRIVER_SCALE);
        sprite(c, SCOOT, SCOOT_P, o.x, o.y - bob, flip, DRIVER_SCALE);
      }
      if (sp.count > 1) {
        // 排队人数角标：贴图右上角的小牌子
        const label = String(sp.count);
        const bw = textW(label) + 4;
        const bx = Math.round(p.x) + 3;
        const by = Math.round(p.y) - Math.round(11 * DRIVER_SCALE);
        rect(c, bx - 1, by - 1, bw + 2, 9, "#0a0b14");
        rect(c, bx, by, bw, 7, "#ffb02e");
        text(c, label, bx + 2, by + 1, "#1a1206");
      }
      if (selD === d && Math.floor(now / 250) % 2) {
        const x = Math.round(p.x);
        const y = Math.round(p.y) - (d.state === "driving" ? 0 : Math.round(4 * DRIVER_SCALE));
        const half = Math.round(8 * DRIVER_SCALE);
        corners(c, x - half, y - half, half * 2, half * 2, "#ffffff");
      }
    }

    // 订单气泡（只是信息：派单由小周自动完成，气泡不参与点选）
    const stack = new Map<number, number>();
    for (const o of snap.orders) {
      if (o.state === "ride") continue;
      const idx = stack.get(o.vEnt) ?? 0;
      stack.set(o.vEnt, idx + 1);
      const b = this.bubbleRect(o, idx);
      const left = o.pat - (t - o.t0);
      const urgent = o.state === "wait" && left < 4;
      const isSel = selO === o;
      // 已派单 = 绿边；还在等的用灰蓝（临近超时变黄、红），不再用绿色，免得和已派单混淆
      const border = o.state === "pick" ? "#3ddc84" : urgent ? "#ff5d6c" : left < 8 ? "#ffd24a" : "#8f93b8";
      const fill = o.state === "pick" ? "#ffb02e" : o.kind === "vip" ? "#ffe08a" : o.kind === "long" ? "#c4ecff" : "#f4f1ff";
      if (urgent && Math.floor(now / 200) % 2 && !isSel) continue;
      rect(c, b.x - 1, b.y - 1, b.w + 2, b.h + 2, "#0a0b14");
      rect(c, b.x, b.y, b.w, b.h, border);
      rect(c, b.x + 1, b.y + 1, b.w - 2, b.h - 2, fill);
      const tailY = o.vUp ? b.y - 2 : b.y + b.h;
      const tx = clamp(o.vEnt % MW, 0, MW - 1) * TS + 3;
      rect(c, Math.min(Math.max(tx, b.x + 1), b.x + b.w - 3), tailY, 3, 2, border);
      text5(c, "¥" + o.fare, b.x + 3, b.y + 2, o.state === "pick" ? "#2a1700" : "#20203a");
      if (o.state === "wait") {
        const k = clamp(left / o.pat, 0, 1);
        rect(c, b.x, b.y + b.h + (o.vUp ? 0 : 2), Math.max(1, Math.round(b.w * k)), 2, border);
      }
      if (o.kind !== "normal") {
        const tg = o.kind === "vip" ? "VIP" : ">>";
        const tw = textW(tg) + 4;
        const ty = o.vUp ? b.y + b.h + 4 : b.y - 9;
        rect(c, b.x - 1, ty - 1, tw + 2, 9, "#0a0b14");
        rect(c, b.x, ty, tw, 7, o.kind === "vip" ? "#ffd34a" : "#43d3c8");
        text(c, tg, b.x + 2, ty + 1, "#1a1206");
      }
      if (isSel) corners(c, b.x - 3, b.y - 3, b.w + 6, b.h + 6, Math.floor(now / 250) % 2 ? "#ffffff" : "#43d3c8");
    }

    // 事故点警报标记（世界坐标，小游戏与 Web 均可直观看到事发地点）
    for (const acc of snap.accidents ?? []) {
      if (t - acc.t > 45) continue;
      const ax = (acc.tile % MW) * TS + 4;
      const ay = Math.floor(acc.tile / MW) * TS - 2;
      const blink = Math.floor(now / 280) % 2 === 0;
      rect(c, ax - 5, ay - 7, 10, 9, "#0a0b14");
      rect(c, ax - 4, ay - 6, 8, 7, blink ? "#ff4757" : "#c02736");
      text(c, "!", ax - 1, ay - 5, "#ffffff");
    }

    // 成单 +¥ 收入飘字（监测已完成单数增量，在刚送完客的司机位置冒出）
    if (!this.ambient) {
      if (snap.done < this.lastDoneCount) {
        this.floats = [];
        this.lastDoneCount = snap.done;
        this.lastCashSeen = snap.cash;
        this.prevDrivingPos.clear();
      } else if (snap.done > this.lastDoneCount) {
        const gained = snap.cash - this.lastCashSeen;
        const deltaDone = snap.done - this.lastDoneCount;
        const per = Math.max(1, Math.round(gained / deltaDone));
        let spawned = 0;
        for (const d of snap.drivers) {
          const prevPos = this.prevDrivingPos.get(d.id);
          if (prevPos && d.state !== "driving" && spawned < deltaDone) {
            this.floats.push({ x: prevPos.x, y: prevPos.y - 6, text: `+¥${per}`, born: now });
            spawned++;
          }
        }
        if (spawned === 0 && gained > 0 && snap.drivers.length > 0) {
          const d0 = snap.drivers[0]!;
          const p0 = posOf(d0);
          this.floats.push({ x: p0.x, y: p0.y - 8, text: `+¥${gained}`, born: now });
        }
        this.lastDoneCount = snap.done;
        this.lastCashSeen = snap.cash;
      }
      this.prevDrivingPos.clear();
      for (const d of snap.drivers) {
        if (d.state === "driving") this.prevDrivingPos.set(d.id, posOf(d));
      }
      this.floats = this.floats.filter((f) => now - f.born < 1400);
      for (const f of this.floats) {
        const prog = (now - f.born) / 1400;
        const fy = Math.round(f.y - prog * 14);
        const tw = text5W(f.text) + 4;
        const fx = Math.round(f.x - tw / 2);
        c.globalAlpha = clamp(1 - prog * 0.85, 0.15, 1);
        rect(c, fx - 1, fy - 1, tw + 2, 9, "#0a0b14");
        rect(c, fx, fy, tw, 7, "#1a3b2a");
        text5(c, f.text, fx + 2, fy + 1, "#7be08a");
      }
      c.globalAlpha = 1;
    }

    // 天气粒子
    this.drawFx(now, wx);
    gfxFlush(c);
  }

  driverPos(d: Snapshot["drivers"][number]) {
    const cur = posOf(d);
    const prev = this.prevSnap ? this.prevDrivers.get(d.id) : undefined;
    if (!prev || this.subTick >= 1) return cur;
    const p = posOf(prev);
    // 上一 tick 和这一 tick 的位置差太大（换了路线 / 瞬移回家）就不插值
    if (Math.abs(p.x - cur.x) + Math.abs(p.y - cur.y) > TS * 2) return cur;
    const k = this.subTick;
    return { x: p.x + (cur.x - p.x) * k, y: p.y + (cur.y - p.y) * k, dx: cur.dx, dy: cur.dy };
  }

  private bubbleRect(o: Snapshot["orders"][number], idx: number) {
    const s = "¥" + o.fare;
    const w = text5W(s) + 6;
    const h = 11;
    const bx = (o.vEnt % MW) * TS + 4 - Math.floor(w / 2);
    const by = (o.vUp ? Math.floor(o.vEnt / MW) * TS + 11 : Math.floor(o.vEnt / MW) * TS - 15) - idx * 14;
    return { x: clamp(bx, 1, W - w - 1), y: clamp(by, 1, H - h - 3), w, h };
  }

  private drawPathDots(path: number[], from: number, col: string, now: number) {
    const c = this.ctx;
    c.fillStyle = col;
    const off = Math.floor(now / 160) % 2;
    for (let i = Math.max(0, from); i < path.length; i++) {
      if ((i + off) % 2 === 0) {
        const t = path[i];
        c.fillRect((t % MW) * TS + 3, Math.floor(t / MW) * TS + 3, 2, 2);
      }
    }
  }

  private drawFx(now: number, wx: string) {
    const c = this.ctx;
    const b = this.bounds();
    if (this.fx === "rain") {
      c.fillStyle = wx === "storm" ? "rgba(185,210,255,.6)" : "rgba(170,200,255,.5)";
      for (const r of this.particles) {
        r.y += r.v;
        r.x -= r.v * 0.3;
        if (r.y > b.y + b.h) {
          r.y = b.y - 3;
          r.x = b.x + Math.random() * b.w + 20;
        }
        c.fillRect(Math.round(r.x), Math.round(r.y), 1, wx === "storm" ? 4 : 3);
      }
      if (wx === "storm") {
        if (!this.stormFlash && Math.random() < 0.004) this.stormFlash = 1;
        if (this.stormFlash) {
          c.fillStyle = `rgba(225,232,255,${this.stormFlash * 0.45})`;
          c.fillRect(b.x, b.y, b.w, b.h);
          this.stormFlash = this.stormFlash > 0.05 ? this.stormFlash * 0.8 : 0;
        }
      }
    } else if (this.fx === "snow") {
      c.fillStyle = "#f4f8ff";
      for (const r of this.particles) {
        r.y += r.v;
        r.x += Math.sin(now / 700 + r.ph) * 0.18;
        if (r.y > b.y + b.h) {
          r.y = b.y - 2;
          r.x = b.x + Math.random() * b.w;
        }
        c.fillRect(Math.round(r.x), Math.round(r.y), r.s, r.s);
      }
    } else if (this.fx === "petal" || this.fx === "leaf") {
      for (const r of this.particles) {
        r.y += r.v;
        r.x += Math.sin(now / 500 + r.ph) * 0.3 + 0.1;
        if (r.y > b.y + b.h || r.x > b.x + b.w) {
          r.y = b.y - 2;
          r.x = b.x + Math.random() * b.w - 20;
        }
        c.fillStyle = this.fx === "petal" ? (r.s > 1 ? "#ffd0e0" : "#f29cbf") : r.s > 1 ? "#f0a23a" : "#c9562a";
        c.fillRect(Math.round(r.x), Math.round(r.y), r.s, 1);
      }
    }
    if (wx === "fog") {
      for (let i = 0; i < 4; i++) {
        const fx = ((now / 90 + i * 83) % (W + 140)) - 70;
        const fy = 40 + i * 75 + Math.sin(now / 3000 + i) * 10;
        softDisc(c, fx, fy, 70, [170, 180, 205], 0.24);
      }
    }
  }
}

export { hexA };
