// 一晚的日历信息和代驾反应（来自 wasm 的 day_info_json / next_holidays_json）。
// 客户端不再自己推算日历：季节、节日、星期都问 sim，这里只有桥接和类型（D9）。

import type { DayInfo } from "../api/gen";
import { formatJiangchengDate } from "./date";

/** 一晚的完整视图：城市事实（info）+ 代驾对它的反应。 */
export interface DayView {
  info: DayInfo;
  /** 「江城二年 五月二日（三月三十）周一」。 */
  date: string;
  /** 当天的日子名（劳动节 / 除夕 / 双十一……），没有日子时为 null。 */
  name: string | null;
  /** 一句话提示（节日提示优先，天气兜底）。 */
  tip: string | null;
  /** 当晚总单量倍率（天气 × 节日）。 */
  dem: number;
  /** 只有节日部分的倍率（不含天气；节日卡用）。 */
  holDem: number;
  /** 各商圈的单量倍率。 */
  zone: Record<string, number>;
  /** 当天有配置了的节日 key 在生效（需求曲线按节日形状取）。 */
  isHol: boolean;
  /** 需求星期（0 = 周一 … 6 = 周日）：调休周末和放假日会映射到别的星期档。 */
  demandDow: number;
  /** 当天的时代头条（era；头条栏按日期显示，没有的日子是空表）。 */
  headlines?: string[];
}

/** 「下一个节日」预告。 */
export interface NextHolidayView {
  day: number;
  date: string;
  name: string | null;
  tip: string | null;
}

/** wasm 里和日历有关的导出（WasmSim 的子集，测试可以只实现这几个）。 */
export interface CalendarSim {
  day_info_json(state: string, day: number): string;
  next_holidays_json(state: string, day: number, n: number): string;
}

/** 第 `day` 晚的日历信息（state 是存档对象，序列化后交给 wasm）。 */
export function dayInfoOf(sim: CalendarSim, st: unknown, day: number): DayView {
  const v = JSON.parse(sim.day_info_json(JSON.stringify(st), day)) as DayView;
  v.date = v.date || formatJiangchengDate(v.info);
  return v;
}

/** 从第 `day + 1` 晚起往后找，最近 `n` 个有节日档配置的日子。 */
export function nextHolidaysOf(sim: CalendarSim, st: unknown, day: number, n: number): NextHolidayView[] {
  return JSON.parse(sim.next_holidays_json(JSON.stringify(st), day, n)) as NextHolidayView[];
}

/** 本阶段（白天 / 这一晚）的日历包：今晚视图 + 下一个节日 + 明晚天气 key。 */
export interface DayBundle {
  view: DayView;
  nextHol: NextHolidayView | null;
  /** 明晚的天气 key（白天预报「明晚」用）。 */
  tomorrowWx: string | null;
}

let current: DayBundle | null = null;

/** 白天阶段（或开夜）开始时刷新一次：main.ts 用 wasm 算好存进来，视图从这里取。 */
export function setDayBundle(b: DayBundle): void {
  current = b;
}

/** 当前阶段的日历包。没装过（测试没 set）会抛错，绝不悄悄回落到假日期。 */
export function dayBundle(): DayBundle {
  if (!current) throw new Error("日历还没装：白天阶段要先 setDayBundle（wasm day_info_json）");
  return current;
}

/** 测试用：清掉缓存的日历包。 */
export function clearDayBundle(): void {
  current = null;
}
