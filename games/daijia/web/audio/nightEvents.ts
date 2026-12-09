import type { Snapshot } from "../core/api/gen";
import type { AudioEvent, SfxId } from "./types";

const ALARM_DEC = new Set(["accident", "hurt"]);
const WARN_DEC = new Set(["breakdown", "rude", "lateCare"]);

/** 单均进账 30 元以下算 0，200 元以上算 1。 */
function fareLevel(avg: number): number {
  return Math.min(1, Math.max(0, (avg - 30) / 170));
}

/** 把夜里相邻两帧快照的差别翻译成声音事件（纯函数，不碰 AudioContext）。 */
export function diffSnapshots(prev: Snapshot | null, cur: Snapshot): AudioEvent[] {
  const out: AudioEvent[] = [];
  const sfx = (id: SfxId, level?: number) =>
    out.push(level === undefined ? { type: "sfx", id } : { type: "sfx", id, level });

  if (!prev || prev.wx !== cur.wx) out.push({ type: "weather", wx: cur.wx });
  if (!prev) return out;

  const known = new Set(prev.orders.map((o) => o.id));
  for (const o of cur.orders) {
    if (known.has(o.id)) continue;
    sfx(o.kind === "vip" ? "orderNewVip" : o.kind === "long" ? "orderNewLong" : "orderNew");
  }

  if (cur.done > prev.done) {
    const n = cur.done - prev.done;
    sfx("orderDone", fareLevel((cur.cash - prev.cash) / n));
  }
  if (cur.lost > prev.lost) sfx("orderLost");

  if (cur.dec && !prev.dec) {
    sfx("decision");
    if (ALARM_DEC.has(cur.dec.k)) sfx("alarm");
    else if (WARN_DEC.has(cur.dec.k)) sfx("warn");
  } else if (cur.dec && prev.dec && cur.dec.leftMin <= 5 && Math.ceil(cur.dec.leftMin) < Math.ceil(prev.dec.leftMin)) {
    sfx("decisionTick");
  }

  if (!prev.dueEnd && cur.dueEnd) sfx("dueEnd");
  return out;
}
