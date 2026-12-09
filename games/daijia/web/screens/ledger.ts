// 战报页签的「账本」页（画布版）：近几晚的走势（柱状图）、昨晚分小时的商圈热力图、各商圈口碑、财报。
// 数据来自 hud/ledgerPanel.ts 的 ledgerPanelView（纯函数，网页版共用）。

import type { HeatView, LedgerPanelView, ReportRow, TrendView, ZoneRepRow } from "../hud/ledgerPanel";
import { COLOR, FONT, LABEL_BG } from "../../../../platform/web/src/ui/theme";
import type { UiNode } from "../../../../platform/web/src/ui/layout";
import { fmtYuan } from "./format";

const section = (title: string): UiNode => ({ text: title, pad: 6, style: { fill: LABEL_BG, color: COLOR.amber, size: 16, font: FONT.disp } });
const note = (text: string, color: string = COLOR.dim): UiNode => ({ text, maxLines: 6, pad: 6, style: { fill: LABEL_BG, color, size: 12 } });

/** 一条走势：标题、最近一晚的值、说明、柱状图（每晚一根；没数据的晚上留空）。 */
function trendCard(t: TrendView): UiNode {
  const vals = t.points.map((p) => p.v).filter((v): v is number => v !== null);
  const lo = Math.min(0, ...vals);
  const hi = Math.max(1e-9, ...vals);
  const H = 44;
  // 柱宽：可用宽度大约 300 逻辑像素，按晚数平分，限制在 4–18 之间（晚数少时不要宽得像色块）
  const barW = Math.max(4, Math.min(18, Math.floor((300 - 3 * Math.max(0, t.points.length - 1)) / Math.max(1, t.points.length))));
  const bars: UiNode[] = t.points.map((p, i) => {
    const h = p.v === null ? 0 : Math.max(2, Math.round(((p.v - lo) / (hi - lo)) * H));
    return { id: `trend-${t.key}-bar-${i}`, w: barW, h, style: { fill: p.v !== null && p.v < 0 ? COLOR.red : COLOR.amber } };
  });
  return {
    id: `trend-${t.key}`,
    dir: "col",
    gap: 4,
    pad: 12,
    style: { look: "panel" },
    children: [
      {
        dir: "row",
        gap: 8,
        align: "center",
        children: [
          { text: t.title, grow: 1, maxLines: 1, style: { color: COLOR.text, size: 14, font: FONT.disp } },
          { id: `trend-${t.key}-last`, text: t.last, style: { color: COLOR.green, size: 13, font: FONT.num } },
        ],
      },
      { text: t.desc, maxLines: 3, style: { color: COLOR.dim, size: 11 } },
      { dir: "row", gap: 3, h: H, align: "end", children: bars.length ? bars : [{ w: 4, h: 2 }] },
    ],
  };
}

/** 热力图：行 = 商圈，列 = 小时，颜色深浅 = 下单数；下面一行行列出每小时的完单率 / 空驶率 / 在线时长。 */
function heatCard(h: HeatView): UiNode[] {
  const cell = (orders: number): UiNode => ({
    grow: 1,
    w: 0,
    h: 16,
    style: { fill: orders > 0 ? `rgba(255,176,46,${(0.15 + 0.85 * (orders / h.max)).toFixed(2)})` : COLOR.panel2 },
  });
  return [
    {
      id: "ledger-heat",
      dir: "col",
      gap: 2,
      pad: 10,
      style: { look: "panel" },
      children: [
        {
          dir: "row",
          gap: 2,
          children: [{ w: 56, text: "时", style: { color: COLOR.dim, size: 10 } }, ...h.hours.map((hh): UiNode => ({ grow: 1, w: 0, text: hh, style: { color: COLOR.dim, size: 10, textAlign: "center" } }))],
        },
        ...h.rows.map((r, i): UiNode => ({
          id: `ledger-heat-row-${i}`,
          dir: "row",
          gap: 2,
          align: "center",
          children: [{ w: 56, text: r.zone, maxLines: 1, style: { color: COLOR.text, size: 11 } }, ...r.cells.map((c) => cell(c.orders))],
        })),
      ],
    },
    note("颜色越深，那个小时那个商圈的下单越多。"),
    {
      id: "ledger-hourly",
      dir: "col",
      gap: 3,
      pad: 10,
      style: { fill: COLOR.panel2 },
      children: h.hourly.map((x): UiNode => ({ text: `${x.label} 点　完单 ${x.done}　空驶 ${x.idle}　在线 ${x.online} 小时`, maxLines: 1, style: { color: COLOR.text, size: 11 } })),
    },
  ];
}

const toneColor = (t: ZoneRepRow["tone"]) => (t === "good" ? COLOR.green : t === "bad" ? COLOR.red : COLOR.dim);

function zonesCard(rows: ZoneRepRow[]): UiNode {
  return {
    id: "ledger-zones",
    dir: "col",
    gap: 6,
    pad: 12,
    style: { look: "panel" },
    children: rows.map((z, i): UiNode => ({
      id: `ledger-zone-${i}`,
      dir: "col",
      gap: 1,
      children: [
        {
          dir: "row",
          gap: 8,
          children: [
            { text: z.zone, grow: 1, maxLines: 1, style: { color: COLOR.text, size: 13, font: FONT.disp } },
            { text: `★${z.rep.toFixed(2)}`, style: { color: COLOR.amber, size: 12, font: FONT.num } },
            { text: `明晚新单 ${z.effect}`, style: { color: toneColor(z.tone), size: 12 } },
          ],
        },
        { text: `昨晚 下单 ${z.orders}　丢单 ${z.lost}　等车 ${z.wait}　服务分 ${z.score}`, maxLines: 2, style: { color: COLOR.dim, size: 11 } },
      ],
    })),
  };
}

const cellText = (r: ReportRow, v: number): string => (r.count ? String(Math.round(v)) : r.out ? "-" + fmtYuan(Math.abs(v)).replace("-", "") : fmtYuan(v));

function reportCard(cols: string[], rows: ReportRow[], id = "ledger-report"): UiNode {
  const colW = 78;
  return {
    id,
    dir: "col",
    gap: 5,
    pad: 10,
    style: { look: "panel" },
    children: [
      { dir: "row", gap: 4, children: [{ grow: 1, w: 0, text: "" }, ...cols.map((c): UiNode => ({ w: colW, text: c, maxLines: 1, style: { color: COLOR.dim, size: 10, textAlign: "right" } }))] },
      ...rows.map((r): UiNode => ({
        id: `${id}-${r.key}`,
        dir: "row",
        gap: 4,
        children: [
          { grow: 1, w: 0, text: r.name, maxLines: 2, style: { color: r.strong ? COLOR.amber : COLOR.text, size: 11 } },
          ...r.cols.map((v): UiNode => ({ w: colW, text: cellText(r, v), maxLines: 1, style: { color: r.out || v < 0 ? COLOR.red : r.strong ? COLOR.amber : COLOR.text, size: 11, font: FONT.num, textAlign: "right" } })),
        ],
      })),
    ],
  };
}

/** 账本拆成四页，每页只出自己那一块，进哪页才排哪页（以前一整页 270 多个节点，滚动时整页重排）。 */
export type LedgerKind = "trend" | "heat" | "zones" | "report";

export function ledgerPage(kind: LedgerKind, v: LedgerPanelView): UiNode[] {
  if (v.empty) return [{ id: "ledger-empty", text: v.scope, maxLines: 4, pad: 6, style: { fill: LABEL_BG, color: COLOR.dim, size: 14 } }];
  const none = (text: string): UiNode[] => [{ id: "ledger-none", text, maxLines: 3, pad: 6, style: { fill: LABEL_BG, color: COLOR.dim, size: 14 } }];
  if (kind === "trend") return v.trends.length ? [note(v.scope), ...v.trends.map(trendCard)] : none("还没有走势数据。");
  if (kind === "heat") return v.heat ? [note(v.scope), ...heatCard(v.heat)] : none("昨晚没有下单，没有热力图。");
  if (kind === "zones") return v.zones.length ? [note("按口碑从低到高排，先看哪儿出了问题。"), zonesCard(v.zones)] : none("昨晚哪个商圈都没有单。");
  if (!v.report.length) return none("还没有财报。");
  const out: UiNode[] = [note(v.scope), reportCard(v.reportCols, v.report)];
  if (v.cashRows.length) {
    out.push(section("全盘现金流"), reportCard(v.reportCols, v.cashRows, "ledger-cash"), note(v.cashNote));
  }
  return out;
}
