// W6（DS-226）：万象大平台动态对话。连横渠道价、结盟费、收购价都来自 sim 配置（tables.channels / tables.alliance），这里不留副本。

import type { RivalCompany, State } from "../api/gen";
import type { DialogItem } from "../dialog";
import type { Tables } from "./tables";

/** 收购一家对手的价格（收购价取自 sim 配置：基础价 + 每个司机另算）。 */
export function acquireCost(r: RivalCompany, tables: Pick<Tables, "alliance">): number {
  return tables.alliance.acquireBaseCost + r.drivers * tables.alliance.acquirePerDriverCost;
}

/** 盟友接溢出单的完单率（和 sim 的 overflow_to_ally 同一公式；rating 是十分之一星）。 */
export function allyDoneRate(rating: number, tables: Pick<Tables, "alliance">): number {
  const a = tables.alliance;
  return Math.min(a.allyDoneMax, Math.max(a.allyDoneMin, a.allyDoneBase + (rating - 45) * a.allyDonePerTenth));
}

export interface AllianceGate {
  unlocked: boolean;
  /** 没解锁时的原因，例如「需要 用户 2500（当前 1911）、司机 10 人（当前 8）」。 */
  hint: string;
}

/** 万象是否已进城（进城前不出现联盟入口与万象动向）。 */
export function platformArrived(st: State): boolean {
  return st.platformPhase !== "preEntry";
}

function gate(st: State, minUsers: number, minDrivers: number): AllianceGate {
  const users = st.users;
  const drivers = st.drivers.length;
  if (!platformArrived(st)) return { unlocked: false, hint: "万象出行进城后开放" };
  const lacks: string[] = [];
  if (users < minUsers) lacks.push(`用户 ${minUsers}（当前 ${users}）`);
  if (drivers < minDrivers) lacks.push(`司机 ${minDrivers} 人（当前 ${drivers}）`);
  return lacks.length === 0 ? { unlocked: true, hint: "" } : { unlocked: false, hint: `需要 ${lacks.join("、")}` };
}

/** 合纵结盟与吞并的解锁状态（门槛取自 sim 配置，和 sim 的 alliance_unlocked 一致）。 */
export function allianceGate(st: State, tables: Pick<Tables, "alliance">): AllianceGate {
  return gate(st, tables.alliance.minUsers, tables.alliance.minDrivers);
}

/** 连横渠道合作的解锁状态（门槛比结盟更高，和 sim 的 channels_unlocked 一致）。 */
export function channelGate(st: State, tables: Pick<Tables, "alliance">): AllianceGate {
  return gate(st, tables.alliance.channelMinUsers, tables.alliance.channelMinDrivers);
}

export function buildPlatformDialogItems(
  st: State,
  onOpenPlatform: () => void,
): DialogItem[] {
  const items: DialogItem[] = [];
  if (st.platformPhase === "subsidy") {
    items.push({
      id: "platform-phase-subsidy",
      kind: "decision",
      urgent: true,
      speaker: "小周",
      text:
        "老板，万象出行正式进军江城了！他们正砸补贴发券，散客单掉得厉害，还开保底时薪挖咱们司机。" +
        "咱们要么接入万象拿导流单、签保险/银行/4S店/酒企连横，要么找小公司合纵结盟。",
      primaryLabel: "平台与联盟",
      secondaryLabel: "先稳住",
      onPrimary: onOpenPlatform,
    });
  } else if (st.platformPhase === "ebb") {
    items.push({
      id: "platform-phase-ebb",
      kind: "decision",
      speaker: "小周",
      text:
        "好消息，万象出行补贴退潮了！平台抽成上调，散客单和司机商户都在回流。" +
        "之前撑不住的同城小公司现金流见底了，可以看看能不能趁机吞并。",
      primaryLabel: "查看吞并/联盟",
      secondaryLabel: "知道了",
      onPrimary: onOpenPlatform,
    });
  }
  return items;
}
