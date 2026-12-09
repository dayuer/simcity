import { getPlatform } from "../platform";
// 4 倍精度城市底图（预览版）：每格 32 像素。布局、路网、地块和游戏里完全一样（同一份 city_json），
// 在 2 倍版（city2x.ts）的基础上再细一倍：树叶成簇、窗户有窗框和窗帘、瓦片一片片、车有后视镜和轮子、人有头发衣服鞋。
// 只出静态底图 + 灯光层 + 光晕层，给 map2x-lab.html?res=4 预览用。

import type { Lot } from "./city";
import { MH, MW, ROAD_C } from "./city";
import type { World } from "./world";
import { FONT, glow, hexAT, mulberry32, px, rect, shade, type Ctx2D } from "../gfx/pixel";
import { drawCar4, drawPerson4 } from "./sprites4x";
export { drawCar4, drawPerson4 };

export const S4 = 32;
export const W4 = MW * S4;
export const H4 = MH * S4;
const S = S4;

interface Pal {
  grass: string[];
  tree: { hi: string; mid: string; lo: string; deep: string; trunk: string; blossom?: string };
  water: [string, string, string];
}
const SEASON: Record<string, Pal> = {
  spring: { grass: ["#4a7a3a", "#548743", "#416d33", "#5c9149"], tree: { hi: "#8fd06c", mid: "#5aa64d", lo: "#3d8038", deep: "#2a5a2a", trunk: "#6b4a2e", blossom: "#f4a9c6" }, water: ["#245683", "#3a73a8", "#173f63"] },
  summer: { grass: ["#3d6a34", "#46783b", "#355e2e", "#4f8541"], tree: { hi: "#7cc362", mid: "#4a9a40", lo: "#326e31", deep: "#224d24", trunk: "#6b4a2e" }, water: ["#1f4a76", "#2b5f92", "#163a5e"] },
  autumn: { grass: ["#6f7438", "#7b7f3f", "#626630", "#87893f"], tree: { hi: "#f6c35a", mid: "#d89030", lo: "#b05a2a", deep: "#7a3a1e", trunk: "#5e3f26" }, water: ["#22476b", "#33608a", "#183755"] },
  winter: { grass: ["#c9d3dd", "#d6dee7", "#b9c4d0", "#e6ecf2"], tree: { hi: "#ffffff", mid: "#e2e9f0", lo: "#a9b8c8", deep: "#7f93a8", trunk: "#5a4636" }, water: ["#46698e", "#6f92b6", "#365676"] },
};

const ROAD = "#30323a";
const ROAD_HI = "#393b44";
const ROAD_LO = "#292b31";
const LANE_W = "#b3b7c1";
const LANE_Y = "#d8b048";
const SHADOW = "rgba(10,14,30,.34)";
const GLASS = "#25304a";
const GLASS_HI = "#3c4b6e";
const CAR_COLS = ["#e9ecf2", "#1d1f26", "#b8bec9", "#9b2a2a", "#2a4f8f", "#3a5d4a", "#e0b33a", "#c86b2a"];

export interface City4xLayers {
  base: HTMLCanvasElement;
  lit: HTMLCanvasElement;
  glowC: HTMLCanvasElement;
}

function layer(w: number, h: number): [HTMLCanvasElement, Ctx2D] {
  const c = getPlatform().createCanvas();
  c.width = w;
  c.height = h;
  const x = c.getContext("2d")!;
  x.imageSmoothingEnabled = false;
  return [c, x];
}

function textK(c: Ctx2D, s: string, x: number, y: number, col: string, k: number) {
  c.fillStyle = col;
  for (let n = 0; n < s.length; n++) {
    const g = FONT[s[n]] ?? FONT[" "];
    for (let i = 0; i < 15; i++) if (g[i] === "1") c.fillRect(x + n * 4 * k + (i % 3) * k, y + Math.floor(i / 3) * k, k, k);
  }
}
const textKW = (s: string, k: number) => (s.length * 4 - 1) * k;
/** 招牌字：先画 1 像素暗边再画字，霓虹字在灯光层再画一遍。 */
function signText(B: Ctx2D, L: Ctx2D, s: string, x: number, y: number, col: string, k: number) {
  for (const [dx, dy] of [[-1, 0], [1, 0], [0, -1], [0, 1]]) textK(B, s, x + dx, y + dy, "#0d0b14", k);
  textK(B, s, x, y, shade(col, -0.3), k);
  textK(L, s, x, y, col, k);
}

/** preview：预览页摆拍路上的车和江边的人、停车楼余位数和道闸也画进底图；游戏里这些由动态层画。 */
export function buildCity4x(world: World, season: string, opts: { preview?: boolean } = {}): City4xLayers {
  const pal = SEASON[season] ?? SEASON.summer;
  const city = world;
  const MWw = world.mw;
  const MHw = world.mh;
  const CW = MWw * S;
  const CH = MHw * S;
  const RR = world.roadRows;
  const RC = world.roadCols;
  const RIVER = world.river;
  const [DR0, DR1] = world.dblRows;
  const [DC0, DC1] = world.dblCols;
  const [baseC, B] = layer(CW, CH);
  const [litC, L] = layer(CW, CH);
  const [glowC, G] = layer(CW, CH);
  const mr = mulberry32((((world.seed ?? 20261118) ^ 20261118 ^ 4242) >>> 0));
  const pick = <T,>(a: T[]) => a[Math.floor(mr() * a.length)];
  const grid = city.grid;
  const isRoad = (tx: number, ty: number) =>
    tx < 0 || ty < 0 || tx >= MWw || ty >= MHw ? true : grid[ty * MWw + tx] === 1 || grid[ty * MWw + tx] === 3;

  // ---------- 小部件 ----------
  /** 树：几簇叶团拼成的树冠，每簇自己有亮面暗面；树干 + 投影。 */
  const tree = (x: number, y: number, r = 12) => {
    const t = pal.tree;
    for (let yy = -r; yy <= r; yy++) for (let xx = -r; xx <= r; xx++) if (xx * xx + yy * yy <= r * r) px(B, x + xx + 6, y + yy + 8, SHADOW);
    rect(B, x - 2, y + r - 3, 4, 6, t.trunk);
    rect(B, x - 2, y + r - 3, 1, 6, shade(t.trunk, 0.2));
    const clumps: [number, number, number][] = [[0, 0, r * 0.78]];
    for (let k = 0; k < 6; k++) {
      const a = (k / 6) * Math.PI * 2 + mr() * 0.6;
      clumps.push([Math.cos(a) * r * 0.45, Math.sin(a) * r * 0.45, r * (0.42 + mr() * 0.12)]);
    }
    // 先画暗的底，再一簇簇叠上去（后画的在上），左上亮右下暗
    clumps.sort((a, b) => a[0] + a[1] - (b[0] + b[1]));
    for (const [cx0, cy0, cr] of clumps) {
      for (let yy = -Math.ceil(cr); yy <= cr; yy++) {
        for (let xx = -Math.ceil(cr); xx <= cr; xx++) {
          const d = xx * xx + yy * yy;
          if (d > cr * cr) continue;
          const edge = d > (cr - 1.2) * (cr - 1.2);
          const lit = xx + yy < -cr * 0.55;
          const dark = xx + yy > cr * 0.45;
          let col = edge ? t.deep : lit ? t.hi : dark ? t.lo : t.mid;
          if (t.blossom && !edge && mr() < 0.14) col = mr() < 0.3 ? "#ffffff" : t.blossom;
          else if (!edge && mr() < 0.07) col = shade(col, 0.15);
          px(B, Math.round(x + cx0 + xx), Math.round(y + cy0 + yy), col);
        }
      }
    }
  };
  /** 路灯：灯杆 + 弯臂 + 灯罩，夜里灯罩亮、地上一圈光。 */
  const lamp = (x: number, y: number) => {
    rect(B, x + 1, y + 1, 3, 2, "rgba(0,0,0,.3)");
    rect(B, x, y - 9, 2, 10, "#2a2b32");
    px(B, x, y - 9, "#4a4c55");
    rect(B, x, y - 10, 5, 1, "#2a2b32");
    rect(B, x + 3, y - 10, 3, 2, "#4a4c55");
    rect(B, x + 3, y - 9, 3, 1, "#fff1c0");
    rect(L, x + 2, y - 10, 5, 3, "#fff6d8");
    glow(G, x + 4, y - 6, 30, "rgba(255,214,140,A)", 0.42);
  };
  const ac = (x: number, y: number) => {
    rect(B, x + 2, y + 2, 10, 8, "rgba(0,0,0,.3)");
    rect(B, x, y, 10, 8, "#c4c7cf");
    rect(B, x, y, 10, 1, "#e4e7ec");
    rect(B, x + 9, y, 1, 8, "#9a9ea8");
    // 风扇：圆 + 叶片
    for (let yy = 0; yy < 6; yy++) for (let xx = 0; xx < 6; xx++) if ((xx - 2.5) ** 2 + (yy - 2.5) ** 2 <= 7) px(B, x + 2 + xx, y + 1 + yy, "#5a5e68");
    px(B, x + 4, y + 2, "#9aa0aa");
    px(B, x + 5, y + 4, "#9aa0aa");
    px(B, x + 3, y + 5, "#9aa0aa");
    px(B, x + 4, y + 4, "#2a2c33");
  };
  const tank = (x: number, y: number) => {
    for (let yy = 0; yy < 12; yy++) for (let xx = 0; xx < 12; xx++) {
      const d = (xx - 5.5) ** 2 + (yy - 5.5) ** 2;
      if (d <= 32) px(B, x + xx + 3, y + yy + 3, "rgba(0,0,0,.3)");
    }
    for (let yy = 0; yy < 12; yy++) for (let xx = 0; xx < 12; xx++) {
      const d = (xx - 5.5) ** 2 + (yy - 5.5) ** 2;
      if (d > 32) continue;
      px(B, x + xx, y + yy, d > 24 ? "#6d614f" : xx + yy < 9 ? "#c2b49b" : "#9d8f78");
    }
    rect(B, x + 4, y + 4, 4, 4, "#7a6d58");
  };
  const solar = (x: number, y: number, w: number, h: number) => {
    rect(B, x + 1, y + 1, w, h, "rgba(0,0,0,.3)");
    rect(B, x, y, w, h, "#24365c");
    for (let k = x; k < x + w; k += 5) rect(B, k, y, 1, h, "#5a78b0");
    for (let k = y; k < y + h; k += 4) rect(B, x, k, w, 1, "#16223d");
    rect(B, x, y, w, 1, "#8fb0e4");
    rect(B, x, y + h - 1, w, 1, "#101a30");
  };
  const vent = (x: number, y: number) => {
    rect(B, x + 1, y + 1, 5, 5, "rgba(0,0,0,.3)");
    rect(B, x, y, 5, 5, "#a8acb5");
    rect(B, x + 1, y + 1, 3, 3, "#6a6e78");
    rect(B, x + 1, y + 2, 3, 1, "#8a8e98");
  };
  /** 一扇窗：窗框 + 玻璃反光 + 窗台；夜里一部分亮（暖黄 / 冷白 / 电视蓝），有的拉着窗帘。 */
  const win = (x: number, y: number, w: number, h: number, frame: string, litP: number, litCol: string) => {
    rect(B, x - 1, y - 1, w + 2, h + 2, frame);
    rect(B, x, y, w, h, GLASS);
    rect(B, x, y, Math.max(1, Math.floor(w / 2)), 1, GLASS_HI);
    rect(B, x - 1, y + h, w + 2, 1, shade(frame, 0.25));
    if (mr() < litP) {
      const c = mr() < 0.12 ? "#9ec7ff" : litCol;
      rect(L, x, y, w, h, c);
      if (mr() < 0.4) rect(L, x, y, Math.ceil(w / 2), h, shade(c, -0.25)); // 半拉窗帘
    }
  };
  /** 平顶楼：女儿墙 + 屋顶（防水层纹理）+ 南墙（窗户一排排、楼层线）+ 投影。返回屋顶内区域。 */
  const building = (x: number, y: number, w: number, h: number, hgt: number, roof: string, wallCol?: string, winLit = 0.35, winCol = "#ffd98a") => {
    const sh = Math.min(hgt * 4, 28);
    rect(B, x + sh, y + sh, w, h, SHADOW);
    const wallH = Math.min(18, Math.max(7, hgt * 2 + 3));
    const wall = wallCol ?? shade(roof, -0.4);
    rect(B, x, y + h - wallH, w, wallH, wall);
    for (let ly = y + h - wallH + 7; ly < y + h - 1; ly += 7) rect(B, x, ly, w, 1, shade(wall, -0.18)); // 楼层线
    for (let wy = y + h - wallH + 2; wy + 4 <= y + h - 2; wy += 7) {
      for (let wx = x + 4; wx + 4 <= x + w - 3; wx += 7) win(wx, wy, 4, 4, shade(wall, 0.22), winLit, winCol);
    }
    const rh = h - wallH;
    rect(B, x, y, w, rh, roof);
    for (let k = 0; k < (w * rh) / 10; k++) px(B, x + 2 + Math.floor(mr() * (w - 4)), y + 2 + Math.floor(mr() * (rh - 4)), shade(roof, mr() < 0.5 ? 0.06 : -0.07));
    // 女儿墙 2 像素：外沿亮、内侧暗
    rect(B, x, y, w, 2, shade(roof, 0.3));
    rect(B, x, y, 2, rh, shade(roof, 0.18));
    rect(B, x + w - 2, y, 2, rh, shade(roof, -0.22));
    rect(B, x, y + rh - 2, w, 2, shade(roof, -0.3));
    rect(B, x + 2, y + 2, w - 4, 1, shade(roof, -0.12));
    rect(B, x + 2, y + 2, 1, rh - 4, shade(roof, -0.08));
    // 避雷针 / 天线
    rect(B, x + 3, y + 3, 1, 1, "#d9dbe0");
    return { x: x + 4, y: y + 4, w: w - 8, h: rh - 8 };
  };
  /** 坡屋顶小楼：一行行瓦片（错缝）、屋脊、山墙、烟囱冒烟口；南墙有门、窗、窗台花箱。 */
  const house = (x: number, y: number, w: number, h: number, roof: string) => {
    rect(B, x + 7, y + 7, w, h, SHADOW);
    const wallH = 9;
    const wall = pick(["#e7dfcf", "#d9cdb8", "#efe6d6", "#cfc2ae", "#e2d4c4"]);
    rect(B, x, y + h - wallH, w, wallH, wall);
    rect(B, x, y + h - 1, w, 1, shade(wall, -0.35));
    const door = x + Math.floor(w / 2) - 2;
    rect(B, door - 1, y + h - 8, 6, 8, shade(wall, -0.2));
    rect(B, door, y + h - 7, 4, 7, "#6b4a2e");
    px(B, door + 3, y + h - 4, "#e0b33a");
    rect(L, door - 1, y + h - 9, 6, 1, "#ffd98a");
    for (let k = x + 3; k + 5 < x + w - 2; k += 9) {
      if (Math.abs(k - door) < 7) continue;
      win(k, y + h - 7, 4, 4, "#f2efe6", 0.55, "#ffd98a");
      rect(B, k - 1, y + h - 2, 6, 1, pick(["#e24b5b", "#f2c14e", "#e88fb0"])); // 花箱
    }
    const rh = h - wallH;
    const half = Math.floor(rh / 2);
    for (let yy = 0; yy < rh; yy++) {
      const up = yy < half;
      const base = up ? shade(roof, 0.12) : shade(roof, -0.16);
      rect(B, x, y + yy, w, 1, base);
      // 瓦片：每 3 行一排，错缝竖缝
      if (yy % 3 === 2) rect(B, x, y + yy, w, 1, shade(base, -0.16));
      else for (let k = ((Math.floor(yy / 3) % 2) * 3) + x; k < x + w; k += 6) px(B, k, y + yy, shade(base, -0.12));
    }
    rect(B, x, y + half, w, 2, shade(roof, 0.38)); // 屋脊
    rect(B, x, y + half + 2, w, 1, shade(roof, -0.3));
    rect(B, x, y, w, 1, shade(roof, 0.28));
    rect(B, x, y, 1, rh, shade(roof, 0.2));
    rect(B, x + w - 1, y, 1, rh, shade(roof, -0.32));
    // 烟囱
    const cx = x + w - 9;
    rect(B, cx + 2, y + 3, 6, 6, SHADOW);
    rect(B, cx, y + 1, 6, 6, "#8a5444");
    for (let k = 0; k < 6; k += 2) rect(B, cx, y + 1 + k, 6, 1, "#7a4a3a");
    rect(B, cx + 1, y + 2, 4, 2, "#2a1a14");
  };
  const pool = (x: number, y: number, w: number, h: number) => {
    rect(B, x - 2, y - 2, w + 4, h + 4, "#eeebe2");
    for (let k = x - 2; k < x + w + 2; k += 4) rect(B, k, y - 2, 1, h + 4, "#dcd8cc");
    rect(B, x, y, w, h, "#3a9ad9");
    rect(B, x, y, w, 2, "#2c7fb8");
    for (let k = 0; k < (w * h) / 14; k++) rect(B, x + Math.floor(mr() * (w - 3)), y + 2 + Math.floor(mr() * (h - 3)), 3, 1, "#8fd3f5");
    // 扶梯
    rect(B, x + w - 4, y - 2, 1, 4, "#c9ccd4");
    rect(B, x + w - 2, y - 2, 1, 4, "#c9ccd4");
    rect(L, x, y, w, h, "rgba(90,200,255,.5)");
  };
  const parkedRow = (x: number, y: number, w: number, h: number) => {
    rect(B, x, y, w, h, "#4a4c55");
    for (let k = 0; k < (w * h) / 12; k++) px(B, x + Math.floor(mr() * w), y + Math.floor(mr() * h), "#52545d");
    for (let k = x + 2; k < x + w - 1; k += 17) rect(B, k, y, 1, 10, "#d9dbe0");
    for (let k = x + 3; k + 15 <= x + w; k += 17) if (mr() < 0.65) drawCar4(B, k + 7, y + h / 2 + 2, 0, 1, pick(CAR_COLS));
  };
  const bench = (x: number, y: number) => {
    rect(B, x + 1, y + 2, 16, 5, "rgba(0,0,0,.25)");
    rect(B, x, y, 16, 2, "#a87648");
    rect(B, x, y + 2, 16, 2, "#8a5d38");
    rect(B, x, y + 4, 16, 1, "#6a4428");
    rect(B, x + 1, y + 5, 1, 2, "#2a2c33");
    rect(B, x + 14, y + 5, 1, 2, "#2a2c33");
  };

  // ---------- 1. 草地（预绘 64×64 噪声块再平铺，替代逐像素 500 万次 fillRect，烘焙耗时从数秒降至百毫秒内） ----------
  const TILE = 64;
  const grassTile = getPlatform().createCanvas();
  grassTile.width = TILE;
  grassTile.height = TILE;
  const gt = grassTile.getContext("2d")!;
  gt.fillStyle = pal.grass[0];
  gt.fillRect(0, 0, TILE, TILE);
  for (let y = 0; y < TILE; y++) {
    for (let x = 0; x < TILE; x++) {
      const v = mr();
      if (v < 0.1) {
        gt.fillStyle = pal.grass[1];
        gt.fillRect(x, y, 1, 1);
      } else if (v < 0.17) {
        gt.fillStyle = pal.grass[2];
        gt.fillRect(x, y, 1, 1);
      } else if (v < 0.18) {
        gt.fillStyle = pal.grass[3];
        gt.fillRect(x, y, 1, 1);
      }
    }
  }
  for (let y = 0; y < CH; y += TILE) {
    for (let x = 0; x < CW; x += TILE) {
      B.drawImage(grassTile as unknown as CanvasImageSource, x, y);
    }
  }
  // 草丛（一小撮竖线）+ 小花
  for (let k = 0; k < 2600; k++) {
    const x = Math.floor(mr() * CW);
    const y = Math.floor(mr() * CH);
    if (mr() < 0.7) {
      px(B, x, y, pal.grass[3]);
      px(B, x + 1, y - 1, pal.grass[3]);
      px(B, x + 2, y, pal.grass[2]);
    } else {
      const f = pick(["#f2efe6", "#f6d55a", "#e88fb0", "#b38cf0"]);
      px(B, x, y, f);
      px(B, x + 1, y + 1, shade(f, -0.2));
    }
  }

  // ---------- 2. 江：深浅过渡、波纹、沙岸、夜里灯影 ----------
  for (const ty of RIVER) {
    for (let tx = 0; tx < MWw; tx++) {
      if (grid[ty * MWw + tx] !== 2) continue;
      const x = tx * S;
      const y = ty * S;
      for (let yy = 0; yy < S; yy++) {
        const depth = ty === RIVER[0] ? yy / S : 1 - yy / S; // 越靠江心越深
        rect(B, x, y + yy, S, 1, depth > 0.55 ? pal.water[2] : depth > 0.2 ? pal.water[0] : shade(pal.water[0], 0.08));
      }
      if (ty === RIVER[0]) {
        rect(B, x, y, S, 4, "#a59a7c");
        rect(B, x, y + 4, S, 2, "#c9bf9f");
        for (let k = 0; k < 6; k++) px(B, x + Math.floor(mr() * S), y + Math.floor(mr() * 4), "#8d8366");
      } else {
        rect(B, x, y + S - 4, S, 4, "#a59a7c");
        rect(B, x, y + S - 6, S, 2, "#c9bf9f");
      }
      for (let k = 0; k < 6; k++) {
        const sx = x + Math.floor(mr() * (S - 6));
        const sy = y + 8 + Math.floor(mr() * (S - 16));
        rect(B, sx, sy, 5, 1, pal.water[1]);
        px(B, sx + 1, sy - 1, pal.water[1]);
        rect(L, sx, sy, 5, 1, "rgba(255,220,150,.4)");
      }
    }
  }

  // ---------- 3. 街区 ----------
  for (const b of city.blocks) {
    const x = b.x0 * S;
    const y = b.y0 * S;
    const w = (b.x1 - b.x0 + 1) * S;
    const h = (b.y1 - b.y0 + 1) * S;
    if (b.z === "park" || b.z === "river") {
      if (b.z === "river") {
        const py = y + h - 24;
        // 彩砖步道：人字纹 + 两侧路缘
        rect(B, x, py, w, 12, "#b2a789");
        for (let yy = 0; yy < 12; yy += 2) for (let k = (yy / 2) % 2 ? 0 : 3; k < w; k += 6) rect(B, x + k, py + yy, 3, 1, "#a3987b");
        rect(B, x, py - 1, w, 1, "#d6ccad");
        rect(B, x, py + 12, w, 1, "#8f8569");
        // 江边栏杆：横杆 + 立柱
        rect(B, x, y + h - 6, w, 1, "#e2ddd1");
        rect(B, x, y + h - 3, w, 1, "#c9c4b8");
        for (let k = x + 2; k < x + w; k += 8) rect(B, k, y + h - 7, 2, 6, "#8f8a7e");
        for (let k = x + 24; k < x + w - 18; k += 64) bench(k, py - 9);
        for (let k = x + 12; k < x + w; k += 48) lamp(k, py - 3);
        // 花坛
        for (let k = x + 52; k < x + w - 16; k += 64) {
          rect(B, k, py - 10, 12, 7, "#8a7a6a");
          for (let q = 0; q < 14; q++) px(B, k + 1 + Math.floor(mr() * 10), py - 9 + Math.floor(mr() * 5), pick(["#e24b5b", "#f6d55a", "#e88fb0", "#ffffff", pal.tree.mid]));
        }
        for (let ty = y + 16; ty < py - 26; ty += 26) {
          for (let tx = x + 16; tx < x + w - 12; tx += 28) if (mr() < 0.75) tree(tx + Math.floor(mr() * 8), ty + Math.floor(mr() * 6), 12);
        }
      } else {
        if (w > 160) {
          rect(B, x + Math.floor(w / 2) - 6, y, 12, h, "#a59a7c");
          rect(B, x + Math.floor(w / 2) - 6, y, 2, h, "#bfb497");
          rect(B, x + Math.floor(w / 2) + 4, y, 2, h, "#8f8569");
        }
        for (let ty = y + 16; ty < y + h - 16; ty += 26) {
          for (let tx = x + 16; tx < x + w - 12; tx += 28) if (mr() < 0.75) tree(tx + Math.floor(mr() * 8), ty + Math.floor(mr() * 6), 12);
        }
      }
      continue;
    }
    // 人行道：方砖 + 砖缝 + 盲道（黄色，路边一圈）
    rect(B, x, y, w, h, "#8f8b82");
    for (let k = x; k < x + w; k += 8) rect(B, k, y, 1, h, "#827e76");
    for (let k = y; k < y + h; k += 8) rect(B, x, k, w, 1, "#827e76");
    for (let k = 0; k < (w * h) / 40; k++) px(B, x + Math.floor(mr() * w), y + Math.floor(mr() * h), "#9a968d");
    rect(B, x + 4, y + 4, w - 8, 2, "#c9a63c");
    rect(B, x + 4, y + h - 6, w - 8, 2, "#c9a63c");
    // 路缘石 3 像素：外亮中灰内暗
    rect(B, x, y, w, 1, "#c4c0b5");
    rect(B, x, y + h - 1, w, 1, "#c4c0b5");
    rect(B, x, y, 1, h, "#c4c0b5");
    rect(B, x + w - 1, y, 1, h, "#c4c0b5");
    rect(B, x + 1, y + h - 2, w - 2, 1, "#77736b");
    rect(B, x + w - 2, y + 1, 1, h - 2, "#77736b");
    if (b.z === "res") {
      rect(B, x + 8, y + 8, w - 16, h - 16, pal.grass[0]);
      for (let k = 0; k < (w * h) / 4; k++) px(B, x + 8 + Math.floor(mr() * (w - 16)), y + 8 + Math.floor(mr() * (h - 16)), mr() < 0.5 ? pal.grass[1] : pal.grass[2]);
      rect(B, x + 8, y + 8, w - 16, 1, "#6e6a62");
    } else if (b.z === "cbd" || b.z === "hotel" || b.z === "hq") {
      rect(B, x + 8, y + 8, w - 16, h - 16, "#a6a197");
      for (let k = x + 8; k < x + w - 8; k += 16) rect(B, k, y + 8, 1, h - 16, "#99948a");
      for (let k = y + 8; k < y + h - 8; k += 16) rect(B, x + 8, k, w - 16, 1, "#99948a");
      for (let k = x + 16; k < x + w - 16; k += 32) for (let q = y + 16; q < y + h - 16; q += 32) rect(B, k, q, 8, 8, "#b3ada1");
    } else {
      rect(B, x + 8, y + 8, w - 16, h - 16, "#726e67");
      for (let k = 0; k < (w * h) / 10; k++) px(B, x + 8 + Math.floor(mr() * (w - 16)), y + 8 + Math.floor(mr() * (h - 16)), mr() < 0.5 ? "#6a665f" : "#7b776f");
    }
    // 行道树（带树池）+ 路灯
    for (let k = x + 20; k < x + w - 12; k += 48) {
      lamp(k, y + 7);
      lamp(k + 24, y + h - 3);
    }
  }

  // ---------- 4. 路面：沥青颗粒、裂缝补丁、车道线、斑马线、停止线、桥、井盖 ----------
  for (const i of city.roadTiles) {
    const tx = i % MWw;
    const ty = Math.floor(i / MWw);
    const x = tx * S;
    const y = ty * S;
    rect(B, x, y, S, S, ROAD);
    for (let k = 0; k < 70; k++) px(B, x + Math.floor(mr() * S), y + Math.floor(mr() * S), mr() < 0.5 ? ROAD_HI : ROAD_LO);
    if (mr() < 0.12) {
      // 补丁
      const pw = 6 + Math.floor(mr() * 8);
      rect(B, x + Math.floor(mr() * (S - pw)), y + Math.floor(mr() * (S - 6)), pw, 5, "#2b2d34");
    }
    if (mr() < 0.1) {
      // 裂缝
      let cx = x + Math.floor(mr() * S);
      let cy = y + Math.floor(mr() * S);
      for (let k = 0; k < 7; k++) {
        px(B, cx, cy, "#1f2026");
        cx += mr() < 0.5 ? 1 : 0;
        cy += mr() < 0.5 ? 1 : -1;
      }
    }
    if (!isRoad(tx, ty - 1)) rect(B, x, y, S, 2, "#222329");
    if (!isRoad(tx, ty + 1)) rect(B, x, y + S - 2, S, 2, "#222329");
    if (!isRoad(tx - 1, ty)) rect(B, x, y, 2, S, "#222329");
    if (!isRoad(tx + 1, ty)) rect(B, x + S - 2, y, 2, S, "#222329");
    const hR = RR.has(ty);
    const vR = RC.has(tx);
    if (hR && !vR) {
      if (ty === DR0) {
        rect(B, x, y + 26, S, 2, LANE_Y);
        rect(B, x, y + 30, S, 2, LANE_Y);
      } else if (ty === DR1) {
        rect(B, x, y, S, 2, LANE_Y);
        rect(B, x, y + 4, S, 2, LANE_Y);
      } else for (let k = 0; k < S; k++) if ((x + k) % 24 < 12) rect(B, x + k, y + 15, 1, 2, LANE_W);
      const nearX = RC.has(tx - 1) || RC.has(tx + 1);
      if (nearX && !(ty === DR0 || ty === DR1)) {
        for (let k = 4; k < 28; k += 6) rect(B, x + 6, y + k, 20, 3, "#d6d9e0");
        // 停止线
        rect(B, RC.has(tx - 1) ? x + 28 : x + 2, y + 2, 2, 12, "#d6d9e0");
      }
    }
    if (vR && !hR) {
      if (grid[i] === 3) {
        rect(B, x, y, 4, S, "#b9b6ad");
        rect(B, x + S - 4, y, 4, S, "#b9b6ad");
        rect(B, x, y, 1, S, "#dcd8ce");
        rect(B, x + S - 1, y, 1, S, "#8f8b82");
        for (let k = 0; k < S; k += 8) {
          rect(B, x, y + k, 4, 2, "#e1ddd3");
          rect(B, x + S - 4, y + k, 4, 2, "#e1ddd3");
        }
        rect(B, x + 4, y, 2, S, "#22232a");
      }
      if (tx === DC0) {
        rect(B, x + 26, y, 2, S, LANE_Y);
        rect(B, x + 30, y, 2, S, LANE_Y);
      } else if (tx === DC1) {
        rect(B, x, y, 2, S, LANE_Y);
        rect(B, x + 4, y, 2, S, LANE_Y);
      } else for (let k = 0; k < S; k++) if ((y + k) % 24 < 12) rect(B, x + 15, y + k, 2, 1, LANE_W);
      const nearY = RR.has(ty - 1) || RR.has(ty + 1);
      if (nearY && !(tx === DC0 || tx === DC1) && grid[i] !== 3) {
        for (let k = 4; k < 28; k += 6) rect(B, x + k, y + 6, 3, 20, "#d6d9e0");
      }
    }
    if (mr() < 0.05) {
      for (let yy = 0; yy < 8; yy++) for (let xx = 0; xx < 8; xx++) {
        const d = (xx - 3.5) ** 2 + (yy - 3.5) ** 2;
        if (d <= 14) px(B, x + 10 + xx, y + 10 + yy, d > 9 ? "#1e1f24" : (xx + yy) % 2 ? "#3a3c44" : "#2e3037");
      }
    }
  }

  // ---------- 5. 建筑 ----------
  const drawLot = (l: Lot) => {
    const x = l.x0 * S + 12;
    const y = l.y0 * S + 12;
    const w = (l.x1 - l.x0 + 1) * S - 24;
    const h = (l.y1 - l.y0 + 1) * S - 24;
    const z = l.z;
    const frontY = l.up ? y : y + h - 1;
    if (z === "res") {
      if (w <= 104 && mr() < 0.65) {
        const hw = Math.floor((w - 8) / 2);
        for (let k = 0; k < 2; k++) {
          const hx = x + k * (hw + 8);
          const hh = Math.min(h - 24, 48);
          const hy = l.up ? y + 4 : y + h - hh - 4;
          // 院子：白篱笆 + 草坪 + 步道
          for (let q = hx - 2; q < hx + hw + 2; q += 3) {
            rect(B, q, y - 1, 1, 3, "#efe9d8");
            rect(B, q, y + h - 2, 1, 3, "#efe9d8");
          }
          rect(B, hx - 2, y, hw + 4, 1, "#d8d0bc");
          rect(B, hx - 2, y + h - 1, hw + 4, 1, "#d8d0bc");
          house(hx, hy, hw, hh, pick(["#b4553f", "#8a4a3a", "#5d6a86", "#7a5a46", "#9a7a4a", "#4f6f63"]));
          const yardY = l.up ? hy + hh + 4 : y + 4;
          const yardH = h - hh - 12;
          if (yardH >= 16) {
            if (mr() < 0.4 && hw >= 32) pool(hx + 6, yardY + 2, hw - 16, Math.min(12, yardH - 6));
            else {
              tree(hx + 10 + Math.floor(mr() * Math.max(1, hw - 24)), yardY + 6, 9);
              // 秋千 / 晾衣架
              if (mr() < 0.5) {
                rect(B, hx + hw - 14, yardY + 4, 10, 1, "#7a5a3a");
                for (let q = 0; q < 4; q++) rect(B, hx + hw - 13 + q * 2, yardY + 5, 1, 3, pick(["#e24b5b", "#3b7dd8", "#ffffff", "#f2c14e"]));
              }
            }
          }
          rect(B, hx + hw - 12, l.up ? y : hy + hh, 8, l.up ? hy - y : y + h - hy - hh, "#9a968d");
        }
      } else {
        const pH = h >= 88 ? 24 : 0;
        const by = l.up ? y + pH : y;
        const roof = pick(["#8a8fa6", "#9b8273", "#7d8c84", "#a39a86", "#7f86a0", "#9a8f9f"]);
        const r = building(x, by, w, h - pH, 4, roof, undefined, 0.45);
        for (let k = r.x + 6; k < r.x + r.w - 16; k += 20) ac(k, r.y + 4);
        if (r.w > 52) tank(r.x + r.w - 18, r.y + r.h - 18);
        if (r.w > 60 && r.h > 32) solar(r.x + 6, r.y + r.h - 18, Math.min(32, r.w - 32), 14);
        // 楼梯间：小房子 + 门
        const sx = r.x + r.w - 18;
        rect(B, sx + 3, r.y + 7, 12, 10, SHADOW);
        rect(B, sx, r.y + 4, 12, 10, shade(roof, -0.2));
        rect(B, sx, r.y + 4, 12, 2, shade(roof, 0.25));
        rect(B, sx + 4, r.y + 10, 4, 4, "#3a3c44");
        // 管道
        rect(B, r.x + 4, r.y + r.h - 4, Math.min(30, r.w - 8), 2, "#9aa0aa");
        rect(B, r.x + 4, r.y + r.h - 4, Math.min(30, r.w - 8), 1, "#c4c9d2");
        vent(r.x + Math.floor(r.w / 2), r.y + Math.floor(r.h / 2));
        if (pH) parkedRow(x, l.up ? y : y + h - pH, w, pH - 4);
      }
    } else if (z === "food") {
      const aw = pick([["#d9443a", "#f2efe6"], ["#2f8a5b", "#f2efe6"], ["#e08a2a", "#f6e7c8"], ["#2c6aa8", "#f2efe6"]]);
      const by = l.up ? y + 16 : y;
      const r = building(x, by, w, h - 16, 3, pick(["#6e5a4e", "#5d5560", "#7a6450", "#5e6a72"]), undefined, 0.6, "#ffcf8a");
      ac(r.x + 4, r.y + 4);
      if (r.w > 48) ac(r.x + r.w - 16, r.y + 4);
      // 排烟管：圆罩 + 烟迹
      const hx = r.x + Math.floor(r.w / 2) - 3;
      rect(B, hx, r.y + 6, 7, 7, "#9aa0a8");
      rect(B, hx + 1, r.y + 7, 5, 5, "#5a5e68");
      rect(B, hx + 2, r.y + 8, 3, 3, "#2a2c33");
      // 遮阳棚：条纹 + 波浪下沿 + 阴影
      const ay = l.up ? by - 4 : by + h - 16 - 4;
      rect(B, x, ay + 9, w, 2, "rgba(0,0,0,.3)");
      for (let k = 0; k < w; k++) {
        const c = (k >> 3) % 2 ? aw[1] : aw[0];
        rect(B, x + k, ay, 1, 8, c);
        px(B, x + k, ay, shade(c, 0.2));
        if (k % 8 > 1 && k % 8 < 6) px(B, x + k, ay + 8, c);
      }
      rect(L, x, ay, w, 8, shade(aw[0], 0.35));
      // 外摆：遮阳伞（圆 + 伞骨）、椅子
      const ty = l.up ? y + 1 : y + h - 12;
      for (let k = x + 8; k < x + w - 12; k += 24) {
        const uc = pick(["#f2efe6", aw[0], "#f6d55a"]);
        for (let yy = 0; yy < 10; yy++) for (let xx = 0; xx < 10; xx++) {
          const d = (xx - 4.5) ** 2 + (yy - 4.5) ** 2;
          if (d <= 20) px(B, k + xx + 2, ty + yy + 2, "rgba(0,0,0,.25)");
        }
        for (let yy = 0; yy < 10; yy++) for (let xx = 0; xx < 10; xx++) {
          const d = (xx - 4.5) ** 2 + (yy - 4.5) ** 2;
          if (d > 20) continue;
          const seg = Math.floor(((Math.atan2(yy - 4.5, xx - 4.5) + Math.PI) / (Math.PI * 2)) * 8) % 2;
          px(B, k + xx, ty + yy, seg ? uc : shade(uc, -0.15));
        }
        px(B, k + 4, ty + 4, "#5a4a3a");
        rect(B, k - 3, ty + 3, 2, 3, "#6a5a4a");
        rect(B, k + 11, ty + 3, 2, 3, "#6a5a4a");
      }
      glow(G, x + w / 2, frontY, 44, "rgba(255,190,110,A)", 0.34);
    } else if (z === "night") {
      const r = building(x, y, w, h, 4, pick(["#2c2740", "#332a46", "#252338"]), "#1a1628", 0.2, "#c98cff");
      // 灯带
      for (let k = x + 2; k < x + w - 2; k += 2) px(L, k, y + h - 3, k % 4 ? "#c98cff" : "#ff7ad0");
      const colr = pick(["#ff4fa3", "#3fe0ff", "#b35cff", "#ffdf3f"]);
      const word = pick(["KTV", "BAR", "PUB", "LIVE"]);
      const k = r.w >= 70 ? 4 : 3;
      const tw = textKW(word, k);
      const tx = r.x + Math.floor((r.w - tw) / 2);
      const ty = r.y + Math.floor((r.h - 5 * k) / 2);
      rect(B, tx - 4, ty - 4, tw + 8, 5 * k + 8, "#15121f");
      rect(B, tx - 4, ty - 4, tw + 8, 1, "#3a3050");
      signText(B, L, word, tx, ty, colr, k);
      // 屋顶音箱 / 灯架
      rect(B, r.x + 2, r.y + 2, 6, 4, "#1a1626");
      px(L, r.x + 3, r.y + 3, colr);
      glow(G, x + w / 2, y + h / 2, 60, hexAT(colr), 0.4);
      glow(G, x + w / 2, frontY, 36, hexAT(colr), 0.25);
    } else if (z === "snack") {
      const n = Math.max(2, Math.floor(w / 36));
      const sw = Math.floor((w - (n - 1) * 4) / n);
      for (let k = 0; k < n; k++) {
        const sx = x + k * (sw + 4);
        const tarp = pick([["#2c6aa8", "#e7e3da"], ["#c43a32", "#efe7d6"], ["#2f8a5b", "#efe7d6"], ["#d08a2a", "#f3e6c9"]]);
        rect(B, sx + 4, y + 8, sw, h - 16, SHADOW);
        for (let q = 0; q < sw; q++) {
          const c = (q >> 3) % 2 ? tarp[1] : tarp[0];
          rect(B, sx + q, y + 4, 1, h - 20, c);
          px(B, sx + q, y + 4 + Math.floor((h - 20) / 2), shade(c, 0.25)); // 篷布中缝
        }
        rect(B, sx, y + 4, sw, 2, shade(tarp[0], 0.3));
        rect(B, sx, y + h - 18, sw, 3, shade(tarp[0], -0.35));
        rect(L, sx, y + h - 15, sw, 5, "#ffb36b");
        for (let q = sx + 3; q < sx + sw - 3; q += 8) {
          // 灯笼：红球 + 黄穗
          rect(B, q, y + h - 15, 4, 4, "#e2332a");
          rect(B, q + 1, y + h - 15, 2, 1, "#ff7a6a");
          px(B, q + 1, y + h - 11, "#f2c14e");
          rect(L, q, y + h - 15, 4, 4, "#ff8a6a");
        }
      }
      for (let k = x + 4; k < x + w - 12; k += 20) {
        rect(B, k + 1, y + h - 7, 12, 4, "rgba(0,0,0,.25)");
        rect(B, k, y + h - 8, 12, 4, "#d8d2c4");
        rect(B, k, y + h - 8, 12, 1, "#ece6d8");
        px(B, k + 4, y + h - 7, "#e04a3c");
        px(B, k + 8, y + h - 7, "#f2c14e");
        rect(B, k - 3, y + h - 7, 2, 2, "#3b7dd8");
        rect(B, k + 13, y + h - 7, 2, 2, "#3b7dd8");
      }
      glow(G, x + w / 2, y + h / 2, 52, "rgba(255,150,80,A)", 0.38);
    } else if (z === "cbd") {
      const pod = building(x, y, w, h, 3, "#6b7383", "#3c4250", 0.5, "#bfe6ff");
      const tx = pod.x + 6;
      const ty = pod.y + 6;
      const tw = pod.w - 12;
      const th = pod.h - 12;
      rect(B, tx + 28, ty + 28, tw, th, SHADOW);
      rect(B, tx, ty, tw, th, "#2f5f8c");
      for (let k = tx + 2; k < tx + tw - 2; k += 6) rect(B, k, ty, 1, th, "#4282b8");
      for (let k = ty + 5; k < ty + th; k += 6) rect(B, tx, k, tw, 1, "#264a70");
      // 反光斜带（两道，一宽一窄）
      for (const [off, wd] of [[0.25, 6], [0.55, 3]] as const) {
        const d0 = Math.floor((tw + th) * off);
        for (let yy = 0; yy < th; yy++) for (let q = 0; q < wd; q++) {
          const xx = d0 + q - yy;
          if (xx >= 0 && xx < tw) px(B, tx + xx, ty + yy, "rgba(190,225,255,.16)");
        }
      }
      rect(B, tx, ty, tw, 2, "#8fc0e8");
      rect(B, tx, ty, 2, th, "#6fa3d0");
      rect(B, tx + tw - 2, ty, 2, th, "#1d3a58");
      rect(B, tx, ty + th - 2, tw, 2, "#1d3a58");
      for (let wy = ty + 2; wy < ty + th - 3; wy += 6) {
        for (let wx = tx + 3; wx < tx + tw - 4; wx += 6) if (mr() < 0.45) rect(L, wx, wy, 3, 3, mr() < 0.15 ? "#ffe3a8" : "#bfe6ff");
      }
      if (tw >= 48 && th >= 40) {
        const R = 13;
        const hx = tx + Math.floor(tw / 2);
        const hy = ty + Math.floor(th / 2);
        for (let yy = -R; yy <= R; yy++) for (let xx = -R; xx <= R; xx++) {
          const d = xx * xx + yy * yy;
          if (d > R * R) continue;
          px(B, hx + xx, hy + yy, d > (R - 2) * (R - 2) ? "#e8c34a" : "#3a3f4a");
        }
        textK(B, "H", hx - 5, hy - 7, "#e8c34a", 3);
        for (const [ax, ay] of [[hx - R, hy], [hx + R, hy], [hx, hy - R], [hx, hy + R]]) {
          rect(B, ax - 1, ay - 1, 2, 2, "#ff4a4a");
          rect(L, ax - 1, ay - 1, 2, 2, "#ff6a6a");
          glow(G, ax, ay, 8, "rgba(255,80,80,A)", 0.5);
        }
      }
    } else if (z === "hotel") {
      const r = building(x, y, w, h, 6, "#cfc3d9", "#8f82a2", 0.55);
      const pw = Math.max(16, Math.floor(r.w * 0.45));
      const ph = Math.max(12, Math.floor(r.h * 0.35));
      const px0 = r.x + r.w - pw - 6;
      const py0 = l.up ? r.y + r.h - ph - 6 : r.y + 6;
      pool(px0, py0, pw, ph);
      for (let k = px0; k < px0 + pw - 4; k += 10) {
        const ly = l.up ? py0 - 11 : py0 + ph + 4;
        rect(B, k + 1, ly + 1, 6, 7, "rgba(0,0,0,.25)");
        rect(B, k, ly, 6, 7, "#f2efe6");
        rect(B, k, ly, 6, 2, "#dcd6c8");
        rect(B, k + 1, ly + 3, 4, 3, pick(["#3b7dd8", "#e24b5b", "#2fb39a"])); // 浴巾
      }
      ac(r.x + 4, l.up ? r.y + r.h - 12 : r.y + 4);
      const word = w >= 88 ? "HOTEL" : "H";
      const k = 3;
      const tw = textKW(word, k);
      const tx = x + Math.floor((w - tw) / 2);
      const ty = l.up ? r.y + 2 : r.y + r.h - 20;
      rect(B, tx - 4, ty - 4, tw + 8, 5 * k + 8, "#2a2234");
      signText(B, L, word, tx, ty, "#ffcf4a", k);
      glow(G, x + w / 2, ty + 8, 52, "rgba(255,207,74,A)", 0.32);
    } else if (z === "hq") {
      const pH = h >= 88 ? 24 : 0;
      const by = l.up ? y + pH : y;
      const r = building(x, by, w, h - pH, 5, "#3a3f5a", "#1c1f30", 0.6);
      // 鹰标：琥珀色方牌 + 展翅的鹰
      rect(B, r.x + 5, r.y + 5, 22, 18, "#ffb02e");
      rect(B, r.x + 5, r.y + 5, 22, 2, "#ffd27a");
      const EAGLE = ["....1....1....", "11..11..11..11", ".111111111111.", "...11111111...", ".....1111.....", "......11......"];
      EAGLE.forEach((row, j) => {
        for (let i = 0; i < row.length; i++) if (row[i] === "1") px(B, r.x + 9 + i, r.y + 9 + j * 2, "#6a3e00"), px(B, r.x + 9 + i, r.y + 10 + j * 2, "#6a3e00");
      });
      rect(L, r.x + 5, r.y + 5, 22, 18, "#ffd27a");
      const tw = textKW("24H", 3);
      signText(B, L, "24H", r.x + r.w - tw - 4, r.y + 4, "#ffb02e", 3);
      glow(G, r.x + r.w / 2, r.y + r.h / 2, 60, "rgba(255,176,46,A)", 0.45);
      if (pH) parkedRow(x, l.up ? y : y + h - pH, w, pH - 4);
    }
  };
  for (const l of city.lots) drawLot(l);

  // ---------- 6. 停车楼 ----------
  const pk = city.lots.find((l) => l.x0 === 0 + world.M && l.y0 === 13 + world.M);
  if (pk) {
    const x = pk.x0 * S + 12;
    const y = pk.y0 * S + 12;
    const w = (pk.x1 - pk.x0 + 1) * S - 24;
    const h = (pk.y1 - pk.y0 + 1) * S - 24;
    L.clearRect(x - 4, y - 4, w + 8, h + 8);
    G.clearRect(x - 16, y - 16, w + 32, h + 32);
    rect(B, x + 8, y + 8, w, h, SHADOW);
    rect(B, x - 3, y - 3, w + 6, h + 6, "#4b4e57");
    rect(B, x - 3, y - 3, w + 6, 1, "#6a6d76");
    rect(B, x, y, w, h, "#7b7e87");
    for (let k = 0; k < (w * h) / 14; k++) px(B, x + Math.floor(mr() * w), y + Math.floor(mr() * h), mr() < 0.5 ? "#73767f" : "#83868f");
    const gx = pk.ex * S + 16;
    for (let k = x + 50; k + 18 <= x + w; k += 20) {
      rect(B, k, y + 3, 2, 36, "#e6e7ea");
      if (mr() < 0.65) drawCar4(B, k + 11, y + 21, 0, -1, pick(CAR_COLS));
    }
    for (let k = x + 46; k < x + w - 26; k += 18) {
      rect(B, k, y + 48, 2, 2, "#e0b33a");
      rect(B, k + 2, y + 50, 3, 2, "#e0b33a");
      rect(B, k, y + 52, 2, 2, "#e0b33a");
    }
    rect(B, x + w - 20, y + 42, 20, 18, "#3a3c43");
    for (let k = 0; k < 20; k += 2) rect(B, x + w - 20 + k, y + 42, 2, 2, (k / 2) % 2 ? "#1d1f26" : "#e0b33a");
    for (let k = 4; k < 18; k += 4) rect(B, x + w - 18, y + 42 + k, 16, 1, "#2e3036");
    const fy = y + h - 28;
    rect(B, x, fy, w, 4, "#a3a6ae");
    rect(B, x, fy, w, 1, "#c4c7cf");
    rect(B, x, fy + 4, w, 8, "#1c1d22");
    for (let k = x + 4; k < x + w - 10; k += 14) {
      const c = pick(CAR_COLS);
      rect(B, k, fy + 5, 10, 5, c);
      rect(B, k + 1, fy + 5, 8, 2, shade(c, 0.2));
      rect(B, k, fy + 9, 2, 1, "#ff4a4a");
      rect(B, k + 8, fy + 9, 2, 1, "#ff4a4a");
      rect(L, k, fy + 9, 2, 1, "#ff6a6a");
      rect(L, k + 8, fy + 9, 2, 1, "#ff6a6a");
    }
    rect(B, x, fy + 12, w, 4, "#a3a6ae");
    rect(B, x, fy + 16, w, 12, "#5b5e68");
    for (let k = x + 2; k < x + w - 2; k += 6) rect(B, k, fy + 20, 3, 4, "#4c4f58");
    rect(B, gx - 16, fy + 16, 32, 12, "#17181d");
    rect(L, gx - 16, fy + 16, 32, 2, "#3a3d4a");
    rect(B, gx + 20, fy + 16, 12, 10, "#d9d4c7");
    rect(B, gx + 20, fy + 16, 12, 2, "#2a6fb0");
    rect(B, gx + 23, fy + 19, 6, 4, "#7fc2ff");
    rect(L, gx + 23, fy + 19, 6, 4, "#cfe9ff");
    if (opts.preview) {
      for (let k = 0; k < 28; k++) rect(B, gx - 16 + k, y + h + 4, 1, 2, k % 8 < 4 ? "#e23b3b" : "#ffffff");
    }
    rect(B, gx - 18, y + h + 2, 3, 6, "#2a2c33");
    const BIG_P = ["11110", "11011", "11011", "11110", "11000", "11000", "11000"];
    const sx = x + 4;
    const sy = y + 18;
    rect(B, sx - 2, sy - 2, 40, 58, "#1b2a44");
    rect(B, sx, sy, 36, 32, "#2a6fb0");
    rect(B, sx, sy, 36, 2, "#5a9ad8");
    rect(B, sx, sy + 32, 36, 22, "#101218");
    for (const tgt of [B, L]) {
      tgt.fillStyle = "#ffffff";
      BIG_P.forEach((row, j) => {
        for (let i = 0; i < 5; i++) if (row[i] === "1") tgt.fillRect(sx + 8 + i * 4, sy + 2 + j * 4, 4, 4);
      });
    }
    if (opts.preview) signText(B, L, "52", sx + 7, sy + 36, "#5dff8a", 3);
    glow(G, sx + 18, sy + 16, 40, "rgba(90,170,255,A)", 0.45);
  }

  // ---------- 7. 一点人气（静态摆拍，只在预览里画；游戏里是动态层的车流和江边的人） ----------
  if (!opts.preview) return { base: baseC, lit: litC, glowC };
  const roadsH = [...RR].filter((r) => r !== DR0 && r !== DR1);
  const dblColSet = new Set([DC0 - world.M, DC1 - world.M]);
  for (let k = 0; k < 40; k++) {
    if (mr() < 0.5) {
      const ty = pick(roadsH);
      const tx = Math.floor(mr() * MWw);
      if (RC.has(tx)) continue;
      const east = mr() < 0.5;
      drawCar4(B, tx * S + 16, ty * S + (east ? 23 : 9), east ? 1 : -1, 0, pick(CAR_COLS));
    } else {
      const tx = pick(ROAD_C.filter((c) => !dblColSet.has(c)).map((c) => c + world.M));
      const ty = Math.floor(mr() * MHw);
      if (RR.has(ty) || RIVER.includes(ty)) continue;
      const south = mr() < 0.5;
      drawCar4(B, tx * S + (south ? 9 : 23), ty * S + 16, 0, south ? 1 : -1, pick(CAR_COLS));
    }
  }
  const skin = ["#f1c9a5", "#e0ac84", "#c98e65", "#f5d6b8"];
  const hair = ["#1d1a18", "#3a2a20", "#5a3a22", "#2b2b30", "#8a5a2e", "#d8c08a"];
  const shirt = ["#e24b5b", "#3b7dd8", "#f2c14e", "#ffffff", "#7a4fc9", "#2fb39a", "#ff8fb1", "#e8823a", "#1f2a44"];
  const pants = ["#24324f", "#2a2a2e", "#5a4a3a", "#3c4c6c"];
  const P = (kid = false) => ({ hair: pick(hair), skin: pick(skin), shirt: pick(shirt), pants: pick(pants), kid, step: Math.floor(mr() * 2) });
  for (const b of city.blocks.filter((bb) => bb.z === "river")) {
    const x = b.x0 * S;
    const y = b.y0 * S;
    const w = (b.x1 - b.x0 + 1) * S;
    const h = (b.y1 - b.y0 + 1) * S;
    const py = y + h - 24;
    for (let k = x + 10; k < x + w - 14; k += 18 + Math.floor(mr() * 22)) {
      const foot = py + 4 + Math.floor(mr() * 6);
      const roll = mr();
      const grp = roll < 0.4 ? [P(), P()] : roll < 0.65 ? [P(), P(), P(true)] : roll < 0.8 ? [P()] : [P()];
      grp.forEach((p, q) => drawPerson4(B, k + q * 8, foot, p));
      if (grp.length === 2) {
        // 牵手 + 偶尔小爱心
        px(B, k + 6, foot - 6, grp[0].skin);
        px(B, k + 7, foot - 6, grp[1].skin);
        if (mr() < 0.5) {
          const hx = k + 4;
          const hy = foot - 24;
          for (const [dx, dy] of [[1, 0], [2, 0], [4, 0], [5, 0], [0, 1], [1, 1], [2, 1], [3, 1], [4, 1], [5, 1], [6, 1], [1, 2], [2, 2], [3, 2], [4, 2], [5, 2], [2, 3], [3, 3], [4, 3], [3, 4]]) px(B, hx + dx, hy + dy, "#ff5a8a");
          px(B, hx + 1, hy + 1, "#ffb0c8");
        }
      }
      if (roll >= 0.8 && roll < 0.9) {
        // 遛狗
        const dx0 = k + 14;
        rect(B, dx0, foot - 4, 6, 3, "#c8913f");
        rect(B, dx0 + 5, foot - 6, 3, 3, "#c8913f");
        px(B, dx0 + 7, foot - 6, "#1a1a1e");
        px(B, dx0, foot - 1, "#5a3a22");
        px(B, dx0 + 5, foot - 1, "#5a3a22");
        for (let q = 0; q < 8; q++) px(B, k + 6 + q, foot - 7 + Math.floor(q / 3), "#8a7a6a");
      }
    }
    // 长椅上坐着的人、草地野餐
    for (let k = x + 24; k < x + w - 18; k += 64) {
      if (mr() < 0.6) {
        for (let q = 0; q < 2; q++) {
          const p = P();
          const sx = k + 2 + q * 7;
          rect(B, sx + 1, py - 18, 4, 2, p.hair);
          rect(B, sx + 1, py - 16, 4, 2, p.skin);
          rect(B, sx, py - 14, 6, 5, p.shirt);
          rect(B, sx, py - 9, 6, 2, p.pants);
        }
      }
    }
    for (let k = x + 40; k < x + w - 40; k += 96) {
      if (mr() < 0.6) {
        const by = py - 40;
        const cloth = pick(["#e24b5b", "#3b7dd8", "#f2c14e", "#2fb39a"]);
        rect(B, k + 1, by + 1, 22, 12, "rgba(0,0,0,.2)");
        rect(B, k, by, 22, 12, cloth);
        for (let q = 0; q < 22; q += 4) rect(B, k + q, by, 2, 12, "#ffffff");
        for (let q = 0; q < 12; q += 4) rect(B, k, by + q, 22, 2, "#ffffff");
        rect(B, k + 8, by + 4, 6, 4, "#c8913f");
        rect(B, k + 9, by + 3, 4, 1, "#8a5d38");
        drawPerson4(B, k - 6, by + 10, P());
        drawPerson4(B, k + 22, by + 10, P());
        drawPerson4(B, k + 6, by + 15, P(true));
      }
    }
  }

  return { base: baseC, lit: litC, glowC };
}
