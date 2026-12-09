import { getPlatform } from "../platform";
// 2 倍精度城市底图（预览版）：城市布局、路网、地块和现在完全一样（同一份 sim city_json），
// 每格从 8 像素变 16 像素，楼、路、树、车、人都按 2 倍重画、加细节。
// 先只出静态底图 + 灯光层 + 光晕层，给 map2x-lab.html 预览用；定稿后再把动态层（车流、行人、剧本里的车）换过来。

import type { CityData, Lot } from "./city";
import { doublePairs, MH, MW, RIVER, ROAD_C, ROAD_R } from "./city";
import { FONT, glow, hexAT, mulberry32, px, rect, shade, type Ctx2D } from "../gfx/pixel";

export const S = 16;
export const W2 = MW * S;
export const H2 = MH * S;

interface Pal {
  grass: string[];
  tree: { hi: string; mid: string; lo: string; trunk: string; blossom?: string };
  water: [string, string, string];
}
const SEASON: Record<string, Pal> = {
  spring: { grass: ["#4a7a3a", "#548743", "#416d33", "#5c9149"], tree: { hi: "#7cc35f", mid: "#4f9a45", lo: "#336f31", trunk: "#6b4a2e", blossom: "#f4a9c6" }, water: ["#245683", "#3a73a8", "#173f63"] },
  summer: { grass: ["#3d6a34", "#46783b", "#355e2e", "#4f8541"], tree: { hi: "#6cb556", mid: "#3f8a3a", lo: "#2b6030", trunk: "#6b4a2e" }, water: ["#1f4a76", "#2b5f92", "#163a5e"] },
  autumn: { grass: ["#6f7438", "#7b7f3f", "#626630", "#87893f"], tree: { hi: "#f0b54a", mid: "#d08a2c", lo: "#a8502a", trunk: "#5e3f26" }, water: ["#22476b", "#33608a", "#183755"] },
  winter: { grass: ["#c9d3dd", "#d6dee7", "#b9c4d0", "#e6ecf2"], tree: { hi: "#ffffff", mid: "#dfe7ef", lo: "#93a6ba", trunk: "#5a4636" }, water: ["#46698e", "#6f92b6", "#365676"] },
};

const ROAD = "#30323a";
const ROAD_HI = "#383a43";
const ROAD_LO = "#2a2c33";
const LANE_W = "#a9adb8";
const LANE_Y = "#d4ad46";
const WALK = "#8f8b82";
const WALK_JOINT = "#817d75";
const CURB = "#b3afa4";
const CURB_LO = "#6e6a63";
const SHADOW = "rgba(10,14,30,.34)";
const GLASS = "#25304a";
const CAR_COLS = ["#e9ecf2", "#1d1f26", "#b8bec9", "#9b2a2a", "#2a4f8f", "#3a5d4a", "#e0b33a", "#c86b2a"];

export interface City2xLayers {
  base: HTMLCanvasElement;
  lit: HTMLCanvasElement;
  glowC: HTMLCanvasElement;
}

function layer(): [HTMLCanvasElement, Ctx2D] {
  const c = getPlatform().createCanvas();
  c.width = W2;
  c.height = H2;
  const x = c.getContext("2d")!;
  x.imageSmoothingEnabled = false;
  return [c, x];
}

/** 3×5 字库按 k 倍画（招牌用）。 */
export function textK(c: Ctx2D, s: string, x: number, y: number, col: string, k: number) {
  c.fillStyle = col;
  for (let n = 0; n < s.length; n++) {
    const g = FONT[s[n]] ?? FONT[" "];
    for (let i = 0; i < 15; i++) if (g[i] === "1") c.fillRect(x + n * 4 * k + (i % 3) * k, y + Math.floor(i / 3) * k, k, k);
  }
}
const textKW = (s: string, k: number) => (s.length * 4 - 1) * k;

/** 停车标志用的粗体 P（5×7）。 */
const BIG_P = ["11110", "11011", "11011", "11110", "11000", "11000", "11000"];
function bitmap(c: Ctx2D, rows: string[], x: number, y: number, col: string, k = 1) {
  c.fillStyle = col;
  rows.forEach((r, j) => {
    for (let i = 0; i < r.length; i++) if (r[i] === "1") c.fillRect(x + i * k, y + j * k, k, k);
  });
}

/** 2 倍精度俯视小汽车：朝右 16×6（车尾灯 → 后窗 → 车顶 → 前挡 → 引擎盖 → 大灯），竖着转置。 */
const CAR2 = [
  "..bbbbbbbbbbbb..",
  "TbwwRRRRRRggbbbH",
  "bbwwRRRRRRgGbbbb",
  "bbwwRRRRRRgGbbbb",
  "TbwwRRRRRRggbbbH",
  "..bbbbbbbbbbbb..",
];
export function drawCar2(c: Ctx2D, cx: number, cy: number, dx: number, dy: number, col: string) {
  const hor = dx !== 0 || dy === 0;
  const fwd = hor ? (dx >= 0 ? 1 : -1) : dy >= 0 ? 1 : -1;
  const w = hor ? 16 : 6;
  const h = hor ? 6 : 16;
  const x0 = Math.round(cx - w / 2);
  const y0 = Math.round(cy - h / 2);
  const pal: Record<string, string> = { b: col, R: shade(col, 0.2), w: "#26314c", g: "#2f3d5e", G: "#7f9cc8", H: "#fff4c4", T: "#ff3b3b" };
  c.fillStyle = "rgba(0,0,0,.35)";
  c.fillRect(x0 + 1, y0 + 2, w, h);
  for (let r = 0; r < 6; r++) {
    for (let k = 0; k < 16; k++) {
      const ch = CAR2[r][k];
      if (ch === ".") continue;
      const along = fwd > 0 ? k : 15 - k;
      c.fillStyle = pal[ch];
      c.fillRect(hor ? x0 + along : x0 + r, hor ? y0 + r : y0 + along, 1, 1);
    }
  }
}

export function buildCity2x(city: CityData, season: string): City2xLayers {
  const pal = SEASON[season] ?? SEASON.summer;
  const [baseC, B] = layer();
  const [litC, L] = layer();
  const [glowC, G] = layer();
  const mr = mulberry32(4242);
  const pick = <T,>(a: T[]) => a[Math.floor(mr() * a.length)];
  const grid = city.grid;
  const isRoad = (tx: number, ty: number) =>
    tx < 0 || ty < 0 || tx >= MW || ty >= MH ? true : grid[ty * MW + tx] === 1 || grid[ty * MW + tx] === 3;

  // ---------- 小部件 ----------
  /** 树：圆冠（亮面左上、暗面右下）+ 树干 + 投影；春天带花点。 */
  const tree = (x: number, y: number, r = 6) => {
    const t = pal.tree;
    for (let yy = -r; yy <= r; yy++) {
      for (let xx = -r; xx <= r; xx++) {
        const d = xx * xx + yy * yy;
        if (d > r * r) continue;
        // 投影
        B.fillStyle = SHADOW;
        B.fillRect(x + xx + 3, y + yy + 4, 1, 1);
      }
    }
    rect(B, x - 1, y + r - 1, 2, 3, t.trunk);
    for (let yy = -r; yy <= r; yy++) {
      for (let xx = -r; xx <= r; xx++) {
        const d = xx * xx + yy * yy;
        if (d > r * r) continue;
        const lit = xx + yy < -r * 0.6;
        const dark = xx + yy > r * 0.5 || d > (r - 1) * (r - 1);
        let col = lit ? t.hi : dark ? t.lo : t.mid;
        if (t.blossom && mr() < 0.16) col = t.blossom;
        else if (mr() < 0.08) col = shade(col, 0.12);
        B.fillStyle = col;
        B.fillRect(x + xx, y + yy, 1, 1);
      }
    }
  };
  /** 路灯：灯杆 + 灯头，夜里亮灯光层 + 光晕。 */
  const lamp = (x: number, y: number) => {
    rect(B, x, y - 4, 1, 5, "#24252c");
    rect(B, x - 1, y - 5, 3, 1, "#3a3c44");
    px(B, x, y - 5, "#fff1c0");
    rect(L, x - 1, y - 5, 3, 1, "#fff6d8");
    glow(G, x + 0.5, y - 4, 16, "rgba(255,214,140,A)", 0.42);
  };
  const ac = (x: number, y: number) => {
    rect(B, x + 1, y + 1, 5, 4, "rgba(0,0,0,.3)");
    rect(B, x, y, 5, 4, "#c4c7cf");
    rect(B, x, y, 5, 1, "#dfe2e8");
    rect(B, x + 1, y + 1, 3, 2, "#8d919b");
    px(B, x + 2, y + 2, "#5a5e68");
  };
  const tank = (x: number, y: number) => {
    rect(B, x + 2, y + 2, 6, 6, "rgba(0,0,0,.3)");
    rect(B, x + 1, y, 4, 6, "#8d7f6b");
    rect(B, x, y + 1, 6, 4, "#8d7f6b");
    rect(B, x + 1, y + 1, 2, 2, "#b3a58e");
    px(B, x + 4, y + 4, "#6d614f");
  };
  const solar = (x: number, y: number, w: number, h: number) => {
    rect(B, x, y, w, h, "#24365c");
    for (let k = x; k < x + w; k += 3) rect(B, k, y, 1, h, "#3c5688");
    for (let k = y; k < y + h; k += 3) rect(B, x, k, w, 1, "#1a2744");
    rect(B, x, y, w, 1, "#6f8fc4");
  };
  /** 平顶楼：女儿墙 + 屋顶 + 南墙（带窗）+ 投影。返回屋顶区域。 */
  const building = (x: number, y: number, w: number, h: number, hgt: number, roof: string, wallCol?: string, winLit = 0.35, winCol = "#ffd98a") => {
    const sh = Math.min(hgt * 2, 14);
    rect(B, x + sh, y + sh, w, h, SHADOW);
    const wallH = Math.min(8, Math.max(3, hgt + 1));
    const wall = wallCol ?? shade(roof, -0.42);
    rect(B, x, y + h - wallH, w, wallH, wall);
    // 南墙窗户：一排排，夜里一部分亮
    for (let wy = y + h - wallH + 1; wy + 2 <= y + h - 1; wy += 3) {
      for (let wx = x + 2; wx + 2 <= x + w - 2; wx += 4) {
        rect(B, wx, wy, 2, 2, GLASS);
        px(B, wx, wy, shade(wall, 0.25));
        if (mr() < winLit) rect(L, wx, wy, 2, 2, winCol);
      }
    }
    const rh = h - wallH;
    rect(B, x, y, w, rh, roof);
    // 屋顶细纹
    for (let k = 0; k < (w * rh) / 18; k++) px(B, x + 1 + Math.floor(mr() * (w - 2)), y + 1 + Math.floor(mr() * (rh - 2)), shade(roof, mr() < 0.5 ? 0.06 : -0.06));
    // 女儿墙：上亮、左亮、右暗、下暗
    rect(B, x, y, w, 1, shade(roof, 0.3));
    rect(B, x, y, 1, rh, shade(roof, 0.18));
    rect(B, x + w - 1, y, 1, rh, shade(roof, -0.25));
    rect(B, x, y + rh - 1, w, 1, shade(roof, -0.32));
    rect(B, x + 1, y + 1, w - 2, 1, shade(roof, -0.1));
    return { x: x + 2, y: y + 2, w: w - 4, h: rh - 4 };
  };
  /** 坡屋顶小楼：瓦片一行行、屋脊亮线、南墙带门窗、烟囱。 */
  const house = (x: number, y: number, w: number, h: number, roof: string) => {
    rect(B, x + 4, y + 4, w, h, SHADOW);
    const wallH = 4;
    const wall = pick(["#e7dfcf", "#d9cdb8", "#efe6d6", "#cfc2ae"]);
    rect(B, x, y + h - wallH, w, wallH, wall);
    rect(B, x, y + h - 1, w, 1, shade(wall, -0.3));
    // 门 + 窗
    const door = x + Math.floor(w / 2) - 1;
    rect(B, door, y + h - 4, 3, 3, "#6b4a2e");
    for (let k = x + 2; k + 2 < x + w - 1; k += 5) {
      if (Math.abs(k - door) < 4) continue;
      rect(B, k, y + h - 3, 2, 2, GLASS);
      if (mr() < 0.55) rect(L, k, y + h - 3, 2, 2, "#ffd98a");
    }
    const rh = h - wallH;
    const half = Math.floor(rh / 2);
    for (let yy = 0; yy < rh; yy++) {
      const up = yy < half;
      const base = up ? shade(roof, 0.12) : shade(roof, -0.18);
      rect(B, x, y + yy, w, 1, yy % 2 ? base : shade(base, -0.06));
    }
    rect(B, x, y + half, w, 1, shade(roof, 0.35)); // 屋脊
    rect(B, x, y, w, 1, shade(roof, 0.25));
    rect(B, x + w - 1, y, 1, rh, shade(roof, -0.3));
    // 烟囱
    rect(B, x + w - 5, y + 1, 3, 3, "#7a4a3a");
    px(B, x + w - 5, y + 1, "#9a6a5a");
  };
  const pool = (x: number, y: number, w: number, h: number) => {
    rect(B, x - 1, y - 1, w + 2, h + 2, "#eeebe2");
    rect(B, x, y, w, h, "#3a9ad9");
    for (let k = 0; k < w; k += 4) rect(B, x + k, y + 1 + (k % 8 ? 1 : 0), 2, 1, "#8fd3f5");
    rect(B, x, y + h - 1, w, 1, "#2c7fb8");
    rect(L, x, y, w, h, "rgba(90,200,255,.5)");
  };
  const parkedRow = (x: number, y: number, w: number, h: number) => {
    rect(B, x, y, w, h, "#4a4c55");
    for (let k = x + 1; k < x + w - 1; k += 9) rect(B, k, y, 1, 5, "#d9dbe0");
    for (let k = x + 2; k + 8 <= x + w; k += 9) if (mr() < 0.65) drawCar2(B, k + 4, y + h / 2 + 1, 0, 1, pick(CAR_COLS));
  };

  // ---------- 1. 草地 ----------
  for (let y = 0; y < H2; y++) {
    for (let x = 0; x < W2; x++) {
      const v = mr();
      B.fillStyle = v < 0.1 ? pal.grass[1] : v < 0.16 ? pal.grass[2] : v < 0.17 ? pal.grass[3] : pal.grass[0];
      B.fillRect(x, y, 1, 1);
    }
  }
  // 小花
  for (let k = 0; k < 500; k++) px(B, Math.floor(mr() * W2), Math.floor(mr() * H2), pick(["#f2efe6", "#f6d55a", "#e88fb0"]));

  // ---------- 2. 江 ----------
  for (const ty of RIVER) {
    for (let tx = 0; tx < MW; tx++) {
      if (grid[ty * MW + tx] !== 2) continue;
      const x = tx * S;
      const y = ty * S;
      rect(B, x, y, S, S, pal.water[0]);
      // 越靠中间越深
      if (ty === RIVER[0]) rect(B, x, y + 10, S, 6, pal.water[2]);
      else rect(B, x, y, S, 6, pal.water[2]);
      if (ty === RIVER[0]) {
        rect(B, x, y, S, 2, "#a59a7c");
        rect(B, x, y + 2, S, 1, "#c9bf9f");
      }
      if (ty === RIVER[1]) {
        rect(B, x, y + 14, S, 2, "#a59a7c");
        rect(B, x, y + 13, S, 1, "#c9bf9f");
      }
      for (let k = 0; k < 4; k++) {
        const sx = x + Math.floor(mr() * 12);
        const sy = y + 4 + Math.floor(mr() * 8);
        rect(B, sx, sy, 3, 1, pal.water[1]);
        rect(L, sx, sy, 3, 1, "rgba(255,220,150,.35)"); // 夜里灯影
      }
    }
  }

  // ---------- 3. 街区：人行道（铺砖）、路缘、行道树、路灯；公园和江边花园 ----------
  for (const b of city.blocks) {
    const x = b.x0 * S;
    const y = b.y0 * S;
    const w = (b.x1 - b.x0 + 1) * S;
    const h = (b.y1 - b.y0 + 1) * S;
    if (b.z === "park" || b.z === "river") {
      if (b.z === "river") {
        // 步道（彩砖）+ 栏杆
        const py = y + h - 12;
        rect(B, x, py, w, 6, "#b2a789");
        for (let k = x; k < x + w; k += 4) rect(B, k, py, 1, 6, "#a3987b");
        rect(B, x, py, w, 1, "#c9bf9f");
        rect(B, x, py + 5, w, 1, "#8f8569");
        rect(B, x, y + h - 2, w, 1, "#d9d4c7"); // 江边栏杆
        for (let k = x + 1; k < x + w; k += 4) px(B, k, y + h - 3, "#8f8a7e");
        // 长椅
        for (let k = x + 12; k < x + w - 4; k += 32) {
          rect(B, k, py - 5, 8, 2, "#8a5d38");
          rect(B, k, py - 6, 8, 1, "#a87648");
          px(B, k + 1, py - 3, "#3a2a1a");
          px(B, k + 6, py - 3, "#3a2a1a");
        }
        for (let k = x + 6; k < x + w; k += 24) lamp(k, py - 2);
        for (let ty = y + 8; ty < py - 12; ty += 14) {
          for (let tx = x + 8; tx < x + w - 6; tx += 14) if (mr() < 0.75) tree(tx + Math.floor(mr() * 4), ty + Math.floor(mr() * 3), 6);
        }
      } else {
        if (w > 80) {
          rect(B, x + Math.floor(w / 2) - 3, y, 6, h, "#a59a7c");
          rect(B, x + Math.floor(w / 2) - 3, y, 1, h, "#bfb497");
        }
        for (let ty = y + 8; ty < y + h - 8; ty += 14) {
          for (let tx = x + 8; tx < x + w - 6; tx += 14) if (mr() < 0.75) tree(tx + Math.floor(mr() * 4), ty + Math.floor(mr() * 3), 6);
        }
      }
      continue;
    }
    rect(B, x, y, w, h, WALK);
    for (let k = x; k < x + w; k += 4) rect(B, k, y, 1, h, WALK_JOINT);
    for (let k = y; k < y + h; k += 4) rect(B, x, k, w, 1, WALK_JOINT);
    // 路缘石 2 像素：外圈亮、内圈暗
    rect(B, x, y, w, 1, CURB);
    rect(B, x, y + h - 1, w, 1, CURB);
    rect(B, x, y, 1, h, CURB);
    rect(B, x + w - 1, y, 1, h, CURB);
    rect(B, x + 1, y + h - 2, w - 2, 1, CURB_LO);
    rect(B, x + w - 2, y + 1, 1, h - 2, CURB_LO);
    // 内部地面
    if (b.z === "res") {
      rect(B, x + 4, y + 4, w - 8, h - 8, pal.grass[0]);
      for (let k = 0; k < (w * h) / 5; k++) px(B, x + 4 + Math.floor(mr() * (w - 8)), y + 4 + Math.floor(mr() * (h - 8)), mr() < 0.5 ? pal.grass[1] : pal.grass[2]);
    } else if (b.z === "cbd" || b.z === "hotel" || b.z === "hq") {
      rect(B, x + 4, y + 4, w - 8, h - 8, "#a6a197");
      for (let k = x + 4; k < x + w - 4; k += 8) rect(B, k, y + 4, 1, h - 8, "#99948a");
      for (let k = y + 4; k < y + h - 4; k += 8) rect(B, x + 4, k, w - 8, 1, "#99948a");
    } else {
      rect(B, x + 4, y + 4, w - 8, h - 8, "#726e67");
      for (let k = 0; k < (w * h) / 12; k++) px(B, x + 4 + Math.floor(mr() * (w - 8)), y + 4 + Math.floor(mr() * (h - 8)), "#6a665f");
    }
    // 行道树坑 + 路灯
    for (let k = x + 10; k < x + w - 6; k += 24) {
      lamp(k, y + 4);
      lamp(k + 12, y + h - 2);
    }
  }

  // ---------- 4. 路面 ----------
  const dblRowFirst = new Set(doublePairs(ROAD_R).map((p) => p[0]));
  const dblRowSecond = new Set(doublePairs(ROAD_R).map((p) => p[1]));
  const dblColFirst = new Set(doublePairs(ROAD_C).map((p) => p[0]));
  const dblColSecond = new Set(doublePairs(ROAD_C).map((p) => p[1]));
  for (const i of city.roadTiles) {
    const tx = i % MW;
    const ty = Math.floor(i / MW);
    const x = tx * S;
    const y = ty * S;
    rect(B, x, y, S, S, ROAD);
    for (let k = 0; k < 14; k++) px(B, x + Math.floor(mr() * S), y + Math.floor(mr() * S), mr() < 0.5 ? ROAD_HI : ROAD_LO);
    if (!isRoad(tx, ty - 1)) rect(B, x, y, S, 1, "#22232a");
    if (!isRoad(tx, ty + 1)) rect(B, x, y + S - 1, S, 1, "#22232a");
    if (!isRoad(tx - 1, ty)) rect(B, x, y, 1, S, "#22232a");
    if (!isRoad(tx + 1, ty)) rect(B, x + S - 1, y, 1, S, "#22232a");
    const hR = ROAD_R.includes(ty);
    const vR = ROAD_C.includes(tx);
    if (hR && !vR) {
      if (dblRowFirst.has(ty)) {
        rect(B, x, y + 13, S, 1, LANE_Y);
        rect(B, x, y + 15, S, 1, LANE_Y);
      } else if (dblRowSecond.has(ty)) {
        rect(B, x, y, S, 1, LANE_Y);
        rect(B, x, y + 2, S, 1, LANE_Y);
      } else for (let k = 0; k < S; k++) if ((x + k) % 12 < 6) px(B, x + k, y + 8, LANE_W);
      const nearX = ROAD_C.includes(tx - 1) || ROAD_C.includes(tx + 1);
      if (nearX && !(dblRowFirst.has(ty) || dblRowSecond.has(ty))) {
        // 斑马线：竖条 2 像素宽
        for (let k = 2; k < 14; k += 3) rect(B, x + 3, y + k, 10, 2, "#d3d6dd");
      }
    }
    if (vR && !hR) {
      if (grid[i] === 3) {
        // 桥：两侧护栏 + 栏杆柱
        rect(B, x, y, 2, S, "#b9b6ad");
        rect(B, x + S - 2, y, 2, S, "#b9b6ad");
        for (let k = 0; k < S; k += 4) {
          px(B, x, y + k, "#e1ddd3");
          px(B, x + S - 1, y + k, "#e1ddd3");
        }
        rect(B, x + 2, y, 1, S, "#22232a");
      }
      if (dblColFirst.has(tx)) {
        rect(B, x + 13, y, 1, S, LANE_Y);
        rect(B, x + 15, y, 1, S, LANE_Y);
      } else if (dblColSecond.has(tx)) {
        rect(B, x, y, 1, S, LANE_Y);
        rect(B, x + 2, y, 1, S, LANE_Y);
      } else for (let k = 0; k < S; k++) if ((y + k) % 12 < 6) px(B, x + 8, y + k, LANE_W);
      const nearY = ROAD_R.includes(ty - 1) || ROAD_R.includes(ty + 1);
      if (nearY && !(dblColFirst.has(tx) || dblColSecond.has(tx)) && grid[i] !== 3) for (let k = 2; k < 14; k += 3) rect(B, x + k, y + 3, 2, 10, "#d3d6dd");
    }
    // 井盖
    if (mr() < 0.05) {
      rect(B, x + 5, y + 5, 4, 4, "#24252b");
      rect(B, x + 6, y + 6, 2, 2, "#3a3c44");
    }
  }

  // ---------- 5. 建筑 ----------
  const drawLot = (l: Lot) => {
    const x = l.x0 * S + 6;
    const y = l.y0 * S + 6;
    const w = (l.x1 - l.x0 + 1) * S - 12;
    const h = (l.y1 - l.y0 + 1) * S - 12;
    const z = l.z;
    const frontY = l.up ? y : y + h - 1;
    if (z === "res") {
      if (w <= 52 && mr() < 0.65) {
        // 两户独栋 + 院子
        const hw = Math.floor((w - 4) / 2);
        for (let k = 0; k < 2; k++) {
          const hx = x + k * (hw + 4);
          const hh = Math.min(h - 12, 24);
          const hy = l.up ? y + 2 : y + h - hh - 2;
          // 院子篱笆
          rect(B, hx - 1, y, hw + 2, 1, "#d8d0bc");
          rect(B, hx - 1, y + h - 1, hw + 2, 1, "#d8d0bc");
          house(hx, hy, hw, hh, pick(["#b4553f", "#8a4a3a", "#5d6a86", "#7a5a46", "#9a7a4a", "#4f6f63"]));
          const yardY = l.up ? hy + hh + 2 : y + 2;
          const yardH = h - hh - 6;
          if (yardH >= 8) {
            if (mr() < 0.4 && hw >= 16) pool(hx + 3, yardY + 1, hw - 8, Math.min(6, yardH - 3));
            else tree(hx + 5 + Math.floor(mr() * Math.max(1, hw - 12)), yardY + 3, 5);
          }
          // 车道
          rect(B, hx + hw - 6, l.up ? y : hy + hh, 4, l.up ? hy - y : y + h - hy - hh, "#9a968d");
        }
      } else {
        // 公寓楼：平顶 + 空调外机 + 水箱 + 太阳能板 + 楼前停车
        const pH = h >= 44 ? 12 : 0;
        const by = l.up ? y + pH : y;
        const roof = pick(["#8a8fa6", "#9b8273", "#7d8c84", "#a39a86", "#7f86a0", "#9a8f9f"]);
        const r = building(x, by, w, h - pH, 4, roof, undefined, 0.45);
        for (let k = r.x + 3; k < r.x + r.w - 8; k += 10) ac(k, r.y + 2);
        if (r.w > 26) tank(r.x + r.w - 9, r.y + r.h - 9);
        if (r.w > 30 && r.h > 16) solar(r.x + 3, r.y + r.h - 9, Math.min(16, r.w - 16), 7);
        rect(B, r.x + r.w - 9, r.y + 2, 6, 5, shade(roof, -0.25)); // 楼梯间
        rect(B, r.x + r.w - 9, r.y + 2, 6, 1, shade(roof, 0.2));
        if (pH) parkedRow(x, l.up ? y : y + h - pH, w, pH - 2);
      }
    } else if (z === "food") {
      const aw = pick([["#d9443a", "#f2efe6"], ["#2f8a5b", "#f2efe6"], ["#e08a2a", "#f6e7c8"], ["#2c6aa8", "#f2efe6"]]);
      const by = l.up ? y + 8 : y;
      const r = building(x, by, w, h - 8, 3, pick(["#6e5a4e", "#5d5560", "#7a6450", "#5e6a72"]), undefined, 0.6, "#ffcf8a");
      ac(r.x + 2, r.y + 2);
      if (r.w > 24) ac(r.x + r.w - 8, r.y + 2);
      // 排烟管
      rect(B, r.x + Math.floor(r.w / 2), r.y + 3, 3, 3, "#9aa0a8");
      px(B, r.x + Math.floor(r.w / 2) + 1, r.y + 4, "#3a3c44");
      // 条纹遮阳棚（带波浪边）
      const ay = l.up ? by - 2 : by + h - 8 - 2;
      for (let k = 0; k < w; k++) {
        rect(B, x + k, ay, 1, 4, (k >> 2) % 2 ? aw[1] : aw[0]);
        if (k % 4 === 1) px(B, x + k, ay + 4, (k >> 2) % 2 ? aw[1] : aw[0]);
      }
      rect(L, x, ay, w, 4, shade(aw[0], 0.35));
      // 外摆：圆桌 + 遮阳伞
      const ty = l.up ? y : y + h - 6;
      for (let k = x + 4; k < x + w - 6; k += 12) {
        rect(B, k, ty + 1, 5, 4, "rgba(0,0,0,.25)");
        rect(B, k - 1, ty, 5, 4, pick(["#f2efe6", aw[0], "#f6d55a"]));
        px(B, k + 1, ty + 1, "#8a7a6a");
      }
      glow(G, x + w / 2, frontY, 22, "rgba(255,190,110,A)", 0.34);
    } else if (z === "night") {
      const r = building(x, y, w, h, 4, pick(["#2c2740", "#332a46", "#252338"]), "#1a1628", 0.2, "#c98cff");
      rect(L, x + 1, y + h - 2, w - 2, 1, "#c98cff");
      const colr = pick(["#ff4fa3", "#3fe0ff", "#b35cff", "#ffdf3f"]);
      const word = pick(["KTV", "BAR", "PUB", "LIVE"]);
      const tw = textKW(word, 2);
      const tx = r.x + Math.floor((r.w - tw) / 2);
      const ty = r.y + Math.floor((r.h - 10) / 2);
      rect(B, tx - 2, ty - 2, tw + 4, 14, "#15121f");
      textK(B, word, tx, ty, shade(colr, -0.35), 2);
      textK(L, word, tx, ty, colr, 2);
      glow(G, x + w / 2, y + h / 2, 30, hexAT(colr), 0.4);
      glow(G, x + w / 2, frontY, 18, hexAT(colr), 0.25);
    } else if (z === "snack") {
      const n = Math.max(2, Math.floor(w / 18));
      const sw = Math.floor((w - (n - 1) * 2) / n);
      for (let k = 0; k < n; k++) {
        const sx = x + k * (sw + 2);
        const tarp = pick([["#2c6aa8", "#e7e3da"], ["#c43a32", "#efe7d6"], ["#2f8a5b", "#efe7d6"], ["#d08a2a", "#f3e6c9"]]);
        rect(B, sx + 2, y + 4, sw, h - 8, SHADOW);
        for (let q = 0; q < sw; q++) rect(B, sx + q, y + 2, 1, h - 10, (q >> 2) % 2 ? tarp[1] : tarp[0]);
        rect(B, sx, y + 2, sw, 1, shade(tarp[0], 0.3));
        rect(B, sx, y + h - 9, sw, 2, shade(tarp[0], -0.35));
        rect(L, sx, y + h - 7, sw, 3, "#ffb36b");
        // 灯笼串
        for (let q = sx + 2; q < sx + sw - 1; q += 5) {
          rect(B, q, y + h - 7, 2, 2, "#ff3b30");
          px(L, q, y + h - 7, "#ff8a6a");
        }
      }
      // 小桌凳
      for (let k = x + 2; k < x + w - 6; k += 10) {
        rect(B, k, y + h - 4, 6, 2, "#d8d2c4");
        px(B, k + 2, y + h - 4, "#e04a3c");
      }
      glow(G, x + w / 2, y + h / 2, 26, "rgba(255,150,80,A)", 0.38);
    } else if (z === "cbd") {
      const pod = building(x, y, w, h, 3, "#6b7383", "#3c4250", 0.5, "#bfe6ff");
      const tx = pod.x + 3;
      const ty = pod.y + 3;
      const tw = pod.w - 6;
      const th = pod.h - 6;
      rect(B, tx + 14, ty + 14, tw, th, SHADOW);
      rect(B, tx, ty, tw, th, "#2f5f8c");
      // 玻璃幕墙：竖向窗框 + 反光斜带
      for (let k = tx + 1; k < tx + tw - 1; k += 4) rect(B, k, ty, 1, th, "#3f78ab");
      for (let k = ty + 3; k < ty + th; k += 4) rect(B, tx, k, tw, 1, "#284f75");
      for (let d = 0; d < tw + th; d += 9) {
        for (let k = 0; k < 3; k++) {
          for (let yy = 0; yy < th; yy++) {
            const xx = d + k - yy;
            if (xx >= 0 && xx < tw) px(B, tx + xx, ty + yy, "rgba(180,220,255,.12)");
          }
        }
      }
      rect(B, tx, ty, tw, 1, "#7fb2de");
      rect(B, tx, ty, 1, th, "#5f97c8");
      rect(B, tx + tw - 1, ty, 1, th, "#1d3a58");
      rect(B, tx, ty + th - 1, tw, 1, "#1d3a58");
      for (let wy = ty + 1; wy < ty + th - 1; wy += 4) {
        for (let wx = tx + 2; wx < tx + tw - 2; wx += 4) if (mr() < 0.45) rect(L, wx, wy, 2, 2, "#bfe6ff");
      }
      if (tw >= 24 && th >= 20) {
        const hx = tx + Math.floor(tw / 2) - 7;
        const hy = ty + Math.floor(th / 2) - 7;
        for (let yy = 0; yy < 14; yy++) for (let xx = 0; xx < 14; xx++) if ((xx - 6.5) ** 2 + (yy - 6.5) ** 2 <= 49) px(B, hx + xx, hy + yy, "#3a3f4a");
        for (let yy = 0; yy < 14; yy++) for (let xx = 0; xx < 14; xx++) {
          const d = (xx - 6.5) ** 2 + (yy - 6.5) ** 2;
          if (d <= 49 && d > 36) px(B, hx + xx, hy + yy, "#e8c34a");
        }
        textK(B, "H", hx + 4, hy + 2, "#e8c34a", 2);
        for (const [ax, ay] of [[hx + 1, hy + 7], [hx + 12, hy + 7], [hx + 7, hy + 1], [hx + 7, hy + 12]]) {
          px(B, ax, ay, "#ff4a4a");
          px(L, ax, ay, "#ff6a6a");
        }
      }
    } else if (z === "hotel") {
      const r = building(x, y, w, h, 6, "#cfc3d9", "#8f82a2", 0.55);
      const pw = Math.max(8, Math.floor(r.w * 0.45));
      const ph = Math.max(6, Math.floor(r.h * 0.35));
      const px0 = r.x + r.w - pw - 3;
      const py0 = l.up ? r.y + r.h - ph - 3 : r.y + 3;
      pool(px0, py0, pw, ph);
      for (let k = px0; k < px0 + pw - 2; k += 5) {
        rect(B, k, l.up ? py0 - 5 : py0 + ph + 2, 3, 3, "#f2efe6");
        px(B, k + 1, l.up ? py0 - 5 : py0 + ph + 2, "#e24b5b");
      }
      ac(r.x + 2, l.up ? r.y + r.h - 6 : r.y + 2);
      const word = w >= 44 ? "HOTEL" : "H";
      const tw = textKW(word, 2);
      const tx = x + Math.floor((w - tw) / 2);
      const ty = l.up ? r.y + 1 : r.y + r.h - 12;
      rect(B, tx - 2, ty - 2, tw + 4, 14, "#2a2234");
      textK(B, word, tx, ty, "#c8a23a", 2);
      textK(L, word, tx, ty, "#ffcf4a", 2);
      glow(G, x + w / 2, ty + 5, 26, "rgba(255,207,74,A)", 0.32);
    } else if (z === "hq") {
      const pH = h >= 44 ? 12 : 0;
      const by = l.up ? y + pH : y;
      const r = building(x, by, w, h - pH, 5, "#3a3f5a", "#1c1f30", 0.6);
      // 琥珀色鹰标
      rect(B, r.x + 3, r.y + 3, 12, 10, "#ffb02e");
      rect(B, r.x + 5, r.y + 5, 8, 2, "#6a3e00");
      rect(B, r.x + 7, r.y + 7, 4, 4, "#6a3e00");
      rect(L, r.x + 3, r.y + 3, 12, 10, "#ffd27a");
      const tw = textKW("24H", 2);
      const tx = r.x + r.w - tw - 2;
      textK(B, "24H", tx, r.y + 2, "#b87a1a", 2);
      textK(L, "24H", tx, r.y + 2, "#ffb02e", 2);
      glow(G, r.x + r.w / 2, r.y + r.h / 2, 30, "rgba(255,176,46,A)", 0.45);
      if (pH) parkedRow(x, l.up ? y : y + h - pH, w, pH - 2);
    }
  };
  for (const l of city.lots) drawLot(l);

  // ---------- 6. 停车楼（东方小区那块） ----------
  const pk = city.lots.find((l) => l.x0 === 0 && l.y0 === 13);
  if (pk) {
    const x = pk.x0 * S + 6;
    const y = pk.y0 * S + 6;
    const w = (pk.x1 - pk.x0 + 1) * S - 12;
    const h = (pk.y1 - pk.y0 + 1) * S - 12;
    L.clearRect(x - 2, y - 2, w + 4, h + 4);
    G.clearRect(x - 8, y - 8, w + 16, h + 16);
    rect(B, x + 4, y + 4, w, h, SHADOW);
    rect(B, x - 2, y - 2, w + 4, h + 4, "#4b4e57");
    rect(B, x, y, w, h, "#7b7e87");
    const gx = pk.ex * S + 8;
    // 楼顶车位
    for (let k = x + 26; k + 9 <= x + w; k += 10) {
      rect(B, k, y + 2, 1, 18, "#e6e7ea");
      if (mr() < 0.6) drawCar2(B, k + 5, y + 11, 0, -1, pick(CAR_COLS));
    }
    rect(B, x + w - 1 - 9, y + 2, 1, 18, "#e6e7ea");
    // 通道箭头 + 坡道
    for (let k = x + 24; k < x + w - 14; k += 10) {
      px(B, k, y + 25, "#e0b33a");
      rect(B, k + 1, y + 26, 2, 1, "#e0b33a");
      px(B, k, y + 27, "#e0b33a");
    }
    rect(B, x + w - 10, y + 22, 10, 9, "#3a3c43");
    for (let k = 0; k < 10; k++) px(B, x + w - 10 + k, y + 22, k % 2 ? "#1d1f26" : "#e0b33a");
    // 正面：楼板 / 露出来一层车 / 楼板 / 底层与入口
    const fy = y + h - 14;
    rect(B, x, fy, w, 2, "#a3a6ae");
    rect(B, x, fy + 2, w, 4, "#1c1d22");
    for (let k = x + 3; k < x + w - 4; k += 7) {
      const c = pick(CAR_COLS);
      rect(B, k, fy + 2, 4, 2, c);
      rect(B, k, fy + 4, 1, 1, "#ff4a4a");
      rect(B, k + 3, fy + 4, 1, 1, "#ff4a4a");
      px(L, k, fy + 4, "#ff6a6a");
      px(L, k + 3, fy + 4, "#ff6a6a");
    }
    rect(B, x, fy + 6, w, 2, "#a3a6ae");
    rect(B, x, fy + 8, w, 6, "#5b5e68");
    rect(B, gx - 8, fy + 8, 16, 6, "#17181d");
    rect(L, gx - 8, fy + 8, 16, 1, "#3a3d4a");
    rect(B, gx + 10, fy + 8, 6, 5, "#d9d4c7");
    rect(B, gx + 12, fy + 9, 2, 2, "#7fc2ff");
    rect(L, gx + 12, fy + 9, 2, 2, "#cfe9ff");
    // 道闸
    for (let k = 0; k < 14; k++) px(B, gx - 8 + k, y + h + 2, k % 4 < 2 ? "#e23b3b" : "#ffffff");
    // P 招牌：上蓝下黑
    const sx = x + 2;
    const sy = y + 10;
    rect(B, sx - 1, sy - 1, 20, 29, "#1b2a44");
    rect(B, sx, sy, 18, 16, "#2a6fb0");
    rect(B, sx, sy + 16, 18, 11, "#101218");
    bitmap(B, BIG_P, sx + 4, sy + 1, "#ffffff", 2);
    bitmap(L, BIG_P, sx + 4, sy + 1, "#ffffff", 2);
    textK(B, "52", sx + 2, sy + 17, "#3aa860", 2);
    textK(L, "52", sx + 2, sy + 17, "#5dff8a", 2);
    glow(G, sx + 9, sy + 6, 20, "rgba(90,170,255,A)", 0.45);
  }

  // ---------- 7. 一点人气：路上的车、江边的人（静态摆拍，预览用） ----------
  const dblRows = new Set(doublePairs(ROAD_R).flat());
  const dblCols = new Set(doublePairs(ROAD_C).flat());
  const roadsH = ROAD_R.filter((r) => !dblRows.has(r));
  const roadsV = ROAD_C.filter((c) => !dblCols.has(c));
  for (let k = 0; k < 26; k++) {
    if (mr() < 0.5) {
      const ty = pick(roadsH);
      const tx = Math.floor(mr() * MW);
      if (ROAD_C.includes(tx)) continue;
      const east = mr() < 0.5;
      drawCar2(B, tx * S + 8, ty * S + (east ? 12 : 4), east ? 1 : -1, 0, pick(CAR_COLS));
    } else {
      const tx = pick(roadsV);
      const ty = Math.floor(mr() * MH);
      if (ROAD_R.includes(ty) || RIVER.includes(ty)) continue;
      const south = mr() < 0.5;
      drawCar2(B, tx * S + (south ? 4 : 12), ty * S + 8, 0, south ? 1 : -1, pick(CAR_COLS));
    }
  }
  const skin = ["#f1c9a5", "#e0ac84", "#c98e65"];
  const shirt = ["#e24b5b", "#3b7dd8", "#f2c14e", "#ffffff", "#7a4fc9", "#2fb39a", "#ff8fb1"];
  for (const b of city.blocks.filter((bb) => bb.z === "river")) {
    const x = b.x0 * S;
    const y = b.y0 * S;
    const w = (b.x1 - b.x0 + 1) * S;
    const h = (b.y1 - b.y0 + 1) * S;
    const py = y + h - 12;
    for (let k = x + 6; k < x + w - 6; k += 9 + Math.floor(mr() * 10)) {
      const foot = py + 2 + Math.floor(mr() * 3);
      const n = mr() < 0.4 ? 2 : mr() < 0.5 ? 3 : 1;
      for (let q = 0; q < n; q++) {
        const hx = k + q * 4;
        const kid = n === 3 && q === 2;
        const ph = kid ? 5 : 8;
        rect(B, hx + 1, foot - ph + 1 + 2, 3, ph - 1, "rgba(0,0,0,.25)");
        rect(B, hx, foot - ph, 3, 2, pick(["#1d1a18", "#3a2a20", "#5a3a22"]));
        px(B, hx + 1, foot - ph + 1, pick(skin));
        rect(B, hx, foot - ph + 2, 3, kid ? 2 : 3, pick(shirt));
        rect(B, hx, foot - (kid ? 1 : 2), 1, kid ? 1 : 2, "#24324f");
        rect(B, hx + 2, foot - (kid ? 1 : 2), 1, kid ? 1 : 2, "#24324f");
      }
      if (n === 2 && mr() < 0.5) {
        // 小爱心
        const hx = k + 2;
        const hy = foot - 13;
        px(B, hx, hy, "#ff5a8a");
        px(B, hx + 2, hy, "#ff5a8a");
        rect(B, hx, hy + 1, 3, 1, "#ff5a8a");
        px(B, hx + 1, hy + 2, "#ff5a8a");
      }
    }
  }

  return { base: baseC, lit: litC, glowC };
}
