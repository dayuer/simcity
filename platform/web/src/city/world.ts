// 地图「世界」：城市本体（sim 的 city_json）四周再往外扩 M 格，扩出来的部分按城市的规矩续上：
// 城里的横路、竖路一直往外延伸，江接着往两边流（遇竖路是桥），城边被截断的半块街区补成完整街区，
// 更外面每隔 9 行 / 10 列再有一条路。扩出来的街区是住宅（江边那一带是江边花园，最上最下是公园）。
// 只用来画图（city4x）；车流、地块这些规则仍然只在城市本体里。
//
// 世界坐标 = 城市坐标 + M（格）。

import type { Block, CityData, Lot } from "./city";
import { doublePairs, MH, MW, RIVER, ROAD_C, ROAD_R } from "./city";
import { mulberry32 } from "../gfx/pixel";

export interface World {
  /** 城市生成种子。 */
  seed?: number;
  /** 外扩了几格。 */
  M: number;
  mw: number;
  mh: number;
  /** 0 空地 / 1 路 / 2 水 / 3 桥（下标 = 世界 y × mw + 世界 x）。 */
  grid: number[];
  blocks: Block[];
  lots: Lot[];
  roadTiles: number[];
  roadRows: Set<number>;
  roadCols: Set<number>;
  river: number[];
  /** 双向四车道的两行 / 两列（世界坐标）。 */
  dblRows: [number, number];
  dblCols: [number, number];
}

/** 城市往外的路：上下每 9 行一条、左右每 10 列一条（城市坐标，可以是负数）。 */
function outerLines(first: number, last: number, size: number, M: number, step: number): number[] {
  const out: number[] = [];
  for (let v = first - step; v >= -M; v -= step) out.push(v);
  for (let v = last + step; v <= size - 1 + M; v += step) out.push(v);
  return out;
}

export function buildWorld(city: CityData, M: number): World {
  const mw = MW + 2 * M;
  const mh = MH + 2 * M;
  const rows = [...ROAD_R, ...outerLines(ROAD_R[0], ROAD_R[ROAD_R.length - 1], MH, M, 9)].sort((a, b) => a - b);
  const cols = [...ROAD_C, ...outerLines(ROAD_C[0], ROAD_C[ROAD_C.length - 1], MW, M, 10)].sort((a, b) => a - b);
  const inCity = (x: number, y: number) => x >= 0 && y >= 0 && x < MW && y < MH;

  const grid = new Array<number>(mw * mh).fill(0);
  for (let Y = 0; Y < mh; Y++) {
    for (let X = 0; X < mw; X++) {
      const x = X - M;
      const y = Y - M;
      if (inCity(x, y)) {
        grid[Y * mw + X] = city.grid[y * MW + x];
        continue;
      }
      const road = rows.includes(y) || cols.includes(x);
      const riv = RIVER.includes(y);
      grid[Y * mw + X] = road ? (riv ? 3 : 1) : riv ? 2 : 0;
    }
  }

  // 街区：相邻两条路之间（江把江两岸分开）。和城市边相交的半块街区补成完整的一块（用城市那块的分区）。
  const bandsOf = (lines: number[], lo: number, hi: number, cut: number[] = []) => {
    const stops = [...lines, ...cut].sort((a, b) => a - b);
    const bands: [number, number][] = [];
    let start = lo;
    for (const s of stops) {
      if (s < lo || s > hi) continue;
      if (s - 1 >= start) bands.push([start, s - 1]);
      start = s + 1;
    }
    if (hi >= start) bands.push([start, hi]);
    return bands;
  };
  const rowBands = bandsOf(rows, -M, MH - 1 + M, RIVER);
  const colBands = bandsOf(cols, -M, MW - 1 + M);
  const cityBlockAt = (x: number, y: number) => city.blocks.find((b) => x >= b.x0 && x <= b.x1 && y >= b.y0 && y <= b.y1);

  const blocks: Block[] = [];
  const lots: Lot[] = city.lots.map((l) => ({ ...l, x0: l.x0 + M, x1: l.x1 + M, y0: l.y0 + M, y1: l.y1 + M, ex: l.ex + M, ey: l.ey + M, ent: (l.ey + M) * mw + (l.ex + M) }));
  const mr = mulberry32(777);
  for (const [y0, y1] of rowBands) {
    for (const [x0, x1] of colBands) {
      // 整块都在城里：用城市原来的街区
      const fully = x0 >= 0 && y0 >= 0 && x1 < MW && y1 < MH;
      if (fully) {
        const cb = cityBlockAt(x0, y0);
        if (cb) blocks.push({ ...cb, x0: cb.x0 + M, x1: cb.x1 + M, y0: cb.y0 + M, y1: cb.y1 + M });
        continue;
      }
      // 和城市相交的半块：分区跟城里那半块；完全在城外：按所在的横带取江边花园 / 公园，其余住宅
      const ix = Math.min(Math.max(x0, 0), MW - 1);
      const iy = Math.min(Math.max(y0, 0), MH - 1);
      const touches = x1 >= 0 && y1 >= 0 && x0 < MW && y0 < MH;
      const ref = cityBlockAt(touches ? Math.max(x0, 0) : ix, touches ? Math.max(y0, 0) : iy);
      let z = ref?.z ?? "res";
      if (!touches) {
        // 城外：同一横带里城市边上那块是江边花园 / 公园就跟着，否则住宅
        if (y0 > MH - 1 || y1 < 0) z = "park";
        else if (z !== "river" && z !== "park") z = "res";
      } else if (z !== "river" && z !== "park") {
        z = "res";
      }
      blocks.push({ x0: x0 + M, x1: x1 + M, y0: y0 + M, y1: y1 + M, z });
      if (z !== "res") continue;
      // 城外那部分切地块（城里那部分已经有 sim 的地块）
      const bh = y1 - y0 + 1;
      const halves: [number, number, boolean][] = bh >= 6
        ? [[y0, y0 + Math.floor(bh / 2) - 1, true], [y0 + Math.floor(bh / 2), y1, false]]
        : [[y0, y1, y0 - 1 >= -M && rows.includes(y0 - 1)]];
      for (const [ly0, ly1, up] of halves) {
        let x = x0;
        while (x <= x1) {
          let w = 3 + Math.floor(mr() * 3);
          if (x1 - x + 1 < w + 3) w = x1 - x + 1;
          const lx1 = Math.min(x1, x + w - 1);
          const outside = lx1 < 0 || x > MW - 1 || ly1 < 0 || ly0 > MH - 1;
          if (outside) {
            const ex = Math.floor((x + lx1) / 2);
            const ey = up ? ly0 - 1 : ly1 + 1;
            lots.push({
              x0: x + M, x1: lx1 + M, y0: ly0 + M, y1: ly1 + M, z: "res", ex: ex + M, ey: ey + M,
              ent: (ey + M) * mw + (ex + M), up, name: "",
            });
          }
          x = lx1 + 1;
        }
      }
    }
  }

  // 双向四车道取城市里的第一对（没有就退回路线的头两条，只影响车道线样式）。竖路现在没有双车道（中山大桥是单格），
  // 没有就用 -1：城里没有这一列，车道线和出车位置都不会误判。
  const DBL_R = doublePairs(ROAD_R)[0] ?? [ROAD_R[0], ROAD_R[1]];
  const DBL_C = doublePairs(ROAD_C)[0] ?? [-1, -1];
  const roadTiles: number[] = [];
  for (let i = 0; i < grid.length; i++) if (grid[i] === 1 || grid[i] === 3) roadTiles.push(i);
  return {
    seed: city.seed,
    M, mw, mh, grid, blocks, lots, roadTiles,
    roadRows: new Set(rows.map((r) => r + M)),
    roadCols: new Set(cols.map((c) => c + M)),
    river: RIVER.map((r) => r + M),
    dblRows: [DBL_R[0] + M, DBL_R[1] + M],
    dblCols: [DBL_C[0] + M, DBL_C[1] + M],
  };
}
