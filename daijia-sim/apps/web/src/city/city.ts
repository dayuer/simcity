import { getPlatform } from "../platform";
// 静态城市：把原型 buildCity 的三层画布（底图/灯光/光晕）逐行搬过来。
// 城市数据来自 sim 的 city_json（单一来源），纹理随机用 mulberry32(4242)，
// 同一季节永远画出一模一样的城。

import { drawGarageBase, findParkingLot, parkingGeo } from "./parking";
import { drawCar, mulberry32, rect, px, shade, sprite, text, textW, glow, hexAT, type Ctx2D } from "../gfx/pixel";

export const TS = 8;
// 城市尺寸与路网布局的真源是 sim 的 city_json（w/h/roadR/roadC/river）：加载城市时调用 applyCityLayout 覆盖下面这些值。
// 这里的初值只是 sim 当前版本（SIM_VERSION 53：5×5 大街区，57×47 格）的拷贝，让模块在拿到城市数据之前也能用；
// 与 sim 不一致由 tests/cityLayout.test.ts 抓出来。这些是 ES 模块的实时绑定，导入方读到的总是最新值。
export let MW = 57;
export let MH = 47;
export let W = MW * TS;
export let H = MH * TS;

export interface Lot {
  x0: number; y0: number; x1: number; y1: number;
  z: string; ent: number; ex: number; ey: number; up: boolean; name: string;
}
export interface Block { x0: number; y0: number; x1: number; y1: number; z: string }
export interface BridgeData { n: string; cols: number[] }
export interface CityData {
  /** 城市生成种子（默认标准城为 20261118）。 */
  seed?: number;
  /** 地图宽、高（格）。 */
  w: number;
  h: number;
  roadR: number[];
  roadC: number[];
  river: number[];
  bridges: BridgeData[];
  /** 每个地块所在的大街区格（排 × 5 + 列），不在大街区里是 -1。 */
  lotCell: number[];
  grid: number[];
  blocks: Block[];
  lots: Lot[];
  hq: number;
  venues: number[];
  dest: number[];
  exits: number[];
  roadTiles: number[];
}

/** 横路所在的行、竖路所在的列、河道行（原地被 applyCityLayout 改写；紧挨着的两行 / 两列是双向四车道）。 */
export const ROAD_R: number[] = [2, 9, 16, 23, 24, 30, 37, 44];
export const ROAD_C: number[] = [5, 14, 23, 33, 42, 51];
export const RIVER: number[] = [28, 29];

/** 用 sim 的城市数据覆盖布局常量（尺寸、路网、河）。 */
export function applyCityLayout(c: Pick<CityData, "w" | "h" | "roadR" | "roadC" | "river">): void {
  MW = c.w;
  MH = c.h;
  W = MW * TS;
  H = MH * TS;
  ROAD_R.splice(0, ROAD_R.length, ...c.roadR);
  ROAD_C.splice(0, ROAD_C.length, ...c.roadC);
  RIVER.splice(0, RIVER.length, ...c.river);
}

/** 解析 sim 的 city_json 并把布局常量同步成它（所有读城市的地方都走这里）。 */
export function parseCity(json: string): CityData {
  const city = JSON.parse(json) as CityData;
  applyCityLayout(city);
  return city;
}

/** 紧挨着的两条路（双向四车道）：[前一条, 后一条]。 */
export function doublePairs(lines: readonly number[]): [number, number][] {
  const out: [number, number][] = [];
  for (let k = 0; k + 1 < lines.length; k++) if (lines[k + 1] === lines[k] + 1) out.push([lines[k], lines[k + 1]]);
  return out;
}

interface CityCols { grass: string[]; [k: string]: string | string[] }
const C: CityCols = {
  grass: ["#3d6a34", "#467a3b", "#355e2e", "#4f8541"], road: "#33353e", road2: "#2d2f37", edge: "#25262d",
  laneY: "#caa443", laneW: "#9da1ad", walk: "#8c887f", walk2: "#7c786f", curb: "#a8a499", pave: "#6f6b64",
  water: "#1f4a76", water2: "#2b5f92", sand: "#8f8564", glass: "#28324c", warm: "#ffd98a", cool: "#bfe6ff",
};
const col = (k: string) => C[k] as string;

const TREE = ["..ggg..", ".gGGgg.", "gGGgggg", "gGgggdg", "gggdddd", ".gdddd.", "...t...", "...t..."];

const SEASON_PAL: Record<string, {
  grass: string[]; tree: Record<string, string>; water: [string, string];
}> = {
  spring: { grass: ["#4a7a3a", "#58904a", "#3f6a33", "#e9a3c0"], tree: { g: "#4f9a45", G: "#f2a7c3", d: "#3a7a3a", t: "#6b4a2e" }, water: ["#245683", "#3a73a8"] },
  summer: { grass: ["#3d6a34", "#467a3b", "#355e2e", "#4f8541"], tree: { g: "#3f8a3a", G: "#6cb556", d: "#2b6030", t: "#6b4a2e" }, water: ["#1f4a76", "#2b5f92"] },
  autumn: { grass: ["#6f7438", "#7f8040", "#5f6430", "#c0782c"], tree: { g: "#d08a2c", G: "#f0b54a", d: "#a8502a", t: "#5e3f26" }, water: ["#22476b", "#33608a"] },
  winter: { grass: ["#c9d3dd", "#dbe3ec", "#b6c1cd", "#f1f5f9"], tree: { g: "#dfe7ef", G: "#ffffff", d: "#93a6ba", t: "#5a4636" }, water: ["#46698e", "#9cbcdc"] },
};

/** 霓虹招牌（画在动态层闪烁）。 */
export interface Neon { x: number; y: number; s: string; col: string; ph: number; steady?: boolean }
/** 灯笼/炭火烟囱等静态点缀的坐标。 */
export interface CityLayers {
  base: HTMLCanvasElement;
  lit: HTMLCanvasElement;
  glowC: HTMLCanvasElement;
  neons: Neon[];
  smokes: { x: number; y: number }[];
  shimmer: { x: number; y: number; ph: number }[];
  lanterns: [number, number][];
}

const isRoadTile = (grid: number[], i: number) => grid[i] === 1 || grid[i] === 3;

function mkLayer(): [HTMLCanvasElement, Ctx2D] {
  const c = getPlatform().createCanvas();
  c.width = W;
  c.height = H;
  const x = c.getContext("2d")!;
  x.imageSmoothingEnabled = false;
  return [c, x];
}

/** 按季节画整座城（原型 buildCity）。 */
export function buildCity(city: CityData, season: string): CityLayers {
  const pal = SEASON_PAL[season] ?? SEASON_PAL.summer;
  C.grass = pal.grass;
  C.water = pal.water[0];
  C.water2 = pal.water[1];
  const treeP = pal.tree;
  const [baseC, B] = mkLayer();
  const [litC, L] = mkLayer();
  const [glowC, G] = mkLayer();
  const neons: Neon[] = [];
  const smokes: { x: number; y: number }[] = [];
  const shimmer: { x: number; y: number; ph: number }[] = [];
  const lanterns: [number, number][] = [];
  const mr = mulberry32(4242);
  const pick = <T,>(a: T[]) => a[Math.floor(mr() * a.length)];
  const grid = city.grid;
  const roadTiles = city.roadTiles;

  const tree = (x: number, y: number) => {
    rect(B, x + 1, y + 7, 6, 2, "rgba(0,0,0,.25)");
    sprite(B, TREE, treeP, x, y, false);
  };
  const lamp = (x: number, y: number) => {
    px(B, x, y, "#24252c");
    px(B, x, y - 1, "#24252c");
    px(B, x, y - 2, "#fff1c0");
    px(L, x, y - 2, "#fff6d8");
    glow(G, x + 0.5, y - 1.5, 9, "rgba(255,214,140,A)", 0.42);
  };

  // 1. 地面
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const v = mr();
      B.fillStyle = v < 0.08 ? C.grass[1] : v < 0.12 ? C.grass[2] : v < 0.125 ? C.grass[3] : C.grass[0];
      B.fillRect(x, y, 1, 1);
    }
  }

  // 2. 水面（先画水，再画路面/街区）
  for (const ty of RIVER) {
    for (let tx = 0; tx < MW; tx++) {
      if (grid[ty * MW + tx] !== 2) continue;
      const x = tx * TS;
      const y = ty * TS;
      rect(B, x, y, TS, TS, C.water);
      if (ty === RIVER[0]) rect(B, x, y, TS, 1, col("sand"));
      if (ty === RIVER[1]) rect(B, x, y + 7, TS, 1, col("sand"));
      for (let k = 0; k < 3; k++) {
        const sx = x + Math.floor(mr() * 6);
        const sy = y + 1 + Math.floor(mr() * 6);
        rect(B, sx, sy, 2, 1, C.water2);
        shimmer.push({ x: sx, y: sy, ph: mr() * 6.28 });
      }
    }
  }

  // 3. 街区（人行道、行道树、灯）
  for (const b of city.blocks) {
    const x = b.x0 * TS;
    const y = b.y0 * TS;
    const w = (b.x1 - b.x0 + 1) * TS;
    const h = (b.y1 - b.y0 + 1) * TS;
    if (b.z === "park" || b.z === "river") {
      if (b.z === "river") {
        rect(B, x, y + h - 6, w, 3, "#a59a7c");
        for (let k = x; k < x + w; k += 4) px(B, k, y + h - 5, "#b8ad8e");
      } else if (w > 40) {
        rect(B, x + Math.floor(w / 2) - 1, y, 2, h, "#9a8f72");
      }
      const step = b.z === "river" ? 9 : 8;
      for (let ty = y + 1; ty < y + h - (b.z === "river" ? 14 : 8); ty += step) {
        for (let tx = x + 1; tx < x + w - 6; tx += 7) {
          if (mr() < 0.7) tree(tx + Math.floor(mr() * 2), ty + Math.floor(mr() * 2));
        }
      }
      if (b.z === "river") {
        for (let k = x + 6; k < x + w - 2; k += 16) {
          rect(B, k, y + h - 9, 4, 1, "#7a5636");
          rect(B, k, y + h - 8, 1, 1, "#4a3420");
          rect(B, k + 3, y + h - 8, 1, 1, "#4a3420");
        }
        for (let k = x + 3; k < x + w; k += 12) lamp(k, y + h - 7);
      }
      continue;
    }
    // 人行道一圈 + 路缘石；街区内部按分区：住宅是草坪，商务/酒店是广场砖，其余是水泥地
    rect(B, x, y, w, h, col("walk"));
    for (let k = 0; k < (w * h) / 30; k++) px(B, x + Math.floor(mr() * w), y + Math.floor(mr() * h), col("walk2"));
    rect(B, x, y, w, 1, col("curb"));
    rect(B, x, y + h - 1, w, 1, col("curb"));
    rect(B, x, y, 1, h, col("curb"));
    rect(B, x + w - 1, y, 1, h, col("curb"));
    if (b.z === "res") {
      rect(B, x + 2, y + 2, w - 4, h - 4, C.grass[0]);
      for (let k = 0; k < (w * h) / 6; k++) {
        px(B, x + 2 + Math.floor(mr() * (w - 4)), y + 2 + Math.floor(mr() * (h - 4)), mr() < 0.5 ? C.grass[1] : C.grass[2]);
      }
    } else if (b.z === "cbd" || b.z === "hotel" || b.z === "hq") {
      rect(B, x + 2, y + 2, w - 4, h - 4, "#a29d93");
      for (let k = x + 2; k < x + w - 2; k += 4) rect(B, k, y + 2, 1, h - 4, "#97928a");
      for (let k = y + 2; k < y + h - 2; k += 4) rect(B, x + 2, k, w - 4, 1, "#97928a");
    } else {
      rect(B, x + 2, y + 2, w - 4, h - 4, col("pave"));
    }
    for (let k = x + 4; k < x + w - 2; k += 12) {
      lamp(k, y + 2);
      lamp(k + 6, y + h - 1);
    }
  }

  // 4. 路面（车道线、桥）
  const dblRowFirst = new Set(doublePairs(ROAD_R).map((p) => p[0]));
  const dblRowSecond = new Set(doublePairs(ROAD_R).map((p) => p[1]));
  const dblColFirst = new Set(doublePairs(ROAD_C).map((p) => p[0]));
  const dblColSecond = new Set(doublePairs(ROAD_C).map((p) => p[1]));
  for (const i of roadTiles) {
    const tx = i % MW;
    const ty = Math.floor(i / MW);
    const x = tx * TS;
    const y = ty * TS;
    rect(B, x, y, TS, TS, col("road"));
    for (let k = 0; k < 5; k++) px(B, x + Math.floor(mr() * 8), y + Math.floor(mr() * 8), col("road"));
    const n = (dx: number, dy: number) => {
      const xx = tx + dx;
      const yy = ty + dy;
      return xx < 0 || yy < 0 || xx >= MW || yy >= MH ? true : isRoadTile(grid, yy * MW + xx);
    };
    if (!n(0, -1)) rect(B, x, y, TS, 1, col("edge"));
    if (!n(0, 1)) rect(B, x, y + 7, TS, 1, col("edge"));
    if (!n(-1, 0)) rect(B, x, y, 1, TS, col("edge"));
    if (!n(1, 0)) rect(B, x + 7, y, 1, TS, col("edge"));
    const hR = ROAD_R.includes(ty);
    const vR = ROAD_C.includes(tx);
    if (hR && !vR) {
      if (dblRowFirst.has(ty)) rect(B, x, y + 7, TS, 1, col("laneY"));
      else if (dblRowSecond.has(ty)) rect(B, x, y, TS, 1, col("laneY"));
      else for (let k = 0; k < 8; k++) if ((x + k) % 6 < 3) px(B, x + k, y + 4, col("laneW"));
      const nearX = ROAD_C.includes(tx - 1) || ROAD_C.includes(tx + 1);
      if (nearX && !(dblRowFirst.has(ty) || dblRowSecond.has(ty))) for (let k = 1; k < 7; k += 2) rect(B, x + 2, y + k, 4, 1, "#c9ccd4");
    }
    if (vR && !hR) {
      if (grid[i] === 3) {
        rect(B, x, y, 1, TS, "#b9b6ad");
        rect(B, x + 7, y, 1, TS, "#b9b6ad");
        if (ty % 2 === 0) {
          px(B, x, y + 2, "#e1ddd3");
          px(B, x + 7, y + 2, "#e1ddd3");
        }
      }
      if (dblColFirst.has(tx)) rect(B, x + 7, y, 1, TS, col("laneY"));
      else if (dblColSecond.has(tx)) rect(B, x, y, 1, TS, col("laneY"));
      else for (let k = 0; k < 8; k++) if ((y + k) % 6 < 3) px(B, x + 4, y + k, col("laneW"));
      const nearY = ROAD_R.includes(ty - 1) || ROAD_R.includes(ty + 1);
      if (nearY && !(dblColFirst.has(tx) || dblColSecond.has(tx)) && grid[i] !== 3) for (let k = 1; k < 7; k += 2) rect(B, x + k, y + 2, 1, 4, "#c9ccd4");
    }
  }

  // 5. 建筑
  const roofBase = (x: number, y: number, w: number, h: number, col: string) => {
    rect(B, x, y, w, h, col);
    rect(B, x, y, w, 1, shade(col, 0.22));
    rect(B, x, y, 1, h, shade(col, 0.12));
    rect(B, x + w - 1, y, 1, h, shade(col, -0.25));
  };
  const windows = (
    x: number, y: number, w: number, h: number, frame: string, litP: number, litCol: string,
    ww = 2, wh = 2, sx = 4, sy = 4,
  ) => {
    for (let wy = y + 2; wy + wh <= y + h - 3; wy += sy) {
      for (let wx = x + 2; wx + ww <= x + w - 1; wx += sx) {
        rect(B, wx, wy, ww, wh, col("glass"));
        px(B, wx, wy, frame);
        if (mr() < litP) {
          rect(L, wx, wy, ww, wh, litCol);
          if (mr() < 0.4) px(L, wx, wy, "#fff3cf");
        }
      }
    }
  };
  // ---- 俯视建筑（2D 城市建造风）：屋顶 + 南墙一条 + 往右下的投影，投影越长楼越高 ----
  const SHADOW = "rgba(10,14,30,.32)";
  /** 一栋楼：屋顶矩形 + 檐口高光/暗边 + 南墙（高度感）+ 投影。返回屋顶区域方便加细节。 */
  const building = (x: number, y: number, w: number, h: number, hgt: number, roof: string, wall?: string) => {
    const sh = Math.min(hgt, 8);
    rect(B, x + sh, y + sh, w, h, SHADOW);
    const wallH = Math.min(3, Math.max(1, Math.round(hgt / 2)));
    rect(B, x, y + h - wallH, w, wallH, wall ?? shade(roof, -0.42));
    const rh = h - wallH;
    rect(B, x, y, w, rh, roof);
    rect(B, x, y, w, 1, shade(roof, 0.28));
    rect(B, x, y, 1, rh, shade(roof, 0.16));
    rect(B, x + w - 1, y, 1, rh, shade(roof, -0.22));
    rect(B, x, y + rh - 1, w, 1, shade(roof, -0.3));
    return { x, y, w, h: rh };
  };
  /** 空调外机 2×2。 */
  const ac = (x: number, y: number) => {
    rect(B, x, y, 2, 2, "#c4c7cf");
    px(B, x + 1, y + 1, "#6d717c");
    px(B, x + 2, y + 2, "rgba(0,0,0,.3)");
  };
  /** 屋顶水箱 3×3。 */
  const tank = (x: number, y: number) => {
    rect(B, x, y + 1, 3, 1, "#8d7f6b");
    rect(B, x + 1, y, 1, 3, "#8d7f6b");
    px(B, x + 1, y + 1, "#b3a58e");
    px(B, x + 3, y + 2, "rgba(0,0,0,.3)");
  };
  /** 夜里屋顶的天窗灯（亮在灯光层）。 */
  const skylights = (x: number, y: number, w: number, h: number, p: number, colr: string) => {
    for (let yy = y + 2; yy < y + h - 2; yy += 3) {
      for (let xx = x + 2; xx < x + w - 2; xx += 3) if (mr() < p) px(L, xx, yy, colr);
    }
  };
  /** 坡屋顶的小楼：屋脊沿长边，向阳面亮、背阴面暗，加个烟囱。 */
  const house = (x: number, y: number, w: number, h: number, roof: string) => {
    rect(B, x + 2, y + 2, w, h, SHADOW);
    rect(B, x, y + h - 1, w, 1, shade(roof, -0.5));
    const rh = h - 1;
    if (w >= rh) {
      const half = Math.floor(rh / 2);
      rect(B, x, y, w, half, shade(roof, 0.14));
      rect(B, x, y + half, w, rh - half, shade(roof, -0.16));
      rect(B, x, y + half, w, 1, shade(roof, 0.32));
    } else {
      const half = Math.floor(w / 2);
      rect(B, x, y, half, rh, shade(roof, 0.14));
      rect(B, x + half, y, w - half, rh, shade(roof, -0.16));
      rect(B, x + half, y, 1, rh, shade(roof, 0.32));
    }
    px(B, x + w - 3, y + 1, "#6b4a3a");
    if (mr() < 0.6) px(L, x + 1 + Math.floor(mr() * (w - 2)), y + h - 1, "#ffd98a");
  };
  /** 泳池：蓝水 + 白边 + 一道反光。 */
  const pool = (x: number, y: number, w: number, h: number) => {
    rect(B, x - 1, y - 1, w + 2, h + 2, "#e9e6dc");
    rect(B, x, y, w, h, "#3a9ad9");
    rect(B, x + 1, y + 1, Math.max(1, w - 3), 1, "#8fd3f5");
    rect(L, x, y, w, h, "rgba(90,200,255,.55)");
  };
  /** 停车位：白线 + 几辆停着的车。 */
  const parking = (x: number, y: number, w: number, h: number) => {
    rect(B, x, y, w, h, "#4a4c55");
    for (let k = x + 1; k < x + w - 1; k += 6) rect(B, k, y, 1, 2, "#d9dbe0");
    for (let k = x + 2; k + 5 <= x + w; k += 6) {
      if (mr() < 0.6) drawCar(B, k + 2.5, y + Math.floor(h / 2) + 0.5, 0, 1, CAR_PARK[Math.floor(mr() * CAR_PARK.length)], false, 0);
    }
  };
  const CAR_PARK = ["#e9ecf2", "#1d1f26", "#b8bec9", "#9b2a2a", "#2a4f8f", "#3a5d4a", "#e0b33a"];

  const drawLot = (l: Lot) => {
    const x = l.x0 * TS + 3;
    const y = l.y0 * TS + 3;
    const w = (l.x1 - l.x0 + 1) * TS - 6;
    const h = (l.y1 - l.y0 + 1) * TS - 6;
    const z = l.z;
    // 正门朝哪边（up：朝上那条路），遮阳棚、招牌、外摆都放在这一侧
    const frontY = l.up ? y : y + h - 1;
    if (z === "res") {
      if (w <= 26 && mr() < 0.65) {
        // 两户独栋：坡屋顶 + 院子（树/泳池）+ 车道
        const roofs = ["#b4553f", "#8a4a3a", "#5d6a86", "#7a5a46", "#9a7a4a", "#4f6f63"];
        const hw = Math.floor((w - 2) / 2);
        for (let k = 0; k < 2; k++) {
          const hx = x + k * (hw + 2);
          const hh = Math.min(h - 6, 12);
          const hy = l.up ? y + 1 : y + h - hh - 1;
          house(hx, hy, hw, hh, pick(roofs));
          const yardY = l.up ? hy + hh + 1 : y;
          const yardH = h - hh - 2;
          if (yardH >= 4) {
            if (mr() < 0.35 && hw >= 8) pool(hx + 2, yardY + 1, hw - 5, Math.min(3, yardH - 2));
            else if (mr() < 0.7) tree(hx + Math.floor(mr() * Math.max(1, hw - 6)), yardY - 2);
          }
          rect(B, hx + hw - 3, l.up ? y : hy + hh, 2, l.up ? 1 : 1, "#8c887f");
        }
      } else {
        // 公寓楼：平屋顶 + 空调外机 + 水箱 + 楼前停车
        const pH = h >= 22 ? 6 : 0;
        const by = l.up ? y + pH : y;
        const roof = pick(["#8a8fa6", "#9b8273", "#7d8c84", "#a39a86", "#7f86a0", "#9a8f9f"]);
        const r = building(x, by, w, h - pH, 3, roof);
        for (let k = r.x + 3; k < r.x + r.w - 3; k += 6) ac(k, r.y + 2);
        if (r.w > 14) tank(r.x + r.w - 5, r.y + r.h - 5);
        rect(B, r.x + 2, r.y + r.h - 4, 3, 2, shade(roof, -0.25));
        skylights(r.x, r.y, r.w, r.h, 0.3, "#ffd98a");
        if (pH) parking(x, l.up ? y : y + h - pH, w, pH - 1);
      }
    } else if (z === "food") {
      // 餐馆：矮楼 + 正门一侧条纹遮阳棚 + 外摆桌椅
      const aw = pick([["#d9443a", "#f2efe6"], ["#2f8a5b", "#f2efe6"], ["#e08a2a", "#f6e7c8"], ["#2c6aa8", "#f2efe6"]]);
      const by = l.up ? y + 4 : y;
      const r = building(x, by, w, h - 4, 2, pick(["#6e5a4e", "#5d5560", "#7a6450", "#5e6a72"]));
      ac(r.x + 2, r.y + 2);
      if (r.w > 12) ac(r.x + r.w - 5, r.y + 2);
      const ay = l.up ? by - 1 : by + r.h - 1;
      for (let k = 0; k < w; k++) rect(B, x + k, ay, 1, 3, (k >> 1) % 2 ? aw[1] : aw[0]);
      rect(L, x, ay, w, 3, shade(aw[0], 0.35));
      const ty = l.up ? y : y + h - 3;
      for (let k = x + 1; k < x + w - 3; k += 5) {
        rect(B, k, ty + 1, 3, 2, "#d8cdb2");
        px(B, k + 1, ty, aw[0]);
      }
      glow(G, x + w / 2, frontY, 12, "rgba(255,190,110,A)", 0.32);
    } else if (z === "night") {
      // 夜店：深色屋顶 + 屋顶霓虹招牌 + 灯带
      const r = building(x, y, w, h, 3, pick(["#2c2740", "#332a46", "#252338"]), "#1a1628");
      rect(L, r.x + 1, r.y + r.h - 1, r.w - 2, 1, "#c98cff");
      const colr = pick(["#ff4fa3", "#3fe0ff", "#b35cff", "#ffdf3f"]);
      const word = pick(["KTV", "BAR", "PUB", "LIVE"]);
      const tw = textW(word);
      const tx = r.x + Math.floor((r.w - tw) / 2);
      const ty = r.y + Math.floor((r.h - 5) / 2);
      rect(B, tx - 1, ty - 1, tw + 2, 7, "#15121f");
      neons.push({ x: tx, y: ty, s: word, col: colr, ph: mr() * 10 });
      glow(G, x + w / 2, y + h / 2, 16, hexAT(colr), 0.35);
      glow(G, x + w / 2, frontY, 10, hexAT(colr), 0.22);
    } else if (z === "snack") {
      // 夜市：一排条纹篷子的小摊 + 灯笼 + 炭火烟
      const n = Math.max(2, Math.floor(w / 9));
      const sw = Math.floor((w - (n - 1)) / n);
      for (let k = 0; k < n; k++) {
        const sx = x + k * (sw + 1);
        const tarp = pick([["#2c6aa8", "#e7e3da"], ["#c43a32", "#efe7d6"], ["#2f8a5b", "#efe7d6"], ["#d08a2a", "#f3e6c9"]]);
        rect(B, sx + 1, y + 2, sw, h - 4, SHADOW);
        for (let q = 0; q < sw; q++) rect(B, sx + q, y + 1, 1, h - 5, (q >> 1) % 2 ? tarp[1] : tarp[0]);
        rect(B, sx, y + 1, sw, 1, shade(tarp[0], 0.3));
        rect(B, sx, y + h - 5, sw, 1, shade(tarp[0], -0.35));
        rect(L, sx, y + h - 4, sw, 2, "#ffb36b");
        px(B, sx + 1, y + h - 4, "#ff3b30");
        lanterns.push([sx + 1, y + h - 4]);
        smokes.push({ x: sx + Math.floor(sw / 2), y: y + 2 });
      }
      for (let k = x + 1; k < x + w - 3; k += 5) {
        rect(B, k, y + h - 2, 3, 1, "#d8d2c4");
        px(B, k + 1, y + h - 2, "#e04a3c");
      }
      glow(G, x + w / 2, y + h / 2, 13, "rgba(255,150,80,A)", 0.36);
    } else if (z === "cbd") {
      // 写字楼：裙楼 + 退台的玻璃塔楼，长投影；塔顶直升机坪
      const pod = building(x, y, w, h, 2, "#6b7383");
      const tx = pod.x + 2;
      const ty = pod.y + 2;
      const tw = pod.w - 4;
      const th = pod.h - 4;
      rect(B, tx + 7, ty + 7, tw, th, SHADOW);
      rect(B, tx, ty, tw, th, "#2f5f8c");
      for (let k = tx + 1; k < tx + tw - 1; k += 3) rect(B, k, ty, 1, th, "#3f78ab");
      for (let k = ty + 2; k < ty + th; k += 3) rect(B, tx, k, tw, 1, "#284f75");
      rect(B, tx, ty, tw, 1, "#7fb2de");
      rect(B, tx, ty, 1, th, "#5f97c8");
      rect(B, tx + tw - 1, ty, 1, th, "#1d3a58");
      rect(B, tx, ty + th - 1, tw, 1, "#1d3a58");
      for (let wy = ty + 1; wy < ty + th - 1; wy += 3) {
        for (let wx = tx + 1; wx < tx + tw - 1; wx += 3) if (mr() < 0.45) rect(L, wx, wy, 2, 1, col("cool"));
      }
      if (tw >= 12 && th >= 10) {
        const hx = tx + Math.floor(tw / 2) - 3;
        const hy = ty + Math.floor(th / 2) - 3;
        rect(B, hx, hy + 1, 7, 5, "#3a3f4a");
        rect(B, hx + 1, hy, 5, 7, "#3a3f4a");
        text(B, "H", hx + 2, hy + 1, "#e8c34a");
        px(L, hx, hy + 3, "#ff4a4a");
        px(L, hx + 6, hy + 3, "#ff4a4a");
      }
    } else if (z === "hotel") {
      // 酒店：浅色屋顶 + 屋顶泳池和躺椅 + 正门一侧的 HOTEL 招牌
      const r = building(x, y, w, h, 5, "#cfc3d9", "#8f82a2");
      const pw = Math.max(4, Math.floor(r.w * 0.45));
      const ph = Math.max(3, Math.floor(r.h * 0.35));
      const px0 = r.x + r.w - pw - 3;
      const py0 = l.up ? r.y + r.h - ph - 3 : r.y + 3;
      pool(px0, py0, pw, ph);
      for (let k = px0; k < px0 + pw; k += 3) rect(B, k, l.up ? py0 - 3 : py0 + ph + 2, 2, 1, "#f2efe6");
      ac(r.x + 2, l.up ? r.y + r.h - 5 : r.y + 2);
      skylights(r.x, r.y, r.w, r.h, 0.25, col("warm"));
      const sTxt = w >= 22 ? "HOTEL" : "H";
      const tw = textW(sTxt);
      const tx = x + Math.floor((w - tw) / 2);
      const ty = l.up ? r.y + 1 : r.y + r.h - 7;
      rect(B, tx - 1, ty - 1, tw + 2, 7, "#2a2234");
      neons.push({ x: tx, y: ty, s: sTxt, col: "#ffcf4a", ph: mr() * 10, steady: true });
      glow(G, x + w / 2, ty + 3, 14, "rgba(255,207,74,A)", 0.3);
    } else if (z === "hq") {
      // 公司总部：深蓝屋顶 + 琥珀色鹰标 + 24H 招牌 + 车队停车位
      const pH = h >= 22 ? 6 : 0;
      const by = l.up ? y + pH : y;
      const r = building(x, by, w, h - pH, 4, "#3a3f5a", "#1c1f30");
      rect(B, r.x + 3, r.y + 3, 6, 5, "#ffb02e");
      rect(B, r.x + 4, r.y + 4, 4, 1, "#6a3e00");
      rect(B, r.x + 5, r.y + 5, 2, 2, "#6a3e00");
      rect(L, r.x + 3, r.y + 3, 6, 5, "#ffd27a");
      const tw = textW("24H");
      const tx = r.x + r.w - tw - 2;
      neons.push({ x: tx, y: r.y + 2, s: "24H", col: "#ffb02e", ph: 0, steady: true });
      glow(G, r.x + r.w / 2, r.y + r.h / 2, 16, "rgba(255,176,46,A)", 0.45);
      if (pH) parking(x, l.up ? y : y + h - pH, w, pH - 1);
    }
  };
  for (const l of city.lots) drawLot(l);
  // 东方小区那块画成停车楼（盖在原来的画上，不打乱其它地块的随机纹理）
  const pk = findParkingLot(city.lots);
  if (pk) drawGarageBase(B, L, G, parkingGeo(pk));
  for (const b of city.blocks) if (b.z === "res" && mr() < 0.5) tree(b.x0 * TS + 1, b.y0 * TS + 1);

  return { base: baseC, lit: litC, glowC, neons, smokes, shimmer, lanterns };
}
