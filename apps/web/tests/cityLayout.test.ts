import { describe, expect, it } from "vitest";
import { applyCityLayout, doublePairs, MH, MW, parseCity, RIVER, ROAD_C, ROAD_R, type CityData } from "../../../platform/web/src/city/city";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";

// 客户端的布局常量（MW/MH/ROAD_R/ROAD_C/RIVER）真源是 sim 的 city_json；
// 这些测试保证 art/city.ts 里的初值（模块加载时、拿到城市数据之前用）和 sim 当前版本一致。
describe("城市布局：客户端和 sim 的 city_json 一致", () => {
  const raw = JSON.parse(sim.city_json()) as CityData;

  it("art/city.ts 的初值等于 sim 的尺寸与路网", () => {
    expect([MW, MH]).toEqual([raw.w, raw.h]);
    expect(ROAD_R).toEqual(raw.roadR);
    expect(ROAD_C).toEqual(raw.roadC);
    expect(RIVER).toEqual(raw.river);
    expect(raw.grid.length).toBe(raw.w * raw.h);
  });

  it("parseCity 把布局常量同步成 city_json 的值", () => {
    const c = parseCity(sim.city_json());
    expect(c.w).toBe(MW);
    expect(c.h).toBe(MH);
    expect(ROAD_R).toEqual(c.roadR);
  });

  it("applyCityLayout 原地改写数组，导入方看到的是实时值", () => {
    const r = ROAD_R;
    const save = { w: MW, h: MH, roadR: [...ROAD_R], roadC: [...ROAD_C], river: [...RIVER] };
    try {
      applyCityLayout({ w: 10, h: 12, roadR: [1, 5], roadC: [2, 3], river: [7, 8] });
      expect([MW, MH]).toEqual([10, 12]);
      expect(r).toEqual([1, 5]);
      expect(doublePairs(ROAD_C)).toEqual([[2, 3]]);
    } finally {
      applyCityLayout(save);
    }
    expect([MW, MH]).toEqual([raw.w, raw.h]);
  });

  it("每个大街区（5×5）都有场所，lotCell 与 lots 对齐，河道上只有桥是路", () => {
    expect(raw.lotCell.length).toBe(raw.lots.length);
    const cells = new Set<number>();
    for (const v of raw.venues) cells.add(raw.lotCell[v]);
    expect([...cells].sort((a, b) => a - b)).toEqual(Array.from({ length: 25 }, (_, i) => i));
    for (const y of raw.river) for (let x = 0; x < raw.w; x++) {
      const bridge = raw.bridges.some((b) => b.cols.includes(x));
      expect(raw.grid[y * raw.w + x]).toBe(bridge ? 3 : 2);
    }
  });
});
