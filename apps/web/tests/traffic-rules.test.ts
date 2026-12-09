// 交通规则包的验收：用真实路网（sim 的 city_json 的路面：ROAD_R 行 ∪ ROAD_C 列，河道上只有桥是路）跑随机路线和行驶过程，
// 要求零违规：不逆行、不在路段中间横穿/变道、不掉头、不出路面、直行时车身不压线、红灯不过停车线、不追尾。
import { describe, expect, it } from "vitest";
import { doublePairs, MH, MW, parseCity, RIVER, ROAD_C, ROAD_R } from "../../../platform/web/src/city/city";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import {
  advance,
  blockedAhead,
  boxClear,
  moveInOcc,
  entryFree,
  carRect,
  occupancy,
  checkRoute,
  edgeEntries,
  edgeExits,
  intersections,
  isEdgeTurnaround,
  laneLineViolation,
  lanePos,
  legalRoute,
  signalAt,
  stepViolation,
  type Agent,
  type Light,
} from "../../../platform/web/src/city/traffic";

const cityData = parseCity(sim.city_json());
const roads = new Set<number>(cityData.roadTiles);
const T = (x: number, y: number) => y * MW + x;
// 双向四车道：[只许西行的行, 只许东行的行]、[只许南行的列, 只许北行的列]；X0/Y0 是不在路口里的路段中间
const [DR0, DR1] = doublePairs(ROAD_R)[0];
// 竖路现在都是单格（中山大桥是单车道），取 23 列当一条单车道竖路用
const DC = 23;
const X0 = 8;
const Y0 = 12;

function rng(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

describe("交通规则包：单步规则", () => {
  it("双向四车道分上下行：前一行只能西行、后一行只能东行", () => {
    expect(stepViolation(roads, T(X0, DR1), T(X0 + 1, DR1))).toBeNull();
    expect(stepViolation(roads, T(X0 + 1, DR1), T(X0, DR1))).toBe("逆行");
    expect(stepViolation(roads, T(X0 + 1, DR0), T(X0, DR0))).toBeNull();
    expect(stepViolation(roads, T(X0, DR0), T(X0 + 1, DR0))).toBe("逆行");
  });
  it("路段中间不能横穿双黄线换到对向那一幅，只能在路口换向；城边可以调头", () => {
    expect(stepViolation(roads, T(X0, DR1), T(X0, DR0))).toBe("路段中间横穿或变道");
    expect(stepViolation(roads, T(MW - 1, DR1), T(MW - 1, DR0))).toBeNull(); // 东边：东行调头成西行
    expect(stepViolation(roads, T(MW - 1, DR0), T(MW - 1, DR1))).toBe("路段中间横穿或变道"); // 反过来不行
    expect(stepViolation(roads, T(0, DR0), T(0, DR1))).toBeNull(); // 西边：西行调头成东行
    // 路口里（双向四车道的两行 × 竖路）可以转
    expect(stepViolation(roads, T(DC, DR0), T(DC, DR1))).toBeNull();
  });
  it("不能开进街区", () => {
    expect(stepViolation(roads, T(X0, Y0), T(X0, Y0 - 1))).toBe("离开路面");
  });
  it("检查器能报出逆行和掉头", () => {
    const bad = [T(X0 + 1, DR1), T(X0, DR1), T(X0 + 1, DR1)];
    const v = checkRoute(roads, bad).map((x) => x.v);
    expect(v).toContain("逆行");
    expect(v).toContain("掉头");
  });
});

describe("交通规则包：合规寻路", () => {
  it("3000 条随机路线全部合规（不逆行、不横穿、不掉头、不出路面）", () => {
    const r = rng(7);
    const tiles = [...roads];
    let found = 0;
    for (let k = 0; k < 3000; k++) {
      const a = tiles[Math.floor(r() * tiles.length)];
      const b = tiles[Math.floor(r() * tiles.length)];
      const p = legalRoute(roads, a, b);
      if (!p) continue;
      found++;
      expect(checkRoute(roads, p)).toEqual([]);
      expect(p[0]).toBe(a);
      expect(p[p.length - 1]).toBe(b);
    }
    // 单行的四车道会让少数格子之间不可达（比如路段中间同一幅的回头路），但绝大多数要能到
    expect(found).toBeGreaterThan(2700);
  });
  it("给了来时方向就不会第一步掉头", () => {
    const y = ROAD_R[0]; // 最北那条横路（单幅双向）
    const p = legalRoute(roads, T(X0, y), T(2, y), 1);
    expect(p).not.toBeNull();
    expect(p![1]).not.toBe(T(X0 - 1, y));
  });
  it("城市四边的入口都能开到任意一个出口", () => {
    const ents = edgeEntries(roads);
    const exits = edgeExits(roads);
    expect(ents.length).toBeGreaterThan(8);
    expect(exits.length).toBeGreaterThan(8);
    for (const e of ents) {
      for (const x of exits) {
        if (x === e.tile) continue;
        const p = legalRoute(roads, e.tile, x, e.heading);
        expect(p, `入口 ${e.tile} → 出口 ${x}`).not.toBeNull();
        expect(checkRoute(roads, p!)).toEqual([]);
      }
    }
  });
});

describe("交通规则包：车道位置不压线", () => {
  it("合规路线上每个直行位置，8×3 的车身都在自己那半幅里", () => {
    const r = rng(11);
    const tiles = [...roads];
    let checked = 0;
    for (let k = 0; k < 400; k++) {
      const p = legalRoute(roads, tiles[Math.floor(r() * tiles.length)], tiles[Math.floor(r() * tiles.length)]);
      if (!p || p.length < 3) continue;
      for (let seg = 0; seg + 1 < p.length; seg++) {
        // 只看两头都不在路口里的路段（路口里转弯本来就要跨线）
        const inX = (t: number) => ROAD_R.includes(Math.floor(t / MW)) && ROAD_C.includes(t % MW);
        if (inX(p[seg]) || inX(p[seg + 1])) continue;
        // 城边调头那一步本来就要换幅（像在路口里转弯）
        if (isEdgeTurnaround(p[seg], p[seg + 1]) || (seg > 0 && isEdgeTurnaround(p[seg - 1], p[seg])) || (seg + 2 < p.length && isEdgeTurnaround(p[seg + 1], p[seg + 2]))) continue;
        for (const f of [0, 0.25, 0.5, 0.75]) {
          const pos = lanePos(p, seg, f);
          expect(laneLineViolation(pos.x, pos.y, pos.dx, pos.dy), `路线 ${p[seg]}→${p[seg + 1]} @${f}`).toBeNull();
          checked++;
        }
      }
    }
    expect(checked).toBeGreaterThan(5000);
  });
  it("sim 的司机走在四车道错的那一幅上时，画到对的那一幅", () => {
    // 东行却走在前一行（西行幅）：画到后一行的东行车道里
    const pos = lanePos([T(X0, DR0), T(X0 + 1, DR0)], 0, 0.5);
    expect(Math.floor(pos.y / 8)).toBe(DR1);
    expect(laneLineViolation(pos.x, pos.y, pos.dx, pos.dy)).toBeNull();
  });
});

describe("交通规则包：红绿灯和跟车", () => {
  const xs = intersections(roads);
  it("每个十字路口一组灯，双车道横路与竖路交叉的 2×1 算一个路口", () => {
    // 横路每组（紧挨的两行并一组）× 竖路每组 = 路口数
    const groups = (a: number[]) => a.filter((v, i) => i === 0 || a[i - 1] !== v - 1).length;
    expect(xs.list.length).toBe(groups(ROAD_R) * groups(ROAD_C));
    expect(xs.byTile.get(T(DC, DR0))).toBe(xs.byTile.get(T(DC, DR1)));
  });
  it("同一时刻东西向和南北向不会同时是绿灯/黄灯", () => {
    for (let t = 0; t < 30; t += 0.01) {
      const s = signalAt(t, 0.37);
      expect(s.ew !== "r" && s.ns !== "r").toBe(false);
    }
  });
  it("模拟 60 辆车开 20 分钟：红灯/黄灯时停在停车线不前进，车流不会堵死", () => {
    const r = rng(3);
    const ents = edgeEntries(roads);
    const exits = edgeExits(roads);
    let clock = 0;
    const lightFor = (xid: number, horiz: boolean): Light => {
      const s = signalAt(clock, (xid * 0.37) % 1);
      return horiz ? s.ew : s.ns;
    };
    const xOf = (t: number) => xs.byTile.get(t);
    const cars: (Agent & { id: number })[] = [];
    /** 找一个空着的入口放车；都占着就返回 null，下一帧再试。 */
    const spawn = (id: number): (Agent & { id: number }) | null => {
      const occ = occupancy(cars);
      for (let tries = 0; tries < 40; tries++) {
        const e = ents[Math.floor(r() * ents.length)];
        if (!entryFree(e.tile, e.heading, occ)) continue;
        const x = exits[Math.floor(r() * exits.length)];
        const p = legalRoute(roads, e.tile, x, e.heading);
        if (p && p.length > 4) return { id, path: p, seg: 0, frac: 0 };
      }
      return null;
    };
    let pending = 60;

    const dt = 1 / 60 / 1; // 1 帧 ≈ 1/60 游戏分钟（1X）
    let stoppedAtRed = 0;
    let collisions = 0;
    let finished = 0;
    for (let f = 0; f < 20 * 60; f++) {
      clock += dt;
      while (pending > 0) {
        const c = spawn(pending);
        if (!c) break;
        cars.push(c);
        pending--;
      }
      const occ = occupancy(cars);
      for (let i = 0; i < cars.length; i++) {
        const c = cars[i];
        const before = { seg: c.seg, light: null as Light | null, wasAtLine: false };
        const after2 = c.path[c.seg + 2];
        const xid = after2 !== undefined ? xOf(after2) : undefined;
        if (xid !== undefined && xOf(c.path[c.seg + 1]) === undefined && c.frac <= 0.02) {
          before.wasAtLine = true;
          before.light = lightFor(xid, Math.abs(c.path[c.seg + 1] - c.path[c.seg]) === 1);
        }
        const pa = c.path[c.seg];
        const pt = c.path[c.seg + 1];
        const done = advance(c, 3 * dt, {
          lightFor,
          xOf,
          blocked: (a, nxt, dir) => blockedAhead(a, nxt, dir, occ, (t) => xs.byTile.has(t)),
          canEnterBox: (a, xid) => boxClear(a, xs.list[xid], occ),
        });
        moveInOcc(occ, c, pa, pt);
        if (before.wasAtLine && before.light !== "g") {
          // 停车线前遇到红/黄灯：这一帧不能往前挪
          expect(c.seg).toBe(before.seg);
          expect(c.frac).toBeLessThanOrEqual(0.02);
        }
        if (before.wasAtLine && before.light !== "g") stoppedAtRed++;
        if (done) {
          finished++;
          cars.splice(i, 1);
          i--;
          pending++;
        }
      }
      // 任意两辆车（不管方向）车身矩形不重叠：不追尾，路口转弯汇入也不撞
      const live = cars;
      for (let i = 0; i < live.length; i++) {
        for (let j = i + 1; j < live.length; j++) {
          const a = live[i];
          const b = live[j];
          const near = a.path[a.seg] === b.path[b.seg] || a.path[a.seg + 1] === b.path[b.seg] || b.path[b.seg + 1] === a.path[a.seg] || a.path[a.seg + 1] === b.path[b.seg + 1];
          if (!near) continue;
          const pa = lanePos(a.path, a.seg, a.frac);
          const pb = lanePos(b.path, b.seg, b.frac);
          const ra = carRect(pa.x, pa.y, pa.dx, pa.dy);
          const rb = carRect(pb.x, pb.y, pb.dx, pb.dy);
          const overlap = ra.x0 < rb.x0 + rb.w && rb.x0 < ra.x0 + ra.w && ra.y0 < rb.y0 + rb.h && rb.y0 < ra.y0 + ra.h;
          if (overlap) collisions++;
        }
      }
    }
    // 红灯确实拦下过车，车流也一直在走（没有堵死）；不追尾的检查在每帧末尾做（见 minGap）
    expect(collisions).toBe(0);
    expect(stoppedAtRed).toBeGreaterThan(50);
    // 城市是 53×45（v52，以前 30×40），路线更长，20 分钟里跑完的车少了（实测 18 辆）；长时间不堵死另有 600 分钟的回归
    expect(finished).toBeGreaterThan(10);
  });
});

describe("交通规则包：长时间不堵死", () => {
  // 回归：双车道交叉的 2×2 / 1×2 路口里，对向左转的两辆车曾经各占一格、又都要进对方那格，
  // 后面的车排成长队，整条路堵死（游戏里一晚 600 分钟，迟早会撞上）。
  it("12～16 辆车各跑 600 游戏分钟（多种帧步长），没有车卡住超过 8 分钟", () => {
    const ents = edgeEntries(roads);
    const exits = edgeExits(roads);
    const xs = intersections(roads);
    const xOf = (t: number) => xs.byTile.get(t);
    const fails: string[] = [];
    for (const N of [12, 16]) for (const dt of [1 / 60, 0.25, 1]) for (let seed = 1; seed <= 5; seed++) {
      const r = rng(seed);
      let clock = 0;
      const lightFor = (xid: number, horiz: boolean): Light => {
        const s = signalAt(clock, (xid * 0.37) % 1);
        return horiz ? s.ew : s.ns;
      };
      type C = Agent & { sp: number; still: number; key: string };
      const cars: C[] = [];
      const spawn = (): C | null => {
        const occ = occupancy(cars);
        for (let k = 0; k < 20; k++) {
          const e = ents[Math.floor(r() * ents.length)];
          if (!entryFree(e.tile, e.heading, occ)) continue;
          const p = legalRoute(roads, e.tile, exits[Math.floor(r() * exits.length)], e.heading);
          if (p && p.length > 6) return { path: p, seg: 0, frac: 0, sp: 0.85 + r() * 0.25, still: 0, key: "" };
        }
        return null;
      };
      for (let f = 0; f * dt < 600; f++) {
        clock += dt;
        while (cars.length < N) {
          const c = spawn();
          if (!c) break;
          cars.push(c);
        }
        const occ = occupancy(cars);
        for (let i = 0; i < cars.length; i++) {
          const c = cars[i];
          const pa = c.path[c.seg];
          const pt = c.path[c.seg + 1];
          const done = advance(c, c.sp * 3 * dt, {
            lightFor,
            xOf,
            blocked: (a, n, d) => blockedAhead(a, n, d, occ, (t) => xs.byTile.has(t)),
            canEnterBox: (a, xid) => boxClear(a, xs.list[xid], occ),
          });
          moveInOcc(occ, c, pa, pt);
          const key = `${c.seg}:${c.frac}`;
          if (key === c.key) c.still += dt;
          else {
            c.still = 0;
            c.key = key;
          }
          if (done) {
            cars.splice(i, 1);
            i--;
          }
        }
        if (cars.some((c) => c.still > 8)) {
          fails.push(`N=${N} dt=${dt.toFixed(3)} seed=${seed} 第 ${Math.round(f * dt)} 分钟堵死`);
          break;
        }
      }
    }
    expect(fails).toEqual([]);
  }, 120_000);
});

describe("交通规则包：每个街区都开得到（守规矩的路线）", () => {
  it("从城市四边每个入口出发，按规则（不逆行、只在路口转弯、不掉头）能开到每个地块门口，也能从每个门口开出城", async () => {
    const city = cityData;
    // 规则包用的路网 = 路行 ∪ 路列，河道行上只有桥列是路（不是桥的纵路在河边断头）
    const lines = new Set<number>();
    for (let y = 0; y < MH; y++) for (let x = 0; x < MW; x++) if (ROAD_R.includes(y) || ROAD_C.includes(x)) lines.add(y * MW + x);
    for (const y of RIVER) for (let x = 0; x < MW; x++) if (!city.bridges.some((b) => b.cols.includes(x))) lines.delete(y * MW + x);
    expect(lines).toEqual(roads);
    const ents = edgeEntries(roads);
    const exits = edgeExits(roads);
    for (const l of city.lots) {
      for (const e of ents) {
        if (e.tile === l.ent) continue;
        const p = legalRoute(roads, e.tile, l.ent, e.heading);
        expect(p, `入口 ${e.tile} → ${l.name} 门口 ${l.ent}`).not.toBeNull();
        expect(checkRoute(roads, p!)).toEqual([]);
      }
      const out = exits.some((x) => x !== l.ent && legalRoute(roads, l.ent, x) !== null);
      expect(out, `${l.name} 门口开不出城`).toBe(true);
    }
  });
});
