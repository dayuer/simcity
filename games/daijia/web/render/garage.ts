// 停车楼的动态部分：楼里停了几辆、进出闸那几步、楼顶按占用率摆车、P 招牌余位数。
// 和 parking.ts 分开放：city.ts 只用得到静态底图，不能经由这里绕回 traffic.ts（循环引用）。

import { FONT, rect, type Ctx2D } from "../../../../platform/web/src/gfx/pixel";
import { drawCarHD, quarter } from "../../../../platform/web/src/city/sprites4x";
import { GARAGE_CAP, type ParkingGeo } from "../../../../platform/web/src/city/parking";
import { lanePos } from "../../../../platform/web/src/city/traffic";

interface Anim {
  /** in：从路上开进门洞；out：从门洞开出来停到路上那一格的起点，等着并进车流。 */
  kind: "in" | "out";
  pts: { x: number; y: number }[];
  seg: number;
  t: number;
  col: string;
  /** out：出来以后要走的路线（路网格子）。 */
  path?: number[];
}

const COLS = ["#e9ecf2", "#1d1f26", "#b8bec9", "#9b2a2a", "#2a4f8f", "#3a5d4a", "#e0b33a", "#c86b2a"];
/** 进出闸那几步的车速（像素 / 游戏分钟）。 */
const SPEED = 14;

/**
 * 停车楼：记楼里停了几辆车，管进出闸那几步的动画，楼顶按占用率摆车。
 * 路上那段（从城边开来、开去店里 / 出城）是 frame.ts 车流里的普通车，守同样的交通规则。
 */
export class Garage {
  count: number;
  anims: Anim[] = [];
  /** 楼顶每个车位的车颜色（按占用率决定画几辆）。 */
  private roofCols: string[];
  private releaseIn: number;

  constructor(
    readonly g: ParkingGeo,
    private rand: () => number = Math.random,
    readonly cap = GARAGE_CAP,
  ) {
    this.count = Math.round(cap * (0.45 + rand() * 0.25));
    this.roofCols = g.stalls.map(() => COLS[Math.floor(rand() * COLS.length)]);
    this.releaseIn = rand() * 1.5;
  }

  get free(): number {
    return this.cap - this.count;
  }

  /** 还要不要从城边叫车来停：快满了就不叫。 */
  wantsArrival(inbound: number): boolean {
    return this.count + inbound < this.cap * 0.9;
  }

  /** 一辆车开到门口那一格（from 是它在路上的位置）：开进门洞，进去了 count+1。 */
  admit(col: string, from: { x: number; y: number }): void {
    const g = this.g;
    const inside = g.out === 1 ? g.y + g.h - 4 : g.y + 3;
    this.anims.push({ kind: "in", col, seg: 0, t: 0, pts: [from, { x: g.gx, y: from.y }, { x: g.gx, y: inside }] });
  }

  /**
   * 推进 dt 游戏分钟。plan：给出楼里一辆车出来以后要走的路线（第一格是门口那格路）；给不出就先不放。
   * 返回已经开到路上、可以并进车流的车。
   */
  update(dt: number, speedK: number, plan: () => number[] | null): { col: string; path: number[] }[] {
    const ready: { col: string; path: number[] }[] = [];
    if (dt <= 0) return ready;
    for (const a of this.anims) {
      let dist = SPEED * speedK * dt;
      while (dist > 0 && a.seg < a.pts.length - 1) {
        const p = a.pts[a.seg];
        const q = a.pts[a.seg + 1];
        const len = Math.hypot(q.x - p.x, q.y - p.y) || 1;
        const left = (1 - a.t) * len;
        if (dist >= left) {
          dist -= left;
          a.seg++;
          a.t = 0;
        } else {
          a.t += dist / len;
          dist = 0;
        }
      }
    }
    this.anims = this.anims.filter((a) => {
      if (a.seg < a.pts.length - 1) return true;
      if (a.kind === "in") {
        this.count = Math.min(this.cap, this.count + 1);
        return false;
      }
      ready.push({ col: a.col, path: a.path! });
      return true; // 等 frame 把它并进车流后再删（见 handedOff）
    });
    // 放车出来：同一时间门口只出一辆
    this.releaseIn -= dt;
    const outBusy = this.anims.some((a) => a.kind === "out");
    if (!outBusy && this.releaseIn <= 0 && this.count > this.cap * 0.25) {
      const path = plan();
      if (path && path.length >= 2) {
        const g = this.g;
        const end = lanePos(path, 0, 0);
        const inside = g.out === 1 ? g.y + g.h - 4 : g.y + 3;
        this.count--;
        this.anims.push({
          kind: "out",
          col: COLS[Math.floor(this.rand() * COLS.length)],
          seg: 0,
          t: 0,
          path,
          pts: [{ x: g.gx, y: inside }, { x: g.gx, y: end.y }, { x: end.x, y: end.y }],
        });
      }
      // 楼里少于四成时放得慢一些，让进出大致持平
      this.releaseIn = this.count < this.cap * 0.4 ? 4 + this.rand() * 4 : 1.5 + this.rand() * 2.5;
    }
    return ready;
  }

  /** frame 已经把这辆出场的车并进车流了。 */
  handedOff(path: number[]): void {
    this.anims = this.anims.filter((a) => a.path !== path);
  }

  private pose(a: Anim): { x: number; y: number; dx: number; dy: number; alpha: number } {
    const i = Math.min(a.seg, a.pts.length - 2);
    const p = a.pts[i];
    const q = a.pts[i + 1];
    const t = a.seg >= a.pts.length - 1 ? 1 : a.t;
    const x = p.x + (q.x - p.x) * t;
    const y = p.y + (q.y - p.y) * t;
    let dx = Math.sign(q.x - p.x);
    let dy = Math.sign(q.y - p.y);
    if (a.kind === "out" && a.seg >= a.pts.length - 1 && a.path) {
      const lp = lanePos(a.path, 0, 0);
      dx = lp.dx;
      dy = lp.dy;
    }
    // 进门洞最后一段淡出、出门洞第一段淡入
    let alpha = 1;
    if (a.kind === "in" && i === a.pts.length - 2) alpha = 1 - t;
    if (a.kind === "out" && i === 0) alpha = t;
    return { x, y, dx, dy, alpha };
  }

  /** 道闸抬没抬：有车在门口。 */
  gateOpen(): boolean {
    const g = this.g;
    return this.anims.some((a) => {
      const p = this.pose(a);
      return Math.abs(p.x - g.gx) < 4 && Math.abs(p.y - g.gateY) < 7;
    });
  }

  /** 画楼顶停着的车、进出闸的车和道闸。返回进出闸的车（夜里画车灯用）。 */
  draw(c: Ctx2D, _now: number): { x: number; y: number; dx: number; dy: number }[] {
    const g = this.g;
    // 楼顶停着的车画在 4 倍底图里了；这里画道闸和进出闸的车（4 倍像素坐标）
    const gx4 = g.gx * 4;
    const barY = g.out === 1 ? (g.y + g.h) * 4 + 4 : g.y * 4 - 6;
    const open = this.gateOpen();
    quarter(c, () => {
      if (open) {
        for (let k = 0; k < 16; k++) rect(c, gx4 - 16, barY - g.out * k, 2, 1, k % 8 < 4 ? "#e23b3b" : "#ffffff");
      } else {
        for (let k = 0; k < 28; k++) rect(c, gx4 - 16 + k, barY, 1, 2, k % 8 < 4 ? "#e23b3b" : "#ffffff");
      }
    });
    const lit: { x: number; y: number; dx: number; dy: number }[] = [];
    for (const a of this.anims) {
      const p = this.pose(a);
      c.globalAlpha = p.alpha;
      drawCarHD(c, p.x, p.y, p.dx, p.dy, a.col);
      c.globalAlpha = 1;
      if (p.alpha > 0.5) lit.push(p);
    }
    return lit;
  }

  /** 余位数：画在夜幕之上，晚上也看得清（4 倍底图里的 P 招牌下半块黑底上）。 */
  drawSign(c: Ctx2D): void {
    const g = this.g;
    const sx = g.x * 4 + 4;
    const sy = g.y * 4 + 18;
    const n = String(Math.min(99, this.free)).padStart(2, " ");
    const col = this.free < 10 ? "#ff5a5a" : "#5dff8a";
    quarter(c, () => {
      c.fillStyle = "#101218";
      c.fillRect(sx, sy + 32, 36, 22);
      for (let k = 0; k < n.length; k++) {
        const gph = FONT[n[k]] ?? FONT[" "];
        for (let i = 0; i < 15; i++) {
          if (gph[i] !== "1") continue;
          const x = sx + 7 + k * 12 + (i % 3) * 3;
          const y = sy + 36 + Math.floor(i / 3) * 3;
          c.fillStyle = "#0d0b14";
          c.fillRect(x - 1, y - 1, 5, 5);
        }
      }
      c.fillStyle = col;
      for (let k = 0; k < n.length; k++) {
        const gph = FONT[n[k]] ?? FONT[" "];
        for (let i = 0; i < 15; i++) if (gph[i] === "1") c.fillRect(sx + 7 + k * 12 + (i % 3) * 3, sy + 36 + Math.floor(i / 3) * 3, 3, 3);
      }
    });
  }
}
