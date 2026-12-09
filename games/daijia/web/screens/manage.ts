// 经营页签的内容：活动（运营手段开关）/ 调度（派单策略、溢价上限）/ 价格方案。
// 数据和说明照网页版「经营」面板（hud/panels.ts 的 renderOpsPanel、hud/dispatchPanel.ts、main.ts 的价格方案页）。

import type { Command, State } from "../core/api/gen";
import { dispatchPanelView } from "../core/day/dispatchView";
import { effectiveFarePlan, farePlanExamples, fareTierText, nightFixedCost, systemFeeEstimate, caseBacklog, cashRunway, type Tables } from "../core/day/tables";
import { lockStageTxt, unlockCh } from "../core/day/unlock";
import { COLOR, FONT, LABEL_BG } from "../../../../platform/web/src/ui/theme";
import { choiceCard, segmented, toggleRow } from "../../../../platform/web/src/ui/widgets";
import type { UiNode } from "../../../../platform/web/src/ui/layout";
import { fmtYuan } from "./format";

export const MANAGE_SUBS = ["活动", "调度", "价格方案"] as const;

export interface ManageActions {
  /** 发一条白天命令（经营页的命令都不需要买前确认）。 */
  onCmd: (cmd: Command) => void;
}

const section = (title: string): UiNode => ({ text: title, pad: 6, style: { fill: LABEL_BG, color: COLOR.amber, size: 16, font: FONT.disp } });
const note = (text: string): UiNode => ({ text, maxLines: 6, pad: 6, style: { fill: LABEL_BG, color: COLOR.dim, size: 12 } });

export function manageBody(st: State, tables: Tables, sub: number, act: ManageActions): UiNode[] {
  if (sub === 1) return dispatchBody(st, tables, act);
  if (sub === 2) return priceBody(st, tables, act);
  return opsBody(st, tables, act);
}

function planInfo(st: State, tables: Tables): UiNode {
  const plan = effectiveFarePlan(st, tables);
  return {
    dir: "col",
    gap: 3,
    pad: 12,
    style: { look: "panel" },
    children: [
      { text: `当前价格方案：${plan.n}`, style: { color: COLOR.text, size: 15, font: FONT.disp } },
      { text: `${fareTierText(plan, tables)} · 含 ${plan.baseKm}km，超程每 ${plan.blockKm}km +¥${plan.blockFee}`, maxLines: 4, style: { color: COLOR.dim, size: 12 } },
    ],
  };
}

function opsBody(st: State, tables: Tables, act: ManageActions): UiNode[] {
  const recSum = (st.receivables ?? []).reduce((a, r) => a + r.amount, 0);
  const depSum = st.drivers.reduce((a, d) => a + (d.deposit ?? 0), 0);
  const rwNights = cashRunway(st, tables);
  const rwWarn = rwNights < tables.cashRunwayWarnNights;
  const backlog = caseBacklog(st);
  const overview: UiNode = {
    dir: "col",
    gap: 4,
    pad: 12,
    style: { look: "panel" },
    children: [
      { text: "经营看板速览", style: { color: COLOR.amber, size: 15, font: FONT.disp } },
      {
        text: `现金能撑 ${rwNights >= 99 ? "99+" : rwNights} 晚 · 应收账款 ${fmtYuan(recSum)} · 押金池 ${fmtYuan(depSum)}`,
        maxLines: 3,
        style: { color: rwWarn ? COLOR.red : COLOR.text, size: 12 },
      },
      {
        text: `在册司机 ${st.drivers.length} 人 · 司管 ${st.staff.managers} / 客服 ${st.staff.cs}${backlog > 0 ? ` · 案件积压 ${backlog} 件` : ""}`,
        maxLines: 2,
        style: { color: backlog > 0 ? COLOR.amber : COLOR.dim, size: 12 },
      },
    ],
  };
  const out: UiNode[] = [overview, planInfo(st, tables)];
  const sorted = [...tables.ops].sort((a, b) => unlockCh(tables, "ops", a.key) - unlockCh(tables, "ops", b.key));
  for (const op of sorted) {
    const reqCh = unlockCh(tables, "ops", op.key);
    const on = !!st.ops[op.key];
    const unlocked = st.ch + 1 >= reqCh || on;
    const isPartner = op.key === "partner_food" || op.key === "partner_night";
    const partner: "food" | "night" = op.key === "partner_night" ? "night" : "food";
    // 餐饮和酒吧的返佣各设各的：旧档没有酒吧档位时沿用原来共用的那个
    const rebateIdx = partner === "night" ? (st.partnerRebateNight ?? st.partnerRebate ?? 0) : (st.partnerRebate ?? 0);
    const feeText = isPartner
      ? `每单返店家 ¥${tables.partnerRebates[rebateIdx] ?? tables.partnerRebates[0]}`
      : op.fixed
        ? `¥${op.fixed}/晚`
        : op.cost ?? "按单计费";
    out.push(
      toggleRow({
        id: `op-${op.key}`,
        title: op.n,
        desc: `${op.d} · ${feeText}`,
        on,
        lockedText: unlocked ? undefined : lockStageTxt(reqCh),
        onTap: () => act.onCmd({ type: "toggleOp", key: op.key }),
      }),
    );
    // 返佣档位：签了才出现，紧跟在各自的签约行下面
    if (unlocked && isPartner && on) {
      out.push(
        {
          dir: "col",
          gap: 6,
          pad: 10,
          style: { fill: COLOR.panel2 },
          children: [
            note(`${partner === "night" ? "酒吧KTV" : "餐饮酒楼"}每单返佣：返得多，店家叫单多，每单毛利薄`),
            segmented({
              id: `rebate-${partner}`,
              options: tables.partnerRebates.map((yen, i) => ({ label: `¥${yen}/单`, active: rebateIdx === i })),
              onPick: (i) => act.onCmd({ type: "setPartnerRebate", i, partner }),
            }),
          ],
        },
      );
    }
  }
  out.push({ id: "fixed-foot", text: `今晚固定开销 ${fmtYuan(nightFixedCost(st, tables))}（含司管、客服工资）· 系统服务费约 ${fmtYuan(systemFeeEstimate(st, tables))}`, pad: 10, style: { look: "panel", color: COLOR.text, size: 14 } });
  return out;
}

function dispatchBody(st: State, tables: Tables, act: ManageActions): UiNode[] {
  const v = dispatchPanelView(st, tables);
  const focus = st.focus ?? [];
  const toggleFocus = (slot: number) => {
    const next = focus.includes(slot) ? focus.filter((x) => x !== slot) : [...focus, slot].slice(-2);
    act.onCmd({ type: "setFocus", slots: next });
  };
  return [
    section("派单策略"),
    ...v.strategies.map((s) =>
      choiceCard({ id: `strat-${s.key}`, title: s.n, desc: s.d, active: s.active, onTap: () => act.onCmd({ type: "setDispatchStrategy", key: s.key }) }),
    ),
    section("商圈溢价上限"),
    segmented({
      id: "cap",
      options: v.caps.map((c) => ({ label: c.label, active: c.active })),
      onPick: (i) => act.onCmd({ type: "setSurgeCap", pct: v.caps[i]!.pct }),
    }),
    note(v.note),
    section(`重点蹲守商圈（已选 ${focus.length}/2）`),
    note("勾选最多 2 个重点商圈：空闲司机优先往这几个地方集结蹲单，减少高热区丢单。"),
    ...tables.venueNames.map(([, name], slot) =>
      choiceCard({
        id: `focus-${slot}`,
        title: name,
        desc: focus.includes(slot) ? "已设为重点蹲守商圈（点此取消）" : "点此设为重点蹲守商圈",
        active: focus.includes(slot),
        onTap: () => toggleFocus(slot),
      }),
    ),
  ];
}

function priceBody(st: State, tables: Tables, act: ManageActions): UiNode[] {
  const active = effectiveFarePlan(st, tables);
  return [
    section("价格方案"),
    note(fareTierText(active, tables)),
    ...tables.farePlans.map((p, i) => {
      const ex = farePlanExamples(p, tables);
      return choiceCard({
        id: `plan-${i}`,
        title: p.n,
        desc: `起步 ¥${p.base.join("/")} · ${ex.shortText} / ${ex.longText}`,
        active: (st.farePlan ?? 1) === i,
        onTap: () => act.onCmd({ type: "setFarePlan", i }),
      });
    }),
  ];
}
