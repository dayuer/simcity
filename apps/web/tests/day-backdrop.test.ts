import { describe, expect, it } from "vitest";
import { NightRenderer } from "../../../games/daijia/web/render/frame";

// 白天背景把游戏时刻定在正午：渲染器按游戏时间算夜幕，正午必须是 0（亮的白天城市），夜里才暗
const darkness = (season: string, t: number, wxDark = 0): number =>
  (NightRenderer.prototype.darkness as (this: unknown, s: string, t: number, w: number) => number).call({}, season, t, wxDark);

describe("白天背景的亮度", () => {
  it("四个季节正午都没有夜幕；开夜时刻已经有一点；半夜最暗", () => {
    for (const season of ["spring", "summer", "autumn", "winter"]) {
      expect(darkness(season, 12 * 60), season).toBe(0);
      expect(darkness(season, 18 * 60), season).toBeGreaterThan(0);
      expect(darkness(season, 24 * 60), season).toBeGreaterThan(darkness(season, 18 * 60));
    }
  });
});
