// 经营「调度」页的视图模型：派单策略四选一、商圈溢价上限。选项和说明都来自 sim 的 tables_json。
import type { State } from "../api/gen";
import type { Tables } from "./tables";

export interface DispatchPanelView {
  strategies: { key: string; n: string; d: string; active: boolean }[];
  caps: { pct: number; label: string; active: boolean }[];
  note: string;
}

export function dispatchPanelView(st: State, tables: Pick<Tables, "dispatch">): DispatchPanelView {
  const t = tables.dispatch;
  const cur = Math.round((st.surgeCap ?? t.surgeCapDefault) * 100);
  return {
    strategies: t.strategies.map((s) => ({ ...s, active: s.key === (st.dispatchStrategy ?? "nearest") })),
    caps: t.surgeCapOptions.map((c) => {
      const pct = Math.round(c * 100);
      return { pct, label: pct === 100 ? "关" : `×${c.toFixed(1)}`, active: pct === cur };
    }),
    note: `商圈单子堆起来、附近没空车时，小周会按档位加价：贵了会劝走一部分客人，也会把附近的空车吸过去。在岗满 ${t.starveMinHours} 小时却不到 ${t.starveTrips} 单的司机，收工会不痛快。`,
  };
}
