// 运营手段 / 装备的解锁表（纯数据 + 查表函数，网页版和小游戏共用）。
import type { Tables } from "./tables";

/** 某个运营手段 / 装备原来在第几章开放（原型 chUnlock）；现在只用来查它对应第几天。 */
export function unlockCh(tables: Tables, kind: "ops" | "ups", key: string): number {
  const c = tables.chapters.find((x) => x[kind].includes(key));
  return c ? c.n : tables.chapters.length + 1;
}

/**
 * 运营手段和装备第 1 天全部放开，只看钱（v13）。保留「原来第 n 章 → 第几天」的表，以后要分批开放只改这里。
 * 和 sim 的 chapters::UNLOCK_DAY 一致（tests/panels-hud.test.ts 用 sim 的开关校验逐天对过）。
 */
export const UNLOCK_DAY = [1, 1, 1, 1, 1, 1, 1];
export const dayOfChapter = (n: number) => UNLOCK_DAY[Math.min(n, UNLOCK_DAY.length - 1)]!;
/** 某个运营手段 / 装备第几天开放。 */
export function unlockDay(tables: Tables, kind: "ops" | "ups", key: string): number {
  return dayOfChapter(unlockCh(tables, kind, key));
}

const STAGE_NAMES = ["个体户", "小车队", "区级公司", "连锁品牌", "江城巨头"];
export const lockStageTxt = (chN: number) => `升到「${STAGE_NAMES[chN - 1] ?? `阶段 ${chN}`}」解锁`;
