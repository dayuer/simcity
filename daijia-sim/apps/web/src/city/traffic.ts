// 交通规则包：地图上的车怎么走才算守规矩，以及一个能把违规逐条找出来的检查器。
//
// 规则（靠右行驶，和国内一致）：
//  1. 只走路面格子，不开进街区。
//  2. 靠右：横路上东行走下半幅、西行走上半幅；竖路上南行走左半幅（西）、北行走右半幅（东）。
//     双向四车道（20/21 行、14/15 列）两幅分开：20 行只能西行、21 行只能东行，14 列只能南行、15 列只能北行。
//  3. 只在路口转弯 / 换向：横向移动必须在横路的行上，竖向移动必须在竖路的列上，
//     所以不能在路段中间横穿双黄线、不能变到对向车道。
//  4. 不掉头；双向四车道开到城边可以换到对向那一幅开回来（城边调头，见 isEdgeTurnaround）。
//  5. 车身（8×3）始终在自己的车道里：不压中线、不压双黄线、不出路缘。
//  6. 路口有红绿灯：红灯 / 黄灯停在停车线前（斑马线外一格的正中，车头正好压线），已过线的车开过去。
//  7. 跟车：前面一格有同方向的车就在本格正中等，不追尾。
//
// 地图格子下标 i = y * MW + x；1 格 = TS(8) 像素。

import { doublePairs, MH, MW, ROAD_C, ROAD_R, TS } from "./city";

/** 车身尺寸（像素）：沿行驶方向 8，横向 3。 */
export const CAR_LEN = 8;
export const CAR_WID = 3;

// 双向四车道（每次现算：ROAD_R / ROAD_C 在加载城市时会被 sim 的 city_json 改写）
const doubleRows = () => doublePairs(ROAD_R); // 前一行西行，后一行东行
const doubleCols = () => doublePairs(ROAD_C); // 前一列南行，后一列北行

/** 这一行的横向车流只允许哪个方向（-1 西 / +1 东 / 0 双向）。 */
export function rowDir(y: number): -1 | 0 | 1 {
  for (const [n, s] of doubleRows()) {
    if (y === n) return -1;
    if (y === s) return 1;
  }
  return 0;
}
/** 这一列的竖向车流只允许哪个方向（+1 南 / -1 北 / 0 双向）。 */
export function colDir(x: number): -1 | 0 | 1 {
  for (const [w, e] of doubleCols()) {
    if (x === w) return 1;
    if (x === e) return -1;
  }
  return 0;
}

const isRoadRow = (y: number) => ROAD_R.includes(y);
const isRoadCol = (x: number) => ROAD_C.includes(x);

/**
 * 城边调头：双向四车道开到城市边上，可以换到对向那一幅开回来（等于开出城调个头再进来）。
 * 东边 21→20（东行变西行）、西边 20→21；上边 15→14（北行变南行）、下边 14→15。
 * 只在城边允许，路段中间照样不许横穿双黄线。没有它，四车道上「主干道外侧」那一段从城里开不进去。
 */
export function isEdgeTurnaround(a: number, b: number): boolean {
  const ax = a % MW;
  const ay = Math.floor(a / MW);
  const bx = b % MW;
  const by = Math.floor(b / MW);
  for (const [n, s2] of doubleRows()) {
    if (ax === bx && ax === MW - 1 && ay === s2 && by === n) return true;
    if (ax === bx && ax === 0 && ay === n && by === s2) return true;
  }
  for (const [w, e] of doubleCols()) {
    if (ay === by && ay === 0 && ax === e && bx === w) return true;
    if (ay === by && ay === MH - 1 && ax === w && bx === e) return true;
  }
  return false;
}

export type Violation =
  | "离开路面"
  | "不相邻"
  | "逆行"
  | "路段中间横穿或变道"
  | "掉头";

/** 从 a 走到相邻格 b 合不合规（不含掉头判断）。合规返回 null。 */
export function stepViolation(roads: Set<number>, a: number, b: number): Violation | null {
  if (!roads.has(a) || !roads.has(b)) return "离开路面";
  const ax = a % MW;
  const ay = Math.floor(a / MW);
  const bx = b % MW;
  const by = Math.floor(b / MW);
  const dx = bx - ax;
  const dy = by - ay;
  if (Math.abs(dx) + Math.abs(dy) !== 1) return "不相邻";
  if (isEdgeTurnaround(a, b)) return null;
  if (dy === 0) {
    if (!isRoadRow(ay)) return "路段中间横穿或变道";
    const need = rowDir(ay);
    if (need !== 0 && need !== dx) return "逆行";
  } else {
    if (!isRoadCol(ax)) return "路段中间横穿或变道";
    const need = colDir(ax);
    if (need !== 0 && need !== dy) return "逆行";
  }
  return null;
}

/** 检查一整条路线，返回所有违规（第几步、什么问题）。 */
export function checkRoute(roads: Set<number>, path: number[]): { at: number; v: Violation }[] {
  const out: { at: number; v: Violation }[] = [];
  for (let k = 0; k + 1 < path.length; k++) {
    const v = stepViolation(roads, path[k], path[k + 1]);
    if (v) out.push({ at: k, v });
    if (k >= 1 && path[k + 1] === path[k - 1]) out.push({ at: k, v: "掉头" });
  }
  return out;
}

function neighbors(i: number): number[] {
  const x = i % MW;
  const y = Math.floor(i / MW);
  const out: number[] = [];
  if (x + 1 < MW) out.push(i + 1);
  if (x > 0) out.push(i - 1);
  if (y + 1 < MH) out.push(i + MW);
  if (y > 0) out.push(i - MW);
  return out;
}

/**
 * 合规寻路（BFS）：每一步都过 stepViolation，第一步不能和来时的方向相反（不掉头）。
 * heading 是进入起点时的移动量（比如东行 = +1），没有就传 0。找不到返回 null。
 */
export function legalRoute(roads: Set<number>, from: number, to: number, heading = 0): number[] | null {
  if (from === to) return [from];
  // 第一步不能和来时方向相反（不掉头）；之后的 BFS 最短路天然不会掉头
  const prev = new Map<number, number>();
  const q: [number, number][] = [[from, heading]];
  const seenTile = new Set<number>([from]);
  for (let qi = 0; qi < q.length; qi++) {
    const [cur, h] = q[qi];
    for (const nb of neighbors(cur)) {
      const d = nb - cur;
      if (h !== 0 && d === -h) continue;
      if (stepViolation(roads, cur, nb)) continue;
      if (seenTile.has(nb)) continue;
      seenTile.add(nb);
      prev.set(nb, cur);
      if (nb === to) {
        const path = [to];
        let p = cur;
        while (p !== from) {
          path.push(p);
          p = prev.get(p)!;
        }
        path.push(from);
        return path.reverse();
      }
      q.push([nb, d]);
    }
  }
  return null;
}

/** 城市四边能开进来的路口格子（第一步朝城里开是合规的），以及开进来的方向。 */
export function edgeEntries(roads: Set<number>): { tile: number; heading: number }[] {
  const out: { tile: number; heading: number }[] = [];
  for (const t of roads) {
    const x = t % MW;
    const y = Math.floor(t / MW);
    const cands: [boolean, number][] = [
      [x === 0, 1],
      [x === MW - 1, -1],
      [y === 0, MW],
      [y === MH - 1, -MW],
    ];
    for (const [onEdge, h] of cands) {
      if (onEdge && roads.has(t + h) && !stepViolation(roads, t, t + h)) out.push({ tile: t, heading: h });
    }
  }
  return out;
}
/** 城市四边能开出去的格子（从城里那一格开到它是合规的）。 */
export function edgeExits(roads: Set<number>): number[] {
  const out: number[] = [];
  for (const t of roads) {
    const x = t % MW;
    const y = Math.floor(t / MW);
    const inward = [x === 0 ? t + 1 : -1, x === MW - 1 ? t - 1 : -1, y === 0 ? t + MW : -1, y === MH - 1 ? t - MW : -1];
    if (inward.some((p) => p >= 0 && roads.has(p) && !stepViolation(roads, p, t))) out.push(t);
  }
  return out;
}

/**
 * 车在路线上的像素中心：沿着当前这一步插值，再横向偏到自己车道的中心。
 * 车道中心离格子中线 2 像素：8 像素的路面，中线在第 4 像素，车宽 3，正好落在 1–3 或 5–7。
 * 走在双向四车道错的那一幅上（只有剧本模拟里的车会这样）时，画到对的那一幅上去。
 */
export function lanePos(path: number[], seg: number, frac: number): { x: number; y: number; dx: number; dy: number } {
  const i = path[seg];
  const j = path[Math.min(seg + 1, path.length - 1)];
  const ix = i % MW;
  const iy = Math.floor(i / MW);
  const dx = (j % MW) - ix;
  const dy = Math.floor(j / MW) - iy;
  let x = (ix + dx * frac) * TS + 4;
  let y = (iy + dy * frac) * TS + 4;
  if (dx !== 0) {
    y += dx > 0 ? 2 : -2;
    const need = rowDir(iy);
    if (need !== 0 && need !== dx) y += dx > 0 ? TS : -TS;
  } else if (dy !== 0) {
    x += dy > 0 ? -2 : 2;
    const need = colDir(ix);
    if (need !== 0 && need !== dy) x += dy > 0 ? -TS : TS;
  }
  return { x, y, dx, dy };
}

/**
 * 车身矩形（像素，整数）：横着 8×3，竖着 3×8。
 * 和 drawCar 的取整方式一致：左上角 = round(中心 - 尺寸/2)。
 */
export function carRect(x: number, y: number, dx: number, dy: number): { x0: number; y0: number; w: number; h: number } {
  const hor = dx !== 0 || dy === 0;
  const w = hor ? CAR_LEN : CAR_WID;
  const h = hor ? CAR_WID : CAR_LEN;
  return { x0: Math.round(x - w / 2), y0: Math.round(y - h / 2), w, h };
}

/**
 * 车身压没压线（只看直行路段：路口里转弯本来就要跨过去）。
 * 横路：中线在格子第 4 行；双向四车道的双黄线在两幅中间（20 行的第 7 行、21 行的第 0 行）。
 * 车身必须完全落在自己那半幅里：东行 5–7 行、西行 0–3 行（竖路同理）。
 */
export function laneLineViolation(x: number, y: number, dx: number, dy: number): string | null {
  const r = carRect(x, y, dx, dy);
  if (dx !== 0 && dy === 0) {
    const ty = Math.floor((r.y0 + 1) / TS);
    const top = r.y0 - ty * TS;
    const bot = top + r.h - 1;
    const dbl = rowDir(ty) !== 0;
    // 单车道路：东行 5–7，西行 0–3；双向四车道整幅一个方向，只要不压到双黄线那一行
    const ok = dbl
      ? rowDir(ty) === 1 ? top >= 1 && bot <= 7 : top >= 0 && bot <= 6
      : dx > 0 ? top >= 5 && bot <= 7 : top >= 0 && bot <= 3;
    return ok ? null : `横路 ${ty} 行车身 ${top}–${bot} 压线`;
  }
  if (dy !== 0 && dx === 0) {
    const tx = Math.floor((r.x0 + 1) / TS);
    const left = r.x0 - tx * TS;
    const right = left + r.w - 1;
    const dbl = colDir(tx) !== 0;
    const ok = dbl
      ? colDir(tx) === 1 ? left >= 0 && right <= 6 : left >= 1 && right <= 7
      : dy > 0 ? left >= 0 && right <= 3 : left >= 5 && right <= 7;
    return ok ? null : `竖路 ${tx} 列车身 ${left}–${right} 压线`;
  }
  return null;
}

// ---- 红绿灯 ----

export type Light = "g" | "y" | "r";
/** 一个周期（游戏分钟）：东西绿 → 东西黄 → 全红 → 南北绿 → 南北黄 → 全红。 */
export const SIG_GREEN = 1.6;
export const SIG_YELLOW = 0.35;
export const SIG_CLEAR = 0.3;
export const SIG_CYCLE = 2 * (SIG_GREEN + SIG_CLEAR);

/** 某个路口在 clock（游戏分钟）时东西向、南北向各是什么灯。off 是 0–1 的相位错开。 */
export function signalAt(clock: number, off: number): { ew: Light; ns: Light } {
  const ph = (((clock / SIG_CYCLE + off) % 1) + 1) % 1 * SIG_CYCLE;
  const G = SIG_GREEN;
  if (ph < G) return { ew: ph > G - SIG_YELLOW ? "y" : "g", ns: "r" };
  if (ph < G + SIG_CLEAR) return { ew: "r", ns: "r" };
  if (ph < 2 * G + SIG_CLEAR) return { ew: "r", ns: ph - G - SIG_CLEAR > G - SIG_YELLOW ? "y" : "g" };
  return { ew: "r", ns: "r" };
}

/** 路口：四面都是路面的格子，相邻的（双车道交叉的 2×2）算一个路口。返回 格子 → 路口编号。 */
export function intersections(roads: Set<number>): { byTile: Map<number, number>; list: number[][] } {
  const isX = (i: number) => isRoadRow(Math.floor(i / MW)) && isRoadCol(i % MW) && roads.has(i);
  const byTile = new Map<number, number>();
  const list: number[][] = [];
  for (const t of roads) {
    if (!isX(t) || byTile.has(t)) continue;
    const g = [t];
    byTile.set(t, list.length);
    for (let k = 0; k < g.length; k++) {
      for (const nb of neighbors(g[k])) {
        if (isX(nb) && !byTile.has(nb)) {
          byTile.set(nb, list.length);
          g.push(nb);
        }
      }
    }
    list.push(g);
  }
  return { byTile, list };
}

export interface Agent { path: number[]; seg: number; frac: number }

/**
 * 按规则往前开 dist 格：
 * - 停车线：再下一格是路口、下一格是斑马线（不是路口）时，灯不是绿的就停在本格正中（frac 0）；
 * - 跟车：下一格有同方向的车，停在本格正中；
 * 返回是否开到了路线终点。
 */
export function advance(
  a: Agent,
  dist: number,
  opts: {
    lightFor: (xid: number, horiz: boolean) => Light;
    xOf: (tile: number) => number | undefined;
    blocked: (a: Agent, nextTile: number, dir: number) => boolean;
    /** 不堵路口：从路口外一格要开进路口 xid 时问一次，false 就在本格正中等（见 boxClear）。 */
    canEnterBox?: (a: Agent, xid: number) => boolean;
  },
): boolean {
  while (dist > 0 && a.seg < a.path.length - 1) {
    const cur = a.path[a.seg];
    const nxt = a.path[a.seg + 1];
    const dir = nxt - cur;
    const horiz = Math.abs(dir) === 1;
    let limit = 1;
    const after = a.path[a.seg + 2];
    const xid = after !== undefined ? opts.xOf(after) : undefined;
    if (xid !== undefined && opts.xOf(nxt) === undefined && opts.xOf(cur) !== xid && a.frac <= 0.02) {
      if (opts.lightFor(xid, horiz) !== "g") limit = 0;
    }
    const nxid = opts.xOf(nxt);
    if (limit > 0 && nxid !== undefined && opts.xOf(cur) === undefined && a.frac <= 0.02 && opts.canEnterBox && !opts.canEnterBox(a, nxid)) limit = 0;
    if (opts.blocked(a, nxt, dir)) limit = 0;
    if (a.frac >= limit) break;
    const rem = limit - a.frac;
    if (limit === 1 && dist >= rem) {
      dist -= rem;
      a.seg++;
      a.frac = 0;
    } else {
      a.frac = Math.min(limit, a.frac + dist);
      dist = 0;
    }
  }
  return a.seg >= a.path.length - 1;
}

/** 车的分布：按所在格（path[seg]）和要去的格（path[seg+1]）各分一组，让行判断用。 */
export interface Occupancy {
  at: Map<number, Agent[]>;
  to: Map<number, Agent[]>;
}
export function occupancy<A extends Agent>(cars: A[]): Occupancy {
  const at = new Map<number, Agent[]>();
  const to = new Map<number, Agent[]>();
  const push = (m: Map<number, Agent[]>, k: number | undefined, c: Agent) => {
    if (k === undefined) return;
    const arr = m.get(k);
    if (arr) arr.push(c);
    else m.set(k, [c]);
  };
  for (const c of cars) {
    push(at, c.path[c.seg], c);
    push(to, c.path[c.seg + 1], c);
  }
  return { at, to };
}

/** 车推进后（seg 变了）把它在 occ 里挪到新位置，同一帧后面的车看到的是最新的位置。 */
export function moveInOcc(occ: Occupancy, a: Agent, prevAt: number | undefined, prevTo: number | undefined): void {
  const at = a.path[a.seg];
  const to = a.path[a.seg + 1];
  const mv = (m: Map<number, Agent[]>, from: number | undefined, dest: number | undefined) => {
    if (from === dest) return;
    if (from !== undefined) {
      const arr = m.get(from);
      const i = arr ? arr.indexOf(a) : -1;
      if (arr && i >= 0) arr.splice(i, 1);
    }
    if (dest !== undefined) {
      const arr = m.get(dest);
      if (arr) arr.push(a);
      else m.set(dest, [a]);
    }
  };
  mv(occ.at, prevAt, at);
  mv(occ.to, prevTo, to);
}

/** 一辆车穿过格子 tile 时用到的车道（进来的方向 + 出去的方向；同一方向的车道在格子里只有一条）。 */
function lanesIn(path: number[], k: number): Set<number> {
  const t = path[k];
  const din = k > 0 ? t - path[k - 1] : undefined;
  const dout = k + 1 < path.length ? path[k + 1] - t : undefined;
  return new Set([din ?? dout!, dout ?? din!]);
}
/**
 * 两组车道在同一格里会不会撞：同一条车道会；一横一竖（在路口里交叉，比如左转穿过对向直行）也会；
 * 只有正好相反的两条（东/西、南/北，各走各的半幅）互不相干。
 */
const overlaps = (a: Set<number>, b: Set<number>) =>
  [...a].some((x) => [...b].some((y) => x === y || (Math.abs(x) === 1) !== (Math.abs(y) === 1)));

/**
 * 让行：一条车道的一格同一时间只给一辆车。
 * - 我要进的那一格里，有车占着会和我撞的车道（同向排队、转弯拐进我的车道、路口里横穿），车尾还没离开这一格 → 等；
 * - 还有别的车也要进这一格、车道会撞、而且离得更近 → 让它先走（左转自然让对向直行）；一样近时来向格子编号小的先走。
 * 对向车道、互不相干的车道不让，所以双向路上迎面的车不会互相卡住；
 * 只让「真正在前面 / 更近」的车，所以不会两辆车互相等。
 */
export function blockedAhead(a: Agent, nxt: number, _dir: number, occ: Occupancy, inBox?: (tile: number) => boolean): boolean {
  const mine = lanesIn(a.path, a.seg + 1);
  for (const o of occ.at.get(nxt) ?? []) {
    // 它还在这一格里（车尾没离开），会撞的车道就不能进
    if (o !== a && overlaps(mine, lanesIn(o.path, o.seg))) return true;
  }
  const from = a.path[a.seg];
  for (const o of occ.to.get(nxt) ?? []) {
    if (o === a) continue;
    if (!overlaps(mine, lanesIn(o.path, o.seg + 1))) continue;
    const theirs = o.path[o.seg];
    // 已经在路口里的车先走（要把路口腾出来）；路口外的车等它
    if (inBox) {
      const meIn = inBox(from);
      const themIn = inBox(theirs);
      if (meIn && !themIn) continue;
      if (themIn && !meIn) return true;
    }
    if (o.frac > a.frac || (o.frac === a.frac && theirs < from)) return true;
  }
  return false;
}

/** 入口空不空：入口格和它往里的下一格都没有车，才能放新车进来（不然会叠在一起）。 */
export function entryFree(tile: number, heading: number, occ: Occupancy): boolean {
  return !occ.at.get(tile)?.length && !occ.at.get(tile + heading)?.length && !occ.to.get(tile)?.length;
}

/** 一辆车这次穿过路口 box 用到的格子（从 path[from] 起连续在路口里的那段）、出路口后的第一格、是否转弯。 */
function boxRun(path: number[], from: number, box: Set<number>): { tiles: number[]; exit: number | undefined; turns: boolean } {
  const tiles: number[] = [];
  let k = from;
  while (k < path.length && box.has(path[k])) tiles.push(path[k++]);
  const exit = path[k];
  const din = from > 0 ? path[from] - path[from - 1] : undefined;
  const dout = exit !== undefined && k > 0 ? exit - path[k - 1] : undefined;
  return { tiles, exit, turns: din !== undefined && dout !== undefined && din !== dout };
}

/**
 * 不堵路口（防死锁）：车在路口外一格、要开进路口之前问一次。
 * - 出路口后的第一格要有空位（没有会撞车道的车占着），否则不进，免得停在路口中间挡住横向的车；
 * - 自己要转弯，或者路口里有车要转弯：路口里（含已经压进去的）有别的车就不进。
 *   双车道交叉的 2×2 路口里，两辆对向左转的车各占一格、又都要进对方那格，会互相卡死；
 * - 两辆车同时在路口外等、至少一辆要转弯：来向格子编号小的先走，另一辆等，不会一起进去。
 * 都是直行的车照常进，同一格的先后由 blockedAhead 管。
 */
export function boxClear(a: Agent, boxTiles: number[], occ: Occupancy): boolean {
  const box = new Set(boxTiles);
  const mine = boxRun(a.path, a.seg + 1, box);
  if (mine.exit !== undefined) {
    const lanes = lanesIn(a.path, a.seg + 1 + mine.tiles.length);
    for (const o of occ.at.get(mine.exit) ?? []) {
      if (o !== a && overlaps(lanes, lanesIn(o.path, o.seg))) return false;
    }
  }
  const from = a.path[a.seg];
  const seen = new Set<Agent>();
  for (const t of boxTiles) {
    for (const o of [...(occ.at.get(t) ?? []), ...(occ.to.get(t) ?? [])]) {
      if (o === a || seen.has(o)) continue;
      seen.add(o);
      const inside = box.has(o.path[o.seg]);
      const theirs = boxRun(o.path, inside ? o.seg : o.seg + 1, box);
      if (!mine.turns && !theirs.turns) continue;
      if (inside) return false;
      // 都还在路口外：和 blockedAhead 用同一个先后（开得更进去的先走，一样时来向格子编号小的先走），两边不会互相等
      if (o.frac > a.frac || (o.frac === a.frac && o.path[o.seg] < from)) return false;
    }
  }
  return true;
}
