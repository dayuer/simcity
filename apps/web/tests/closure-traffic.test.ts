import { describe, expect, it } from "vitest";
import { stepRivalRiders, type RivalRider } from "../../../games/daijia/web/core/district/riders";
import { advance, type Agent } from "../../../platform/web/src/city/traffic";

// 一条竖路：格子 id = 行 * W + 列，W = 57（5×5 城市的宽），路在第 23 列的第 0..5 行
const W = 57;
const col = (y: number) => y * W + 23;
const ROAD = new Set([0, 1, 2, 3, 4, 5].map(col));

const rider = (tile: number, prevTile: number): RivalRider => ({ playerId: 1, paletteIdx: 0, tile, prevTile, frac: 0.99, speed: 0.05 });

describe("装饰骑手：邻格按城市宽度算，不进封着的格子", () => {
  it("邻格是 ±1 / ±W，不是写死的 30", () => {
    const r = rider(col(2), col(1));
    stepRivalRiders([r], ROAD, 1, W);
    expect(r.tile).toBe(col(3)); // 不回头，往前一格
  });

  it("前面一格封了：不进去（只能退回去）", () => {
    for (let k = 0; k < 20; k++) {
      const r = rider(col(2), col(1));
      stepRivalRiders([r], ROAD, 1, W, new Set([col(3)]));
      expect(r.tile).not.toBe(col(3));
    }
  });

  it("已经在封着的格子里：可以走出来", () => {
    const r = rider(col(3), col(2));
    stepRivalRiders([r], ROAD, 1, W, new Set([col(3), col(4)]));
    expect([col(2), col(4)]).toContain(r.tile);
  });
});

describe("装饰车：封桥时不进封着的格子", () => {
  const car = (): Agent => ({ path: [col(0), col(1), col(2), col(3), col(4)], seg: 0, frac: 0, sp: 1, col: "#fff" } as unknown as Agent);
  const run = (closed: Set<number>) => {
    const a = car();
    advance(a, 10, {
      lightFor: () => "g",
      xOf: () => undefined,
      blocked: (ag, nxt) => closed.has(nxt) && !closed.has(ag.path[ag.seg]!),
    });
    return a;
  };

  it("没封：开到终点", () => {
    expect(run(new Set()).seg).toBe(4);
  });
  it("第 3 格封了：停在第 2 格，不进去", () => {
    const a = run(new Set([col(3)]));
    expect(a.path[a.seg]).toBe(col(2));
  });
});
