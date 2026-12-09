// 经营 / 采购的首页卡片与详情页返回栏。卡片摘要由 st / tables 现算，客户端不存副本。

import type { State } from "../core/api/gen";
import { dispatchPanelView } from "../core/day/dispatchView";
import { ledgerPanelView } from "../hud/ledgerPanel";
import { procureView } from "../core/day/procureView";
import { competitionView } from "../core/day/competitionView";
import { caseBacklog, effectiveFarePlan, nightFixedCost, systemFeeEstimate, type Tables } from "../core/day/tables";
import type { PixelIconName } from "../../../../platform/web/src/ui/icons";
import { COLOR, FONT } from "../../../../platform/web/src/ui/theme";
import type { UiNode } from "../../../../platform/web/src/ui/layout";
import { fmtYuan } from "./format";
import { MANAGE_SUBS } from "./manage";
import { SHOP_SUBS } from "./procure";

export interface HubCard {
  title: string;
  summary: string;
  icon?: PixelIconName;
}

/** 战报页签（tab 2）的卡片；顺序与 reportBody 的下标一致。做完一块加一张。 */
export const REPORT_SUBS = ["经营走势", "昨晚热力图", "商圈口碑", "财报", "平台与联盟", "服务商合同", "同行与威胁", "设置"] as const;

function platformSummary(st: State): string {
  const phase = st.platformPhase === "subsidy" ? "万象补贴期" : st.platformPhase === "ebb" ? "万象退潮期" : "万象未进城";
  const allies = (st.rivals ?? []).filter((r) => r.allied && !r.acquired).length;
  const signed = (st.contracts ?? []).map((c) => c.key).join("、");
  return `${phase} · ${signed ? `已签：${signed}` : "未签服务商合同"} · 盟友 ${allies} 家`;
}

/** 服务商合同卡的摘要：签了几份、当前档位；没签就写开放时间。 */
function contractSummary(st: State): string {
  const signed = st.contracts ?? [];
  if (signed.length === 0) return "快马江城六年七月二十八日起开放签约：三笔固定费、保证金、月度考核";
  return signed.map((c) => `${c.key} · 档位 ${c.tier + 1} · 本月完单 ${c.month.done}`).join(" / ");
}

/** 首页卡片：tab 0 经营、tab 1 采购、tab 2 战报；顺序与详情页下标一致。 */
export function hubCards(tab: number, st: State, tables: Tables, extra: { company?: string | null } = {}): HubCard[] {
  if (tab === 2) {
    const lv = ledgerPanelView(st);
    const margin = lv.report.find((r) => r.key === "margin");
    const wait = "跑完第一晚后出现";
    return [
      { title: REPORT_SUBS[0], icon: "chart", summary: lv.empty ? wait : `最近 ${lv.trends[0]?.points.length ?? 0} 晚 · ${lv.trends.length} 项走势` },
      { title: REPORT_SUBS[1], icon: "radar", summary: lv.empty ? wait : lv.heat ? "昨晚分小时、分商圈的下单热度" : "昨晚没有下单" },
      { title: REPORT_SUBS[2], icon: "star", summary: lv.empty ? wait : `${lv.zones.length} 个商圈有单` },
      { title: REPORT_SUBS[3], icon: "scroll", summary: lv.empty ? wait : `${lv.reportCols[0]} 订单毛利 ${fmtYuan(margin?.cols[0] ?? 0)}` },
      { title: REPORT_SUBS[4], icon: "hawk", summary: platformSummary(st) },
      { title: REPORT_SUBS[5], icon: "scroll", summary: contractSummary(st) },
      { title: REPORT_SUBS[6], icon: "trophy", summary: `${competitionView(st, tables).badge} · 对手 ${competitionView(st, tables).rivals.length} 家` },
      { title: REPORT_SUBS[7], icon: "gear", summary: `公司名：${extra.company || "未命名公司"}` },
    ];
  }
  if (tab === 0) {
    const on = tables.ops.filter((o) => st.ops[o.key]).length;
    const d = dispatchPanelView(st, tables);
    const strat = d.strategies.find((s) => s.active)?.n ?? "";
    const cap = d.caps.find((c) => c.active)?.label ?? "关";
    const focusN = (st.focus ?? []).length;
    return [
      { title: MANAGE_SUBS[0], icon: "horn", summary: `已开 ${on} / ${tables.ops.length} 项 · 今晚固定开销 ${fmtYuan(nightFixedCost(st, tables))} · 系统费约 ${fmtYuan(systemFeeEstimate(st, tables))}` },
      { title: MANAGE_SUBS[1], icon: "radar", summary: `${strat} · 溢价上限 ${cap}${focusN > 0 ? ` · 重点商圈 ${focusN} 个` : ""}` },
      { title: MANAGE_SUBS[2], icon: "coin", summary: effectiveFarePlan(st, tables).n },
    ];
  }
  const v = procureView(st, tables);
  const owned = (items: { owned: boolean }[]) => `已买 ${items.filter((i) => i.owned).length} / ${items.length} 件`;
  return [
    { title: SHOP_SUBS[0], icon: "station", summary: `${owned(v.systems)} · 司管 ${st.staff.managers} 人 · 客服 ${st.staff.cs} 人${caseBacklog(st) > 0 ? ` · 积压 ${caseBacklog(st)} 件` : ""}` },
    { title: SHOP_SUBS[1], icon: "shop", summary: owned(v.equipment) },
    { title: SHOP_SUBS[2], icon: "ebike", summary: `${v.driverCount} 名司机 · 新手 ${v.novices.count} / 老手 ${v.veterans.count}` },
  ];
}

/** 首页：每张卡一个入口，id 为 `hub-${i}`。 */
export function hubBody(cards: HubCard[], onOpen: (i: number) => void): UiNode[] {
  return cards.map((c, i) => ({
    id: `hub-${i}`,
    dir: "col",
    gap: 4,
    pad: 16,
    onTap: () => onOpen(i),
    style: { look: "secondary" },
    children: [
      { dir: "row", align: "center", gap: 8, children: [
        ...(c.icon ? [{ w: 18, h: 18, icon: c.icon } as UiNode] : []),
        { text: c.title, grow: 1, style: { color: COLOR.amber, size: 18, font: FONT.disp } },
        { text: "›", style: { color: COLOR.dim, size: 22 } },
      ] },
      { text: c.summary, maxLines: 3, style: { color: COLOR.dim, size: 13 } },
    ],
  } as UiNode));
}

/** 详情页顶部：返回键（id `back`）+ 标题。 */
/** 返回按钮的宽度；标题右边留同样宽度的空位，标题才是真正居中的。 */
const BACK_W = 64;

export function backBar(title: string, onBack: () => void): UiNode {
  return {
    id: "backbar",
    dir: "row",
    pad: 8,
    gap: 8,
    align: "center",
    z: 1,
    style: { fill: COLOR.ink },
    children: [
      // 靠左的窄返回按钮（高 36、字号 13，文字上下居中）
      { id: "back", text: "‹ 返回", w: BACK_W, h: 36, pad: 7, onTap: onBack, style: { look: "secondary", color: COLOR.text, size: 13, font: FONT.disp, textAlign: "center" } },
      { id: "back-title", text: title, grow: 1, maxLines: 1, style: { color: COLOR.amber, size: 18, font: FONT.disp, textAlign: "center" } },
      { w: BACK_W }, // 占位：和左边的返回按钮等宽，让标题居中
    ],
  };
}
