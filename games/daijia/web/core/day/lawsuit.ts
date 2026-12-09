// 跨周官司（W4/DS-217）：白天调度员对话框里的「官司进行中」提示与三选一。
// 文案和按钮都来自存档里的 State.lawsuits（sim 是唯一来源）。

import type { State } from "../api/gen";
import type { DialogItem } from "../dialog";
import type { Tables } from "./tables";

const fmt = (n: number) => "¥" + Math.round(n).toLocaleString("en-US");

export type LawsuitChoice = 0 | 1 | 2;

/** 和解金额（与 sim 的 rules::lawsuit::settle_amount 一致，比例来自规则表）。 */
export function settleAmount(claim: number, tables: Tables): number {
  return Math.round(claim * tables.lawsuit.settleShare);
}

/** 律师费（来自规则表）。 */
export function lawyerFee(tables: Tables): number {
  return tables.lawsuit.lawyerFee;
}

/**
 * 每场还没选策略的官司一条对话框：
 * 三个按钮分别对应请律师 / 和解 / 硬扛（sim 的 Lawsuit choice 0/1/2）。
 */
export function buildLawsuitDialogItems(
  st: State,
  onChoose: (choice: LawsuitChoice) => void,
  tables: Tables,
): DialogItem[] {
  const items: DialogItem[] = [];
  const fee = lawyerFee(tables);
  for (const l of st.lawsuits ?? []) {
    if (l.strategy) continue;
    const days = Math.max(1, l.verdictDay - st.day);
    const layerNote =
      l.layers > 1 ? "这单还是万象平台多层转来的，最说不清。" : "";
    items.push({
      id: `lawsuit-${l.filedDay}-${l.driver}-${l.claim}`,
      kind: "decision",
      urgent: true,
      text:
        `老板，${l.driver} 那起伤人事故，伤者把公司告了：索赔 ${fmt(l.claim)}，` +
        `${days} 天后开庭。法院看的是雇佣关系——咱们管排班管派单，很难撇清。` +
        `${layerNote}你定：`,
      primaryLabel: `请律师 ${fmt(fee)}`,
      secondaryLabel: `和解 ${fmt(settleAmount(l.claim, tables))}`,
      tertiaryLabel: "硬扛",
      defaultHint: "不选就按庭外和解处理",
      onPrimary: () => onChoose(0),
      onSecondary: () => onChoose(1),
      onTertiary: () => onChoose(2),
    });
  }
  return items;
}

/** 已经选了策略、还在等开庭的官司（只做提示，不再占对话框）。 */
export function pendingLawsuitLines(st: State): string[] {
  return (st.lawsuits ?? [])
    .filter((l) => l.strategy)
    .map((l) => {
      const days = Math.max(1, l.verdictDay - st.day);
      const how =
        l.strategy === "lawyer" ? "请了律师" : l.strategy === "settle" ? "在谈和解" : "准备硬扛";
      return `${l.driver} 那起官司${how}，${days} 天后开庭。`;
    });
}
