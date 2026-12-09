import type { Snapshot } from "../core/api/gen";

/**
 * 夜里派单热度 0..1：在途单越多、空闲司机越少越热。
 * 热度 = clamp(在途单数 / 司机数 × 0.7 + (1 − 空闲司机比例) × 0.3)。
 */
export function heatOf(s: Snapshot): number {
  const drivers = s.drivers.length;
  if (drivers === 0) return 0;
  const inFlight = s.orders.filter((o) => o.state !== "done" && o.state !== "lost").length;
  const idle = s.drivers.filter((d) => d.state === "idle").length;
  const h = (inFlight / drivers) * 0.7 + (1 - idle / drivers) * 0.3;
  return Math.min(1, Math.max(0, h));
}
