import { describe, expect, it } from "vitest";
import type { Snapshot, SnapDriver, SnapOrder } from "../../../games/daijia/web/core/api/gen";
import { heatOf } from "../../../games/daijia/web/audio/heat";

const driver = (id: number, state: string): SnapDriver => ({
  id, name: "d", state, path: [], seg: 0, frac: 0, fat: 0, earn: 0, trips: 0, restUntil: 0, awayUntil: 0, order: null,
});
const order = (id: number, state: string): SnapOrder => ({
  id, kind: "std", vEnt: 0, vName: "x", vUp: true, vZone: "bar", destName: "y", destEnt: 0,
  km: 3, fare: 60, pat: 10, t0: 0, state, d: null, car: 0,
});
const snap = (drivers: SnapDriver[], orders: SnapOrder[]): Snapshot =>
  ({ drivers, orders } as unknown as Snapshot);

describe("heatOf", () => {
  it("没有司机时为 0", () => {
    expect(heatOf(snap([], [order(1, "waiting")]))).toBe(0);
  });

  it("司机全空闲、没有在途单：0", () => {
    expect(heatOf(snap([driver(1, "idle"), driver(2, "idle")], []))).toBe(0);
  });

  it("司机全在忙、在途单不少于司机数：夹到 1", () => {
    const ds = [driver(1, "driving"), driver(2, "toPickup")];
    const os = [order(1, "driving"), order(2, "toPickup"), order(3, "waiting")];
    expect(heatOf(snap(ds, os))).toBe(1);
  });

  it("中间值：4 个司机、2 单在途、2 人空闲 = 0.5×0.7 + 0.5×0.3 = 0.5", () => {
    const ds = [driver(1, "idle"), driver(2, "idle"), driver(3, "driving"), driver(4, "toPickup")];
    const os = [order(1, "driving"), order(2, "toPickup")];
    expect(heatOf(snap(ds, os))).toBeCloseTo(0.5, 5);
  });

  it("已完成和已丢的单不算在途", () => {
    const ds = [driver(1, "idle")];
    expect(heatOf(snap(ds, [order(1, "done"), order(2, "lost")]))).toBe(0);
  });
});
