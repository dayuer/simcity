// 纯视图测试用的日历 fixture：真实日历的值来自 wasm（day_info_json），
// 测试里没有 wasm，就用这个固定的平常夜晚（江城二年五月十六日，周一，晴）。
import { setDayBundle, type DayView, type NextHolidayView } from "../../../games/daijia/web/core/day/dayInfo";
export type { DayView, NextHolidayView };

/** 一晚平常的日子，可用 Partial<DayView> 覆盖个别字段。 */
export function testDayView(over: Partial<DayView> = {}): DayView {
  return {
    info: {
      n: 500,
      yearNo: 2,
      month: 5,
      day: 16,
      weekday: 0,
      lunar: { month: 4, day: 14, leap: false },
      isWorkday: true,
      season: "spring",
      holiday: null,
      festivals: [],
      temp: [19, 27],
      weather: "sun",
      events: [],
    },
    date: "江城二年 五月十六日（四月十四）周一",
    name: null,
    tip: null,
    dem: 1,
    holDem: 1,
    zone: {},
    isHol: false,
    demandDow: 0,
    ...over,
  };
}

/** 把默认（或定制）的日历包装进当前测试进程；nextHol 单独传。 */
export function setTestDayBundle(
  over: Partial<DayView> = {},
  nextHol: NextHolidayView | null = null,
  tomorrowWx: string | null = "sun",
): void {
  setDayBundle({ view: testDayView(over), nextHol, tomorrowWx });
}
