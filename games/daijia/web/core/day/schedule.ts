// 排班建议（rw-spec §12 2.5）：冷夜/淡季单少、人又富余时，小周建议让谁歇一晚。
// 纯函数，白天调度员对话框和测试都用它。

import type { State } from "../api/gen";
import { dayBundle } from "./dayInfo";
import type { Tables } from "./tables";

export interface ShiftSuggestion {
  driverId: number;
  name: string;
}

/**
 * 今晚单量倍率。天气在本作里只会加单（≥1.0），真正「单少」的是淡季的周二/周日
 * （dowMult 0.95 / 0.9），所以只看需求星期（真实日历的映射，O2O 第 2 步）。
 */
export function nightDemand(st: State, tables: Tables): number {
  return tables.dowMult[dayBundle().view.demandDow] ?? 1;
}

/** 该不该建议轮休、建议谁；不该建议返回 null。 */
export function shiftSuggestion(st: State, tables: Tables): ShiftSuggestion | null {
  const onShift = st.drivers.filter((d) => !d.shiftOff);
  if (nightDemand(st, tables) >= 1.0) return null;
  if (onShift.length <= 4) return null; // 人本来就不多，别劝休
  const tired = [...onShift].sort((a, b) => a.stars - b.stars || a.morale - b.morale)[0]!;
  return { driverId: tired.id, name: tired.name };
}
