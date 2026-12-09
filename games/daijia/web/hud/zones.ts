// 商圈槽位（0..12）与地图场所的换算 + 引导热区 UI 用的公共数据。
// 换算逻辑与 crates/daijia/src/night.rs 的 turf_slot_of_lot 一一对应；
// 名字与 crates/server/src/district/model.rs 的 TURF_SLOTS 一致（显示层）。

import type { CityData } from "../../../../platform/web/src/city/city";
import { TS } from "../../../../platform/web/src/city/city";

/** 12 个商圈的固定架空名字（顺序即槽位下标）。 */
export const TURF_NAMES: string[] = [
  "餐饮街·北口", "餐饮街·中段", "餐饮街·南巷",
  "酒吧街·东段", "酒吧街·西段", "酒吧街·霓虹湾",
  "夜宵街·老码头", "夜宵街·烟火巷",
  "商务区·银座", "商务区·云谷",
  "酒店区·江畔", "酒店区·星辉",
];

/** 同商圈槽点名调人的冷却（游戏分钟；与 sim CALL_CD 一致）。 */
export const CALL_CD_MIN = 15;

/** 重点商圈最多设几个（与 sim setFocus 校验一致）。 */
export const FOCUS_MAX = 2;

export interface ZoneSlot {
  /** 商圈槽位 0..12。 */
  slot: number;
  /** 这个槽位对应的场所地块下标（callZone 用它）。 */
  lot: number;
  name: string;
  /** 商圈楼顶正中的地图像素坐标（画标记用；不在路面上）。 */
  mapX: number;
  mapY: number;
  /** 这栋楼在地图上的矩形（像素，和城市画布上的楼一致），整栋楼就是点按区域。 */
  rect: { x: number; y: number; w: number; h: number };
}

/** 场所地块 → 商圈槽位（sim turf_slot_of_lot 的客户端版）。 */
export function turfSlotOfLot(city: CityData, lot: number): number {
  const l = city.lots[lot];
  if (!l) return lot % 12;
  const sameZone = city.venues.filter((v) => city.lots[v]!.z === l.z);
  const idx = sameZone.indexOf(lot);
  const i = idx < 0 ? 0 : idx;
  switch (l.z) {
    case "food": return i % 3;
    case "night": return 3 + (i % 3);
    case "snack": return 6 + (i % 2);
    case "cbd": return 8 + (i % 2);
    case "hotel": return 10 + (i % 2);
    default: return lot % 12;
  }
}

/**
 * 地图像素坐标落在哪个商圈：先看是否点在场所楼里，否则取 2.5 格内最近的商圈。
 * 夜里/白天点地图调人或设重点都走它（HUD 盖住标记时，点楼本身也能生效）。
 */
export function zoneAtMapPoint(city: CityData, mapX: number, mapY: number, padTiles = 2.5): ZoneSlot | null {
  const tx = mapX / TS;
  const ty = mapY / TS;
  const slots = zoneSlots(city);
  for (const z of slots) {
    const l = city.lots[z.lot];
    if (l && tx >= l.x0 && tx <= l.x1 + 1 && ty >= l.y0 && ty <= l.y1 + 1) return z;
  }
  let best: { z: ZoneSlot; d: number } | null = null;
  for (const z of slots) {
    const d = Math.hypot(z.mapX - mapX, z.mapY - mapY);
    if (!best || d < best.d) best = { z, d };
  }
  return best && best.d <= TS * padTiles ? best.z : null;
}

/** 全部 12 个商圈槽位（顺序 0..12，标记层按它画）。 */
export function zoneSlots(city: CityData): ZoneSlot[] {
  const out: (ZoneSlot | null)[] = Array.from({ length: 12 }, () => null);
  for (const v of city.venues) {
    const slot = turfSlotOfLot(city, v);
    if (out[slot] === null) {
      const l = city.lots[v]!;
      out[slot] = {
        slot,
        lot: v,
        name: TURF_NAMES[slot] ?? `商圈${slot + 1}`,
        // 标记画在这个商圈的楼顶正中，不画在门口的路面上（不挡路上的车和司机）
        mapX: ((l.x0 + l.x1 + 1) / 2) * TS,
        mapY: ((l.y0 + l.y1 + 1) / 2) * TS,
        rect: { x: l.x0 * TS + 3, y: l.y0 * TS + 3, w: (l.x1 - l.x0 + 1) * TS - 6, h: (l.y1 - l.y0 + 1) * TS - 6 },
      };
    }
  }
  return out.filter((x): x is ZoneSlot => x !== null);
}
