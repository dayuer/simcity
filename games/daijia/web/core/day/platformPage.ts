// 「平台与联盟」页的视图模型（纯函数，网页版面板的逻辑搬出来给小游戏用）：万象出行阶段、连横渠道、合纵结盟与收购。
// 价格、门槛、完单率都来自 sim 的 tables_json（tables.channels / tables.alliance），这里不留副本。

import type { State } from "../api/gen";
import { acquireCost, allianceGate, allyDoneRate, channelGate } from "./platform";
import type { Tables } from "./tables";

export interface ChannelRow {
  key: string;
  name: string;
  desc: string;
  cost: number;
  signed: boolean;
  /** 能点「签约」：已解锁、没签过、钱够。 */
  canSign: boolean;
}

export interface RivalRow {
  id: string;
  name: string;
  desc: string;
  acquired: boolean;
  allied: boolean;
  /** 能点「结盟」：已解锁、钱够。 */
  canAlly: boolean;
  /** 现金够低、可以收购（显示收购按钮）。 */
  showAcquire: boolean;
  acquireCost: number;
  /** 能点「收购」：已解锁、钱够。 */
  canAcquire: boolean;
}

export interface PlatformPageView {
  phaseTitle: string;
  phaseDesc: string;
  news: string[];
  channelHint: string | null;
  channels: ChannelRow[];
  allianceHint: string | null;
  allianceFee: number;
  rivals: RivalRow[];
}

type T = Pick<Tables, "channels" | "alliance">;

export function platformPageView(st: State, tables: T): PlatformPageView {
  const al = tables.alliance;
  const chGate = channelGate(st, tables);
  const alGate = allianceGate(st, tables);
  const signed = new Set(st.channelPartners ?? []);
  const phase = st.platformPhase;
  return {
    phaseTitle: phase === "subsidy" ? "万象出行 · 补贴期" : phase === "ebb" ? "万象出行 · 退潮期" : "万象出行 · 尚未进城",
    phaseDesc:
      phase === "subsidy"
        ? "补贴发券中：散客单下降 20–40%，保底时薪挖角司机。"
        : phase === "ebb"
          ? "补贴退潮：平台抽成上调，散客单与司机商户正在回流。"
          : "预计第 8 周（第 50 晚）进军江城，提前布局连横 / 合纵。",
    news: (st.platformNews ?? []).slice(0, 2),
    channelHint: chGate.unlocked ? null : `渠道合作未解锁：${chGate.hint}`,
    channels: tables.channels.map((ch) => ({
      key: ch.key,
      name: ch.name,
      desc: `${ch.desc}（签约费 ¥${ch.cost}）`,
      cost: ch.cost,
      signed: signed.has(ch.key),
      canSign: chGate.unlocked && !signed.has(ch.key) && st.cash >= ch.cost,
    })),
    allianceHint: alGate.unlocked ? null : `结盟与收购未解锁：${alGate.hint}`,
    allianceFee: al.fee,
    rivals: (st.rivals ?? []).map((r) => {
      const showAcquire = !r.acquired && r.cash <= al.acquireCashThreshold;
      const cost = acquireCost(r, tables);
      const done = Math.round(allyDoneRate(r.rating, tables) * 100);
      const desc = r.acquired
        ? "已被我司吞并收购，司机与商户合同已并入。"
        : r.allied
          ? `盟友中 · ★${(r.rating / 10).toFixed(1)} · 司机 ${r.drivers} 人 · 溢出单每晚最多接 ${r.drivers * al.overflowCapPerDriver} 张，完单约 ${done}%，分账 ${Math.round(al.overflowSplitRate * 100)}%`
          : `★${(r.rating / 10).toFixed(1)} · 现金 ¥${r.cash} · 司机 ${r.drivers} 人（结盟后完单约 ${done}%） · 签约 ${r.signedZones.length} 商圈${showAcquire ? "（现金流断裂，可收购！）" : `（现金 <= ¥${al.acquireCashThreshold} 可收购）`}`;
      return {
        id: r.id,
        name: `${r.name} · 份额 ${Math.round(r.share * 100)}%`,
        desc,
        acquired: r.acquired,
        allied: r.allied,
        canAlly: alGate.unlocked && st.cash >= al.fee,
        showAcquire,
        acquireCost: cost,
        canAcquire: alGate.unlocked && st.cash >= cost,
      };
    }),
  };
}
