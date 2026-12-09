// 游戏里用的城市图层：底图、灯光层、光晕层采用 4 倍精度（city4x），并往外扩 M 格铺满可视窗口。
// 江面波光、烧烤炭火烟、夜市灯笼与夜店霓虹脉冲点轻量计算（不再跑整套废弃的 1x buildCity 浪费启动时间）。

import { MW, RIVER, TS, type CityData, type CityLayers, type Neon } from "./city";
import { mulberry32 } from "../gfx/pixel";
import { buildCity4x } from "./city4x";
import { buildWorld } from "./world";

/** 地图画布每个世界单位对应几个像素。 */
export const HD = 4;

/** 轻量提取动态点缀坐标（城市坐标系，每格 TS=8 单位），零画布分配。 */
function collectCityDynamics(city: CityData): Pick<CityLayers, "neons" | "smokes" | "shimmer" | "lanterns"> {
  const mr = mulberry32((((city.seed ?? 20261118) ^ 20261118 ^ 4242) >>> 0));
  const shimmer: { x: number; y: number; ph: number }[] = [];
  const smokes: { x: number; y: number }[] = [];
  const lanterns: [number, number][] = [];
  const neons: Neon[] = [];
  const NEON_COLS = ["#ff4fa3", "#3fe0ff", "#b35cff", "#ffdf3f"];

  for (const ty of RIVER) {
    for (let tx = 0; tx < MW; tx++) {
      if (city.grid[ty * MW + tx] !== 2) continue;
      const x = tx * TS;
      const y = ty * TS;
      for (let k = 0; k < 3; k++) {
        shimmer.push({ x: x + Math.floor(mr() * 6), y: y + 1 + Math.floor(mr() * 6), ph: mr() * 6.28 });
      }
    }
  }

  for (const l of city.lots) {
    const x = l.x0 * TS + 2;
    const y = l.y0 * TS + 2;
    const w = (l.x1 - l.x0 + 1) * TS - 4;
    const h = (l.y1 - l.y0 + 1) * TS - 4;
    if (l.z === "snack") {
      const n = Math.max(2, Math.floor(w / 9));
      const sw = Math.floor((w - (n - 1)) / n);
      for (let k = 0; k < n; k++) {
        const sx = x + k * (sw + 1);
        lanterns.push([sx + 1, y + h - 4]);
        if (sw >= 6) lanterns.push([sx + sw - 2, y + h - 4]);
        smokes.push({ x: sx + Math.floor(sw / 2), y: y + 2 });
      }
    } else if (l.z === "night") {
      // 4x 招牌文字已精绘在 lit 层；此处记录空字符串占位，用于 frame.ts 绘制动态霓虹呼吸光晕
      neons.push({
        x: x + Math.floor(w / 2) - 4,
        y: y + Math.floor(h / 2) - 2,
        s: "   ",
        col: NEON_COLS[Math.floor(mr() * NEON_COLS.length)]!,
        ph: mr() * 10,
      });
    }
  }
  return { neons, smokes, shimmer, lanterns };
}

export function buildCityHD(city: CityData, season: string, margin: number): CityLayers {
  const dyn = collectCityDynamics(city);
  const hd = buildCity4x(buildWorld(city, margin), season);
  return { ...dyn, base: hd.base, lit: hd.lit, glowC: hd.glowC };
}
