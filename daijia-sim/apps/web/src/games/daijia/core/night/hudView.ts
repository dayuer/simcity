// 夜晚 HUD 的视图模型（纯函数，网页版和小游戏共用）：时钟、今晚净收入、人数、拍板文案、商圈列表。
import type { Snapshot } from "../api/gen";
import { DEC_TEXT } from "./decisions";

export const hhmm = (t: number) => {
  const m = Math.floor(t) % 1440;
  return String(Math.floor(m / 60)).padStart(2, "0") + ":" + String(m % 60).padStart(2, "0");
};

export const fmtSignedY = (n: number) => (n < 0 ? "-¥" : "+¥") + Math.abs(Math.round(n)).toLocaleString("en-US");

export interface NightStatus {
  clockMeta: string;
  clockTime: string;
  nightNetText: string;
  nightNetNeg: boolean;
  speed: number;
  onRoadCount: number;
  idleCount: number;
  waitingCount: number;
  /** 等得最久的单的场所出入口格子（地图坐标由显示层换算）。 */
  longestWaitingEnt: number | null;
}

export function nightStatus(snap: Snapshot, day: number, nightStartCash: number, speed: number): NightStatus {
  // 日期和日子名都来自快照（sim 已把 DayInfo 合成进去）：「江城二年 五月二日（三月三十）周一 · 劳动节」
  const dow = snap.holiday ? `${snap.date} · ${snap.holiday}` : snap.date;
  const clockMeta = `第 ${day} 晚 · ${dow} · ${snap.weather}`;
  const nightNet = snap.cash - nightStartCash;

  let onRoadCount = 0;
  let idleCount = 0;
  for (const d of snap.drivers) {
    if (d.state === "toPickup" || d.state === "driving" || d.state === "returning") {
      onRoadCount += 1;
    } else if (d.state === "idle") {
      idleCount += 1;
    }
  }

  const waitingOrders = snap.orders.filter((o) => o.state === "wait");
  let longestOrder = waitingOrders[0] ?? null;
  for (const o of waitingOrders) {
    if (longestOrder && o.t0 < longestOrder.t0) {
      longestOrder = o;
    }
  }

  return {
    clockMeta,
    clockTime: hhmm(snap.t),
    nightNetText: `今晚 ${fmtSignedY(nightNet)}`,
    nightNetNeg: nightNet < 0,
    speed,
    onRoadCount,
    idleCount,
    waitingCount: waitingOrders.length,
    longestWaitingEnt: longestOrder ? longestOrder.vEnt : null,
  };
}


export interface DecisionView {
  key: string;
  title: string;
  body: string;
  options: string[];
  /** 还剩几分钟走默认。 */
  leftMin: number;
  /** 超时走的默认项（0 起）。 */
  def: number;
}

/** 当前待拍板的事件；没有、或文案表里没有这个事件时返回 null。 */
export function decisionView(snap: Snapshot): DecisionView | null {
  const dec = snap.dec;
  if (!dec) return null;
  const def = DEC_TEXT[dec.k];
  if (!def) return null;
  const name = snap.drivers.find((d) => d.id === dec.dr)?.name ?? "";
  return { key: dec.k, title: def.t, body: def.d(name), options: def.a, leftMin: Math.max(0, Math.ceil(dec.leftMin)), def: def.def };
}

export interface ZoneRow {
  slot: number;
  name: string;
  /** 溢价倍数（1 = 没溢价）。 */
  surge: number;
  /** 点名调人冷却剩余分钟（0 = 可点）。 */
  cdLeft: number;
}

/** 商圈列表：名字、溢价、冷却。zones 是 `zoneSlots(city)` 的结果（只取 slot 和 name）。 */
export function zoneRows(snap: Snapshot, zones: { slot: number; name: string }[], cdLeft: (slot: number) => number): ZoneRow[] {
  return zones.map((z) => ({ slot: z.slot, name: z.name, surge: snap.surge?.[z.slot] ?? 1, cdLeft: cdLeft(z.slot) }));
}
