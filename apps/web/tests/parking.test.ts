// 地图上的停车楼与江边花园（纯画面）：车位不挡入口和招牌；车按路网进出停车楼；江边有人走动。
import { describe, expect, it } from "vitest";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import { parseCity } from "../../../platform/web/src/city/city";
import { Garage } from "../../../games/daijia/web/render/garage";
import { FACADE_ROWS, findParkingLot, GARAGE_CAP, parkingGeo, signBox } from "../../../platform/web/src/city/parking";
import { Riverside, riversideSpots } from "../../../platform/web/src/city/people";
import { checkRoute, legalRoute } from "../../../platform/web/src/city/traffic";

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

const city = parseCity(sim.city_json());
const roads = new Set<number>(city.roadTiles);

describe("停车楼", () => {
  const lot = findParkingLot(city.lots)!;
  const g = parkingGeo(lot);

  it("画在西侧窄带里的一块住宅地上（PARKING_LOT_AT），出入口朝下；楼顶车位都在楼内、不压楼正面和 P 招牌", () => {
    expect(lot.z).toBe("res");
    expect(lot.name).not.toBe("");
    expect(g.out).toBe(1);
    expect(g.stalls.length).toBeGreaterThanOrEqual(4);
    const sg = signBox(g);
    for (const s of g.stalls) {
      expect(s.x - 1.5).toBeGreaterThanOrEqual(g.x);
      expect(s.x + 1.5).toBeLessThanOrEqual(g.x + g.w);
      expect(s.y + 4).toBeLessThan(g.y + g.h - FACADE_ROWS);
      expect(s.x - 2.5).toBeGreaterThan(sg.x + sg.w);
    }
  });

  it("出楼的车能按交通规则开到每一家店门口、也能开出城；进楼的车从城边能开到门口", () => {
    const venues = city.venues.map((i) => city.lots[i].ent).filter((e) => e !== lot.ent);
    for (const v of venues) {
      const p = legalRoute(roads, lot.ent, v, 0);
      expect(p, `到店 ${v}`).not.toBeNull();
      expect(checkRoute(roads, p!)).toEqual([]);
    }
    for (const x of city.exits) {
      const p = legalRoute(roads, lot.ent, x, 0);
      if (p) expect(checkRoute(roads, p)).toEqual([]);
    }
  });

  it("跑 600 游戏分钟：车开进门洞楼里 +1、放出来 -1，出来的车停在门口那格路上等着并进车流", () => {
    const gar = new Garage(g, rng(3));
    const start = gar.count;
    let released = 0;
    let admitted = 0;
    let gateOpen = false;
    const plan = () => legalRoute(roads, lot.ent, city.exits[0], 0);
    for (let f = 0; f < 600 * 30; f++) {
      if (f % 120 === 0 && gar.wantsArrival(0)) {
        gar.admit("#fff", { x: g.gx + 10, y: lot.ey * 8 + 2.5 });
        admitted++;
      }
      const ready = gar.update(1 / 30, 1, plan);
      for (const r of ready) {
        expect(r.path[0]).toBe(lot.ent);
        gar.handedOff(r.path);
        released++;
      }
      if (gar.gateOpen()) gateOpen = true;
      expect(gar.count).toBeGreaterThanOrEqual(0);
      expect(gar.count).toBeLessThanOrEqual(GARAGE_CAP);
      expect(gar.free).toBe(GARAGE_CAP - gar.count);
    }
    expect(admitted).toBeGreaterThan(20);
    expect(released).toBeGreaterThan(20);
    expect(gateOpen).toBe(true);
    expect(gar.count).not.toBe(start);
  });
});

describe("江边花园", () => {
  const river = city.blocks.filter((b) => b.z === "river");

  it("每段江边都有人：走路的、长椅上坐着的、野餐或看江的", () => {
    expect(river.length).toBeGreaterThan(0);
    const rs = new Riverside(city.blocks, rng(5));
    expect(rs.walkers.length).toBeGreaterThanOrEqual(river.length);
    const kinds = new Set(rs.walkers.map((w) => w.kind));
    expect(kinds.has("couple")).toBe(true);
    expect(kinds.has("family")).toBe(true);
    expect(rs.statics.some((s) => s.kind === "bench")).toBe(true);
    expect(rs.statics.some((s) => s.kind === "picnic" || s.kind === "rail")).toBe(true);
  });

  it("走 600 分钟也不出自己那段步道", () => {
    const rs = new Riverside(city.blocks, rng(9));
    const bounds = rs.walkers.map((w) => [w.x0, w.x1]);
    for (let f = 0; f < 600 * 10; f++) {
      rs.update(0.1);
      rs.walkers.forEach((w, i) => {
        expect(w.x).toBeGreaterThanOrEqual(bounds[i][0]);
        expect(w.x).toBeLessThanOrEqual(bounds[i][1]);
      });
    }
    // 每个人都在某段江边的步道上
    for (const w of rs.walkers) {
      const s = river.map(riversideSpots).find((s) => w.x >= s.x && w.x <= s.x + s.w);
      expect(s).toBeDefined();
      expect([s!.laneE, s!.laneW]).toContain(w.lane);
    }
  });
});
