// 江边花园的人气（纯画面）：步道上散步的情侣、带孩子的一家人、夜跑的、遛狗的；
// 长椅上坐着聊天的，草地上野餐的一家子，江边看江的情侣（偶尔冒个小爱心）。
//
// 位置都按 city.ts 画江边花园的写法算：步道是街区底下往上数第 6～4 行（3 像素宽），
// 长椅从左边第 6 像素起每 16 像素一张、在步道上方 3 行，路灯每 12 像素一盏。

import type { Block } from "./city";
import { TS } from "./city";
import { px, rect, shade, type Ctx2D } from "../gfx/pixel";
import { drawPerson4, quarter } from "./sprites4x";

const SKIN = ["#f1c9a5", "#e0ac84", "#c98e65", "#f5d6b8"];
const HAIR = ["#1d1a18", "#3a2a20", "#5a3a22", "#2b2b30", "#8a5a2e"];
const SHIRT = ["#e24b5b", "#3b7dd8", "#f2c14e", "#ffffff", "#7a4fc9", "#2fb39a", "#ff8fb1", "#e8823a", "#1f2a44"];
const PANTS = ["#24324f", "#2a2a2e", "#5a4a3a", "#3c4c6c"];

interface Person {
  skin: string;
  hair: string;
  shirt: string;
  pants: string;
  kid?: boolean;
}

function rnd<T>(r: () => number, a: T[]): T {
  return a[Math.floor(r() * a.length)];
}

function person(r: () => number, kid = false): Person {
  return { skin: rnd(r, SKIN), hair: rnd(r, HAIR), shirt: rnd(r, SHIRT), pants: rnd(r, PANTS), kid };
}




type GroupKind = "couple" | "family" | "jogger" | "dog";

interface Walker {
  kind: GroupKind;
  members: Person[];
  x: number;
  dir: 1 | -1;
  /** 像素 / 游戏分钟。 */
  speed: number;
  /** 脚踩在哪一行（两个方向各走一行，迎面不叠在一起）。 */
  lane: number;
  x0: number;
  x1: number;
  dist: number;
  dogCol?: string;
}

interface Static {
  kind: "bench" | "picnic" | "rail";
  x: number;
  y: number;
  members: Person[];
  blanket?: string;
  /** 爱心计时（情侣才有）。 */
  heartT?: number;
}

/** 某个江边花园街区的步道、长椅、野餐位、江边栏杆位置。 */
export function riversideSpots(b: Block) {
  const x = b.x0 * TS;
  const y = b.y0 * TS;
  const w = (b.x1 - b.x0 + 1) * TS;
  const h = (b.y1 - b.y0 + 1) * TS;
  const benches: number[] = [];
  for (let k = x + 6; k < x + w - 2; k += 16) benches.push(k);
  return {
    x, w,
    /** 步道的两行脚位（上行往东走、下行往西走）。 */
    laneE: y + h - 5,
    laneW: y + h - 4,
    benchSeat: y + h - 9,
    benches,
    /** 野餐垫在两张长椅中间、步道上方的草地上。 */
    picnicY: y + h - 12,
    /** 江边（步道下方）站着看江的位置。 */
    railFoot: y + h - 1,
  };
}

export class Riverside {
  walkers: Walker[] = [];
  statics: Static[] = [];
  private clock = 0;

  constructor(blocks: Block[], private rand: () => number = Math.random) {
    const r = rand;
    for (const b of blocks) {
      if (b.z !== "river") continue;
      const s = riversideSpots(b);
      // 步道上走的：每 22 像素左右一组
      const n = Math.max(1, Math.round(s.w / 22));
      for (let i = 0; i < n; i++) {
        const roll = r();
        const kind: GroupKind = roll < 0.4 ? "couple" : roll < 0.65 ? "family" : roll < 0.85 ? "jogger" : "dog";
        const dir: 1 | -1 = r() < 0.5 ? 1 : -1;
        const members =
          kind === "couple" ? [person(r), person(r)]
            : kind === "family" ? [person(r), person(r), person(r, true), ...(r() < 0.5 ? [person(r, true)] : [])]
              : [person(r)];
        if (kind === "jogger") members[0].shirt = rnd(r, ["#ff5a3a", "#3ee07a", "#ffd24a", "#4ab6ff"]);
        this.walkers.push({
          kind, members, dir,
          x: s.x + 2 + r() * (s.w - 10),
          speed: kind === "jogger" ? 9 + r() * 3 : kind === "family" ? 2.5 + r() : 3.5 + r() * 1.5,
          lane: dir === 1 ? s.laneE : s.laneW,
          x0: s.x + 1,
          x1: s.x + s.w - 8,
          dist: r() * 10,
          dogCol: rnd(r, ["#c8913f", "#f2efe6", "#3a2a20"]),
        });
      }
      // 长椅：一半坐着人（情侣或一个人）
      for (const bx of s.benches) {
        if (r() < 0.55) {
          const couple = r() < 0.6;
          this.statics.push({ kind: "bench", x: bx, y: s.benchSeat, members: couple ? [person(r), person(r)] : [person(r)], heartT: couple ? r() * 8 : undefined });
        }
      }
      // 野餐：两张长椅中间的草地上，一家人围着垫子
      for (let k = 0; k + 1 < s.benches.length; k++) {
        if (r() < 0.45) {
          const px0 = s.benches[k] + 7;
          this.statics.push({
            kind: "picnic", x: px0, y: s.picnicY,
            members: [person(r), person(r), person(r, true), ...(r() < 0.5 ? [person(r, true)] : [])],
            blanket: rnd(r, ["#e24b5b", "#3b7dd8", "#f2c14e", "#2fb39a"]),
          });
        }
      }
      // 江边看江的情侣
      for (let k = s.x + 10; k < s.x + s.w - 6; k += 34) {
        if (r() < 0.7) this.statics.push({ kind: "rail", x: k + Math.floor(r() * 8), y: s.railFoot, members: [person(r), person(r)], heartT: r() * 8 });
      }
    }
  }

  /** 推进 dt 游戏分钟：走路的往前挪，走到头掉头。 */
  update(dt: number): void {
    if (dt <= 0) return;
    this.clock += dt;
    for (const w of this.walkers) {
      const d = w.speed * dt;
      w.x += w.dir * d;
      w.dist += d;
      if (w.x > w.x1) {
        w.x = w.x1;
        w.dir = -1;
      } else if (w.x < w.x0) {
        w.x = w.x0;
        w.dir = 1;
      }
    }
    for (const s of this.statics) if (s.heartT !== undefined) s.heartT += dt;
  }

  /** 画：用 4 倍精度的人（6×14），在 4 倍像素坐标里画；位置还是世界坐标 ×4。 */
  draw(c: Ctx2D): void {
    quarter(c, () => {
      for (const s of this.statics) {
        const X = s.x * 4;
        if (s.kind === "picnic") {
          // 格子野餐垫 + 篮子，大人坐两头、小孩在中间（隔一会儿蹦一下）
          const Y = s.y * 4;
          rect(c, X + 1, Y + 1, 22, 12, "rgba(0,0,0,.2)");
          rect(c, X, Y, 22, 12, s.blanket!);
          for (let q = 0; q < 22; q += 4) rect(c, X + q, Y, 2, 12, "#ffffff");
          for (let q = 0; q < 12; q += 4) rect(c, X, Y + q, 22, 2, "#ffffff");
          rect(c, X + 8, Y + 4, 6, 4, "#c8913f");
          rect(c, X + 9, Y + 3, 4, 1, "#8a5d38");
          seated(c, s.members[0], X - 7, Y + 8);
          seated(c, s.members[1], X + 23, Y + 8);
          s.members.slice(2).forEach((k, n) => {
            const hop = Math.sin(this.clock * 3 + n * 2) > 0.7 ? 2 : 0;
            drawPerson4(c, X + 4 + n * 8, Y + 15 - hop, hd(k));
          });
        } else if (s.kind === "bench") {
          // 坐在长椅上（4 倍底图里长椅在世界 y-9 处）
          s.members.forEach((m, n) => seated(c, m, X + 2 + n * 7, s.y * 4 + 3));
        } else {
          // 江边栏杆前并排站着看江
          s.members.forEach((m, n) => drawPerson4(c, X + n * 7, s.y * 4 - 4, hd(m)));
        }
        if (s.heartT !== undefined && s.members.length === 2) {
          const ph = s.heartT % 8;
          if (ph < 1.5) heart(c, X + 3, s.y * 4 - 30 - ph * 10, 1 - ph / 1.5);
        }
      }
      for (const w of this.walkers) {
        const step = Math.floor(w.dist / 1.5);
        const X = w.x * 4;
        const F = w.lane * 4;
        if (w.kind === "dog") {
          drawPerson4(c, X, F, hd(w.members[0], step));
          const dx0 = X + (w.dir > 0 ? 14 : -10);
          rect(c, dx0, F - 4, 6, 3, w.dogCol!);
          rect(c, w.dir > 0 ? dx0 + 5 : dx0 - 2, F - 6, 3, 3, w.dogCol!);
          px(c, w.dir > 0 ? dx0 + 7 : dx0 - 2, F - 6, "#1a1a1e");
          px(c, dx0 + (step % 2), F - 1, shade(w.dogCol!, -0.3));
          px(c, dx0 + 4 - (step % 2), F - 1, shade(w.dogCol!, -0.3));
          for (let q = 0; q < 8; q++) px(c, (w.dir > 0 ? X + 6 : X - 4) + q, F - 7 + Math.floor((w.dir > 0 ? q : 7 - q) / 3), "#8a7a6a");
          continue;
        }
        // 一组人前后排开；情侣牵手
        w.members.forEach((m, n) => drawPerson4(c, X - w.dir * n * 8, F, hd(m, step + n)));
        if (w.kind === "couple") {
          const hx = w.dir > 0 ? X - 2 : X + 6;
          px(c, hx, F - 6, w.members[0].skin);
          px(c, hx + 1, F - 6, w.members[1].skin);
        }
      }
    });
  }
}

function hd(p: Person, step = 0) {
  return { hair: p.hair, skin: p.skin, shirt: p.shirt, pants: p.pants, kid: p.kid, step };
}

/** 坐着的人（4 倍像素）：头发、脸、上身、腿往前搭。seat 是座面所在行。 */
function seated(c: Ctx2D, p: Person, x: number, seat: number) {
  rect(c, x + 1, seat - 11, 4, 2, p.hair);
  rect(c, x + 1, seat - 9, 4, 2, p.skin);
  rect(c, x, seat - 7, 6, 5, p.shirt);
  rect(c, x, seat - 7, 6, 1, shade(p.shirt, 0.2));
  rect(c, x, seat - 2, 6, 2, p.pants);
}

/** 小爱心（4 倍像素，7×5），往上飘、淡出。 */
function heart(c: Ctx2D, x: number, y: number, a: number) {
  c.globalAlpha = a;
  const X = Math.round(x);
  const Y = Math.round(y);
  for (const [dx, dy] of [[1, 0], [2, 0], [4, 0], [5, 0], [0, 1], [1, 1], [2, 1], [3, 1], [4, 1], [5, 1], [6, 1], [1, 2], [2, 2], [3, 2], [4, 2], [5, 2], [2, 3], [3, 3], [4, 3], [3, 4]]) px(c, X + dx, Y + dy, "#ff5a8a");
  px(c, X + 1, Y + 1, "#ffb0c8");
  c.globalAlpha = 1;
}
