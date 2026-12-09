// 司机留存与招募广告（v46）的白天展示：车队平均时薪、空驶率和城市预期比，几个人有离职风险，
// 招募广告预计每晚来几个人。口径和 sim 的 rules::retention 一致，数值来自 tables.retention。

import type { State } from "../api/gen";
import type { Tables } from "./tables";

type RT = Pick<Tables, "retention">;

/** 有收入记录的司机的平均时薪；一个都没有时返回 null（还没跑过夜）。 */
export function fleetHourly(st: State): number | null {
  const xs = st.drivers.map((d) => d.incomeEma ?? 0).filter((v) => v > 0);
  return xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : null;
}

export function fleetIdle(st: State): number | null {
  const xs = st.drivers.filter((d) => (d.incomeEma ?? 0) > 0).map((d) => d.idleEma ?? 0);
  return xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : null;
}

/** 招募广告投放期间预计每晚来几个人（没有收入记录时按城市预期估）。 */
export function recruitPerNight(st: State, t: RT): number {
  const r = t.retention;
  const h = fleetHourly(st) ?? r.expectHourly;
  const p = Math.min(r.recruitPMax, Math.max(0, (r.recruitBaseP * h) / r.expectHourly));
  return r.recruitTries * p;
}

export interface RetentionView {
  /** 一行车队概况：时薪 vs 预期 · 空驶率 · 离职风险人数。 */
  line: string;
  tone: "good" | "warn" | "bad" | "plain";
  atRisk: number;
  recruitCost: number;
  recruitNights: number;
  recruitLeft: number;
  canRecruit: boolean;
  /** 招募广告按钮下的一句说明。 */
  recruitHint: string;
}

export function retentionView(st: State, t: RT): RetentionView {
  const r = t.retention;
  const h = fleetHourly(st);
  const idle = fleetIdle(st);
  const atRisk = st.drivers.filter((d) => d.morale < r.riskMorale).length;
  const parts: string[] = [];
  let tone: RetentionView["tone"] = "plain";
  if (h === null) {
    parts.push(`城市预期时薪 ¥${Math.round(r.expectHourly)}/小时，跑完第一晚看车队的数`);
  } else {
    parts.push(`车队时薪 ¥${Math.round(h)}/小时（城市预期 ¥${Math.round(r.expectHourly)}）`);
    tone = h >= r.expectHourly ? "good" : h >= r.expectHourly * 0.8 ? "warn" : "bad";
  }
  if (idle !== null) {
    parts.push(`空驶率 ${Math.round(idle * 100)}%`);
    if (idle > r.idleTol && tone === "good") tone = "warn";
  }
  if (atRisk > 0) {
    parts.push(`${atRisk} 人有离职风险`);
    if (tone !== "bad") tone = "warn";
  }
  const left = st.recruitLeft ?? 0;
  const full = left + r.recruitNights > r.recruitMaxLeft;
  const per = recruitPerNight(st, t);
  const recruitHint = full
    ? `招募广告还要投 ${left} 晚，排满了`
    : `投 ${r.recruitNights} 晚，按现在的时薪预计每晚来 ${per.toFixed(1)} 人` + (left > 0 ? `（还剩 ${left} 晚在投）` : "");
  return {
    line: parts.join(" · "),
    tone,
    atRisk,
    recruitCost: r.recruitCost,
    recruitNights: r.recruitNights,
    recruitLeft: left,
    canRecruit: !full && st.cash >= r.recruitCost,
    recruitHint,
  };
}
