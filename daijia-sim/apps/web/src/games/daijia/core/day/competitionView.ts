// 「同行与威胁」页的视图模型（纯函数，网页版威胁情报面板 + 对手卡片的逻辑，小游戏共用）。
// 威胁度档位、可收购现金线都来自 sim 的 tables_json（tables.threat / tables.alliance），这里不留副本。

import type { State } from "../api/gen";
import type { Tables } from "./tables";

export type ThreatLevel = "low" | "mid" | "high";

export interface RivalCardView {
  id: string;
  name: string;
  styleName: string;
  share: string;
  drivers: string;
  /** 现金：够低就是「快撑不住」（可收购），否则「充足」。 */
  cash: { text: string; tone: "good" | "bad" };
  status: { text: string; tone: "war" | "cool" | "plain" };
}

export interface CompetitionView {
  level: ThreatLevel;
  /** 顶部一句话：「威胁 中 · 12%」。 */
  badge: string;
  threatPct: string;
  levelText: string;
  playerShare: string;
  hint: string;
  rivals: RivalCardView[];
  news: string[];
}

const STYLE_NAME: Record<string, string> = { price: "价格屠夫", merchant: "商户关系户", service: "服务口碑派" };

export function competitionView(st: State, tables: Pick<Tables, "threat" | "alliance">): CompetitionView {
  const threat = st.threat ?? 0;
  const level: ThreatLevel = threat >= tables.threat.target ? "high" : threat >= tables.threat.watch ? "mid" : "low";
  const label = level === "high" ? "高" : level === "mid" ? "中" : "低";
  const levelText = level === "high" ? "高 · 对手会针对你出招" : level === "mid" ? "中 · 对手开始关注" : "低 · 暂时安全";
  const rivals = (st.rivals ?? [])
    .filter((r) => !r.acquired && !r.retired)
    .map((r): RivalCardView => {
      const broke = r.cash <= tables.alliance.acquireCashThreshold;
      return {
        id: r.id,
        name: r.name,
        styleName: STYLE_NAME[r.style] ?? "同行",
        share: `${(r.share * 100).toFixed(1)}%`,
        drivers: `${r.drivers} 人`,
        cash: broke ? { text: "快撑不住", tone: "bad" } : { text: "充足", tone: "good" },
        status: r.inPriceWar
          ? { text: `正在价格战（第 ${r.priceWarDays} 晚）`, tone: "war" }
          : r.priceWarCooldown > 0
            ? { text: `休战中（余 ${r.priceWarCooldown} 晚）`, tone: "cool" }
            : { text: "未开战", tone: "plain" },
      };
    });
  return {
    level,
    badge: `威胁 ${label} · ${Math.round(threat * 100)}%`,
    threatPct: `${(threat * 100).toFixed(1)}%`,
    levelText,
    playerShare: `${((st.playerShare ?? 0) * 100).toFixed(1)}%`,
    hint: "单量份额越高、排名越靠前，同城对手和万象对你的敌意越强。威胁度到高档后，对手出招会盯准你最赚钱的商圈，并重金挖拔尖司机。",
    rivals,
    news: (st.rivalNews ?? []).slice(0, 5),
  };
}
