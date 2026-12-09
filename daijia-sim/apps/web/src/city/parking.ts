// 地图上的停车楼（纯画面，不影响 sim）：东方小区那块地画成多层停车楼，楼顶是停车层，
// 门口有道闸、岗亭和「P 余位」招牌。周边来消费的车沿路网开过来、进楼；楼里的车出来后
// 按交通规则开去店门口，或者开出城（路上那段由 frame.ts 的车流负责，这里只管楼和进出闸那几步）。
//
// 地块坐标来自 sim 的 city_json（lots 里 x0=0、y0=13 的那块，出入口朝下）。找不到就不画。

import type { Lot } from "./city";
import { TS } from "./city";
import { glow, px, rect, type Ctx2D } from "../gfx/pixel";

/** 画成停车场的地块（左上角格子）。 */
export const PARKING_LOT_AT = { x0: 0, y0: 13 };

export function findParkingLot(lots: Lot[]): Lot | undefined {
  return lots.find((l) => l.x0 === PARKING_LOT_AT.x0 && l.y0 === PARKING_LOT_AT.y0);
}

export interface Stall {
  /** 停好时车身中心。 */
  x: number;
  y: number;
  /** 车头朝向：-1 朝上 / 1 朝下。 */
  face: -1 | 1;
}

export interface ParkingGeo {
  x: number;
  y: number;
  w: number;
  h: number;
  /** 道闸那一格的中心 x、闸杆所在的 y（地块边上）。 */
  gx: number;
  gateY: number;
  /** 场内通道中心线的 y。 */
  aisleY: number;
  /** 进场走的车道 / 出场走的车道（路上那一行的 y），往哪边开出画面。 */
  inLaneY: number;
  outLaneY: number;
  stalls: Stall[];
  /** 朝外（离开地块）的方向：出入口在下面是 1，在上面是 -1。 */
  out: 1 | -1;
}

/** 停车场的几何：和 city.ts 的 drawLot 用同一个内框（四周留 3 像素人行道）。 */
export function parkingGeo(l: Lot): ParkingGeo {
  const x = l.x0 * TS + 3;
  const y = l.y0 * TS + 3;
  const w = (l.x1 - l.x0 + 1) * TS - 6;
  const h = (l.y1 - l.y0 + 1) * TS - 6;
  const out: 1 | -1 = l.up ? -1 : 1;
  // 本地纵坐标 v（0 在远离出入口那一边）换成画布 y
  const Y = (v: number) => (out === 1 ? y + v : y + h - 1 - v);
  const gx = l.ex * TS + 4;
  const stalls: Stall[] = [];
  const pitch = 5;
  for (let k = x + 2; k + 3 <= x + w - 1; k += pitch) {
    const cx = k + 1.5;
    // 楼顶停车层只有远端一排（车头朝里）；左边竖着挂 P 招牌，那一列空出来
    if (cx < x + 11) continue;
    stalls.push({ x: cx, y: Y(5.5), face: out === 1 ? -1 : 1 });
  }
  const roadY0 = l.ey * TS;
  return {
    x, y, w, h, gx,
    gateY: Y(h - 1),
    aisleY: Y(Math.floor(h / 2)),
    // 横路靠右行：出入口在下面（路在地块下方）时，进场从路的上半幅（西行）拐进来，出场拐到下半幅（东行）
    inLaneY: roadY0 + (out === 1 ? 2.5 : 5.5),
    outLaneY: roadY0 + (out === 1 ? 5.5 : 2.5),
    stalls,
    out,
  };
}

/** P 招牌的位置：楼左侧竖着挂，9×12（上半蓝底 P，下半黑底余位数）。 */
export function signBox(g: ParkingGeo): { x: number; y: number; w: number; h: number } {
  return { x: g.x + 1, y: g.out === 1 ? g.y + 6 : g.y + g.h - 18, w: 9, h: 12 };
}

/** 楼正面（靠出入口那边）占几行：两层楼板 + 一层露出来的停车层 + 底层入口。 */
export const FACADE_ROWS = 7;

/** 停车楼一共几个车位（楼顶那层画出来，楼里的看不见，只记数）。 */
export const GARAGE_CAP = 99;

/** 画静态底：楼体、楼顶停车层的车位线与坡道箭头、楼梯间、门面（入口、岗亭、P 招牌底板）、四角灯。 */
export function drawGarageBase(B: Ctx2D, L: Ctx2D, G: Ctx2D, g: ParkingGeo): void {
  L.clearRect(g.x - 1, g.y - 1, g.w + 2, g.h + 2);
  G.clearRect(g.x - 4, g.y - 4, g.w + 8, g.h + 8);
  // 楼的投影（右下各 2 像素）
  rect(B, g.x + 2, g.y + 2, g.w, g.h, "rgba(0,0,0,.35)");
  rect(B, g.x - 1, g.y - 1, g.w + 2, g.h + 2, "#4b4e57"); // 女儿墙
  rect(B, g.x, g.y, g.w, g.h, "#7b7e87"); // 楼顶停车层（水泥）
  for (let i = 0; i < 24; i++) px(B, g.x + ((i * 37) % g.w), g.y + ((i * 23) % g.h), "#73767f");
  for (const s of g.stalls) {
    const y0 = Math.round(s.y - 4.5);
    rect(B, Math.round(s.x - 2.5), y0, 1, 9, "#e6e7ea");
    rect(B, Math.round(s.x + 2.5), y0, 1, 9, "#e6e7ea");
  }
  // 通道：黄色箭头（往坡道那边）
  for (let k = g.x + 3; k < g.x + g.w - 6; k += 6) {
    px(B, k, Math.round(g.aisleY) - 1, "#e0b33a");
    px(B, k + 1, Math.round(g.aisleY), "#e0b33a");
    px(B, k, Math.round(g.aisleY) + 1, "#e0b33a");
  }
  // 坡道口（右端，深色斜坡 + 黄黑警示）
  const rx = g.x + g.w - 5;
  rect(B, rx, Math.round(g.aisleY) - 2, 5, 5, "#3a3c43");
  for (let k = 0; k < 5; k++) px(B, rx + k, Math.round(g.aisleY) - 2, k % 2 ? "#1d1f26" : "#e0b33a");
  // 楼正面（靠出入口那边，从上往下）：楼板 / 露出来的一层停车层（里面停着车）/ 楼板 / 底层墙和入口
  const R = (v: number) => (g.out === 1 ? g.y + g.h - FACADE_ROWS + v : g.y + FACADE_ROWS - 1 - v);
  rect(B, g.x, R(0), g.w, 1, "#a3a6ae");
  rect(B, g.x, R(1), g.w, 2, "#1c1d22");
  for (let k = g.x + 2; k < g.x + g.w - 2; k += 4) {
    // 里面停着的车：车身一像素 + 尾灯
    const col = ["#e9ecf2", "#9b2a2a", "#2a4f8f", "#b8bec9", "#e0b33a"][((k * 7) >> 2) % 5];
    px(B, k, R(1), col);
    px(B, k + 1, R(1), col);
    px(B, k, R(2), "#ff4a4a");
    px(L, k, R(2), "#ff6a6a");
  }
  rect(B, g.x, R(3), g.w, 1, "#a3a6ae");
  rect(B, g.x, R(4), g.w, 3, "#5b5e68");
  for (let k = g.x + 1; k < g.x + g.w - 1; k += 3) px(B, k, R(5), "#4c4f58");
  // 入口（黑洞洞的门洞，里面有灯）
  rect(B, g.gx - 4, Math.min(R(4), R(6)), 8, 3, "#17181d");
  rect(L, g.gx - 4, Math.min(R(4), R(6)), 8, 1, "#3a3d4a");
  // 岗亭（入口右边）
  const bx = g.gx + 5;
  rect(B, bx, Math.min(R(4), R(6)), 3, 3, "#d9d4c7");
  px(B, bx + 1, R(5), "#7fc2ff");
  px(L, bx + 1, R(5), "#cfe9ff");
  // P 招牌底板（入口左边，上面 P、下面余位数；字在动态层画，晚上也亮）
  const sg = signBox(g);
  rect(B, sg.x - 1, sg.y - 1, sg.w + 2, sg.h + 2, "#1b2a44");
  rect(B, sg.x, sg.y, sg.w, 6, "#2a6fb0");
  rect(B, sg.x, sg.y + 6, sg.w, sg.h - 6, "#101218");
  glow(G, sg.x + sg.w / 2, sg.y + 3, 10, "rgba(90,170,255,A)", 0.45);
  // 招牌柱子
  rect(B, sg.x + 4, sg.y + sg.h + 1, 1, 2, "#2a2c33");
  // 四角灯
  for (const [lx, ly] of [[g.x + 1, g.y + 1], [g.x + g.w - 2, g.y + 1], [g.x + g.w - 2, R(0) - g.out]] as const) {
    px(B, lx, ly, "#fff1c0");
    px(L, lx, ly, "#fff6d8");
    glow(G, lx + 0.5, ly + 0.5, 10, "rgba(255,214,140,A)", 0.3);
  }
}

