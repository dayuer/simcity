// 地图「世界」：城市四周外扩，路和江接着往外延伸，城市本体原样保留，街区不重叠。
import { describe, expect, it } from "vitest";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import { MH, MW, parseCity, RIVER, ROAD_C, ROAD_R } from "../../../platform/web/src/city/city";
import { buildWorld } from "../../../platform/web/src/city/world";

const city = parseCity(sim.city_json());

describe("地图外扩", () => {
  for (const M of [4, 10]) {
    it(`外扩 ${M} 格：城里原样、城外续上路和江、街区不重叠`, () => {
      const w = buildWorld(city, M);
      expect(w.mw).toBe(MW + 2 * M);
      expect(w.mh).toBe(MH + 2 * M);
      // 城里每一格和 sim 的城市一样
      for (let y = 0; y < MH; y++) for (let x = 0; x < MW; x++) expect(w.grid[(y + M) * w.mw + x + M]).toBe(city.grid[y * MW + x]);
      // 城里的横路、竖路一直通到世界边上（中间没有断）
      for (const r of ROAD_R) for (let X = 0; X < w.mw; X++) expect([1, 3]).toContain(w.grid[(r + M) * w.mw + X]);
      // （不是桥的竖路在河边断头：城里河道行是水，城外的河道行续成桥）
      const isBridge = (c: number) => city.bridges.some((b) => b.cols.includes(c));
      for (const c of ROAD_C) for (let Y = 0; Y < w.mh; Y++) {
        if (RIVER.includes(Y - M) && !isBridge(c) && Y - M >= 0 && Y - M < MH) continue;
        expect([1, 3]).toContain(w.grid[Y * w.mw + c + M]);
      }
      // 江接着往两边流
      for (const r of RIVER) for (let X = 0; X < w.mw; X++) expect([2, 3]).toContain(w.grid[(r + M) * w.mw + X]);
      // 城市的地块都在，坐标平移 M
      for (const l of city.lots) expect(w.lots.some((k) => k.x0 === l.x0 + M && k.y0 === l.y0 + M && k.name === l.name)).toBe(true);
      // 街区两两不重叠，也不压路
      const own = new Map<number, number>();
      w.blocks.forEach((b, i) => {
        for (let y = b.y0; y <= b.y1; y++) for (let x = b.x0; x <= b.x1; x++) {
          const k = y * w.mw + x;
          expect(own.has(k), `街区 ${i} 和 ${own.get(k)} 重叠在 (${x},${y})`).toBe(false);
          own.set(k, i);
          expect(w.grid[k]).toBe(0);
        }
      });
    });
  }
});
