import { getPlatform } from "../platform";
// 郊区层：城市本体（见 art/city 的 MW×MH）之外的纯装饰地块。
// 屏幕比城市宽（平板、桌面）时用它把左右/上下补满，地图等比显示不拉伸。
// 城里的路接着往外延伸，路之间是住宅小区和绿地；不参与模拟，剧本里的车不会开进来。

import { mulberry32, rect, px, shade, type Ctx2D } from "../gfx/pixel";
import { MH, MW, RIVER, ROAD_C, ROAD_R, TS } from "./city";


/** 城外每隔多少格再出一条路（和城里街区差不多大）。 */
const PERIOD = 10;

const GRASS: Record<string, string[]> = {
  spring: ["#4a7a3a", "#58904a", "#3f6a33"],
  summer: ["#3d6a34", "#467a3b", "#355e2e"],
  autumn: ["#6f7438", "#7f8040", "#5f6430"],
  winter: ["#c9d3dd", "#dbe3ec", "#b6c1cd"],
};
const WATER: Record<string, [string, string]> = {
  spring: ["#245683", "#3a73a8"], summer: ["#1f4a76", "#2b5f92"],
  autumn: ["#22476b", "#33608a"], winter: ["#46698e", "#9cbcdc"],
};
const ROOFS = ["#b4553f", "#8a4a3a", "#5d6a86", "#3f6f73", "#9a7a4a", "#6d5a7a"];
const TREE_C: Record<string, [string, string]> = {
  spring: ["#4f9a45", "#f2a7c3"], summer: ["#3f8a3a", "#6cb556"],
  autumn: ["#d08a2c", "#f0b54a"], winter: ["#dfe7ef", "#ffffff"],
};

/** 城外的竖路列：城里的 4/14/15/25 继续往上下延伸；左右按 PERIOD 往外加。 */
function isRoadCol(tx: number): boolean {
  if (tx >= 0 && tx < MW) return ROAD_C.includes(tx);
  if (tx < 0) return (ROAD_C[0] - tx) % PERIOD === 0;
  return (tx - ROAD_C[ROAD_C.length - 1]) % PERIOD === 0;
}
/** 城外的横路行：城里的各条横路往左右延伸；上下按 PERIOD 往外加。 */
function isRoadRow(ty: number): boolean {
  if (ty >= 0 && ty < MH) return ROAD_R.includes(ty);
  if (ty < 0) return (ROAD_R[0] - ty) % PERIOD === 0;
  return (ty - ROAD_R[ROAD_R.length - 1]) % PERIOD === 0;
}

function hash(tx: number, ty: number): number {
  let h = (tx * 374761393 + ty * 668265263) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

export interface OutskirtsRect {
  /** 覆盖的格子范围 [tx0, tx1) × [ty0, ty1)，可以是负数或超出城市。 */
  tx0: number; ty0: number; tx1: number; ty1: number;
}

/** 画一块郊区（像素坐标原点是格子 (tx0, ty0)）；城市本体所在的格子留空（上面盖着城市画布）。 */
export function buildOutskirts(r: OutskirtsRect, season: string): HTMLCanvasElement {
  const wT = r.tx1 - r.tx0;
  const hT = r.ty1 - r.ty0;
  const cv = getPlatform().createCanvas();
  cv.width = Math.max(1, wT * TS);
  cv.height = Math.max(1, hT * TS);
  const c = cv.getContext("2d") as Ctx2D;
  c.imageSmoothingEnabled = false;
  const grass = GRASS[season] ?? GRASS.summer;
  const [w1, w2] = WATER[season] ?? WATER.summer;
  const [tg, tG] = TREE_C[season] ?? TREE_C.summer;
  const mr = mulberry32(777);

  const inCity = (tx: number, ty: number) => tx >= 0 && tx < MW && ty >= 0 && ty < MH;

  for (let ty = r.ty0; ty < r.ty1; ty++) {
    for (let tx = r.tx0; tx < r.tx1; tx++) {
      if (inCity(tx, ty)) continue;
      const x = (tx - r.tx0) * TS;
      const y = (ty - r.ty0) * TS;
      const row = isRoadRow(ty);
      const colR = isRoadCol(tx);
      const river = RIVER.includes(ty) && (tx < 0 || tx >= MW);

      // 地面
      rect(c, x, y, TS, TS, grass[0]);
      for (let k = 0; k < 6; k++) px(c, x + Math.floor(mr() * 8), y + Math.floor(mr() * 8), grass[k % 2 ? 1 : 2]);

      if (river && !colR) {
        rect(c, x, y, TS, TS, w1);
        if (ty === RIVER[0]) rect(c, x, y, TS, 1, "#8f8564");
        if (ty === RIVER[1]) rect(c, x, y + 7, TS, 1, "#8f8564");
        rect(c, x + Math.floor(mr() * 5), y + 2 + Math.floor(mr() * 4), 2, 1, w2);
        continue;
      }
      if (row || colR || river) {
        // 路面（桥面在河上）
        rect(c, x, y, TS, TS, river ? "#4a4c56" : "#33353e");
        if (row && !colR) {
          if (!isRoadRow(ty - 1)) rect(c, x, y, TS, 1, "#25262d");
          if (!isRoadRow(ty + 1)) rect(c, x, y + 7, TS, 1, "#25262d");
          if (ty === 20) rect(c, x, y + 7, TS, 1, "#caa443");
          else if (ty === 21) rect(c, x, y, TS, 1, "#caa443");
          else for (let k = 0; k < 8; k++) if ((x + k) % 6 < 3) px(c, x + k, y + 4, "#9da1ad");
        } else if (colR && !row) {
          if (!isRoadCol(tx - 1)) rect(c, x, y, 1, TS, "#25262d");
          if (!isRoadCol(tx + 1)) rect(c, x + 7, y, 1, TS, "#25262d");
          if (tx === 14) rect(c, x + 7, y, 1, TS, "#caa443");
          else if (tx === 15) rect(c, x, y, 1, TS, "#caa443");
          else for (let k = 0; k < 8; k++) if ((y + k) % 6 < 3) px(c, x + 4, y + k, "#9da1ad");
        }
        continue;
      }

      // 路边一圈人行道
      const nearRoad = isRoadRow(ty - 1) || isRoadRow(ty + 1) || isRoadCol(tx - 1) || isRoadCol(tx + 1);
      const v = hash(tx, ty);
      if (nearRoad) {
        rect(c, x, y, TS, TS, "#8c887f");
        if (isRoadRow(ty - 1)) rect(c, x, y, TS, 1, "#a8a499");
        if (isRoadRow(ty + 1)) rect(c, x, y + 7, TS, 1, "#a8a499");
        if (isRoadCol(tx - 1)) rect(c, x, y, 1, TS, "#a8a499");
        if (isRoadCol(tx + 1)) rect(c, x + 7, y, 1, TS, "#a8a499");
        if (v < 0.18) {
          // 行道树
          rect(c, x + 2, y + 2, 4, 4, tg);
          px(c, x + 3, y + 3, tG);
        }
        continue;
      }
      if (v < 0.55) {
        // 小楼：俯视的坡屋顶 + 投影
        const roof = ROOFS[Math.floor(hash(tx + 101, ty - 7) * ROOFS.length)];
        rect(c, x + 2, y + 2, 6, 6, "rgba(0,0,0,.28)");
        rect(c, x + 1, y + 1, 6, 6, shade(roof, -0.3));
        rect(c, x + 1, y + 1, 6, 3, roof);
        rect(c, x + 1, y + 4, 6, 3, shade(roof, -0.18));
        rect(c, x + 1, y + 1, 6, 1, shade(roof, 0.25));
      } else if (v < 0.8) {
        rect(c, x + 1, y + 6, 6, 2, "rgba(0,0,0,.25)");
        rect(c, x + 1, y + 1, 6, 5, tg);
        rect(c, x + 2, y + 1, 3, 2, tG);
        px(c, x + 4, y + 6, "#6b4a2e");
      }
    }
  }
  return cv;
}
