// 江城日期的显示格式（D1）：「江城二年 五月二日（三月三十）周一」。
// 公历月日 + 括号里的农历 + 星期；数字转汉字，年和月日共用一套。
// 客户端不再自己推算日历——日期来自 wasm 的 day_info_json，这里只管排版。

import type { DayInfo } from "../api/gen";

const CN_DIGITS = ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"] as const;

/** 星期文案，周一在前（与 sim 的 constants::DOW 一致）。 */
export const DOW = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"] as const;

/** 季节 key → 显示名（city.jsonc seasons 的名字）。 */
export const SEASON_NAMES: Record<string, string> = {
  spring: "春",
  summer: "夏",
  autumn: "秋",
  winter: "冬",
};

function cnNum(v: number): string {
  const d = (x: number) => CN_DIGITS[x]!;
  if (v >= 100) {
    const r = v % 100;
    let out = d(Math.floor(v / 100)) + "百";
    if (r > 0) {
      if (r < 10) out += "零" + d(r);
      else out += cnNum(r);
    }
    return out;
  }
  if (v >= 10) {
    let out = "";
    if (Math.floor(v / 10) > 1) out += d(Math.floor(v / 10));
    out += "十";
    if (v % 10 > 0) out += d(v % 10);
    return out;
  }
  return d(v);
}

/** 江城纪年日期的玩家可见形状：公历月日，括号里是农历，末尾星期。 */
export function formatJiangchengDate(info: DayInfo): string {
  // 农历的初几：1–10 日带「初」字（初三、初十），十一以上不加
  const lday = info.lunar.day;
  const ldayCn = lday <= 10 ? `初${cnNum(lday)}` : cnNum(lday);
  const lunar = (info.lunar.leap ? "闰" : "") + `${cnNum(info.lunar.month)}月${ldayCn}`;
  return `江城${cnNum(info.yearNo)}年 ${cnNum(info.month)}月${cnNum(info.day)}日（${lunar}）${DOW[info.weekday] ?? ""}`;
}
