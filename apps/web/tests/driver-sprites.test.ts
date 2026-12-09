import { describe, expect, it } from "vitest";
import { planDriverSprites } from "../../../games/daijia/web/render/driverSprites";

type D = { id: number; state: string; x: number; y: number };
const at = (d: D) => ({ x: d.x, y: d.y, dx: 0, dy: 0 });
const idle = (id: number, x: number, y: number): D => ({ id, state: "idle", x, y });

describe("planDriverSprites", () => {
  it("同一位置的空闲司机合成一张贴图并记人数", () => {
    const ds = [idle(1, 10, 10), idle(2, 10, 10), idle(3, 10, 10), idle(4, 30, 30)];
    const { sprites, hidden } = planDriverSprites(ds, at);
    expect(sprites.map((s) => [s.d.id, s.count])).toEqual([[1, 3], [4, 1]]);
    expect(hidden).toBe(0);
  });

  it("在路上的司机（接驾、送客）从不合并，即使叠在一起", () => {
    const ds: D[] = [
      { id: 1, state: "pick", x: 5, y: 5 },
      { id: 2, state: "pick", x: 5, y: 5 },
      { id: 3, state: "driving", x: 5, y: 5 },
    ];
    expect(planDriverSprites(ds, at).sprites.map((s) => s.count)).toEqual([1, 1, 1]);
  });

  it("空闲和休息不混在一张贴图里", () => {
    const ds: D[] = [idle(1, 5, 5), { id: 2, state: "rest", x: 5, y: 5 }];
    expect(planDriverSprites(ds, at).sprites).toHaveLength(2);
  });

  it("合并组里被选中的司机当代表，能画出选中框", () => {
    const ds = [idle(1, 10, 10), idle(2, 10, 10), idle(3, 10, 10)];
    const { sprites } = planDriverSprites(ds, at, { selectedId: 3 });
    expect(sprites).toHaveLength(1);
    expect(sprites[0]!.d.id).toBe(3);
    expect(sprites[0]!.count).toBe(3);
  });

  it("贴图数封顶：保住选中的和在路上的，砍掉单个空闲，hidden 是没画的司机数", () => {
    const ds: D[] = [
      ...Array.from({ length: 10 }, (_, i) => idle(100 + i, i * 20, 0)), // 10 个分散的空闲
      { id: 1, state: "pick", x: 500, y: 500 },
      { id: 2, state: "driving", x: 600, y: 600 },
    ];
    const { sprites, hidden } = planDriverSprites(ds, at, { max: 4, selectedId: 105 });
    expect(sprites).toHaveLength(4);
    const ids = sprites.map((s) => s.d.id);
    expect(ids).toContain(1);
    expect(ids).toContain(2);
    expect(ids).toContain(105);
    expect(hidden).toBe(12 - 4);
  });

  it("封顶时人多的合并组比单个空闲优先", () => {
    const ds = [idle(1, 0, 0), idle(2, 50, 0), idle(3, 50, 0), idle(4, 90, 0)];
    const { sprites, hidden } = planDriverSprites(ds, at, { max: 1 });
    expect(sprites.map((s) => [s.d.id, s.count])).toEqual([[2, 2]]);
    expect(hidden).toBe(2);
  });

  it("上千个司机挤在几个排队点：只剩几张贴图", () => {
    const ds = Array.from({ length: 1000 }, (_, i) => idle(i, (i % 5) * 16, 0));
    const { sprites, hidden } = planDriverSprites(ds, at);
    expect(sprites).toHaveLength(5);
    expect(sprites.every((s) => s.count === 200)).toBe(true);
    expect(hidden).toBe(0);
  });
});
