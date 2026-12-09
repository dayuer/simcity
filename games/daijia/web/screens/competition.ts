// 战报页签的「同行与威胁」页（画布版）：威胁度、同城对手卡片、最近的战役与动态。纯展示，没有命令。

import type { State } from "../core/api/gen";
import { competitionView } from "../core/day/competitionView";
import type { Tables } from "../core/day/tables";
import { COLOR, FONT, LABEL_BG } from "../../../../platform/web/src/ui/theme";
import type { UiNode } from "../../../../platform/web/src/ui/layout";

const section = (title: string): UiNode => ({ text: title, pad: 6, style: { fill: LABEL_BG, color: COLOR.amber, size: 16, font: FONT.disp } });
const note = (text: string): UiNode => ({ text, maxLines: 6, pad: 6, style: { fill: LABEL_BG, color: COLOR.dim, size: 12 } });

export function competitionBody(st: State, tables: Tables): UiNode[] {
  const v = competitionView(st, tables);
  const tone = v.level === "high" ? COLOR.red : v.level === "mid" ? COLOR.amber : COLOR.green;
  const out: UiNode[] = [
    {
      id: "threat-card",
      dir: "col",
      gap: 4,
      pad: 12,
      style: { look: "panel" },
      children: [
        { text: "树大招风 · 威胁度", style: { color: COLOR.amber, size: 15, font: FONT.disp } },
        { text: `全城单量份额 ${v.playerShare}`, style: { color: COLOR.text, size: 13 } },
        { id: "threat-level", text: `威胁度 ${v.threatPct}（${v.levelText}）`, maxLines: 2, style: { color: tone, size: 13 } },
        { text: v.hint, maxLines: 6, style: { color: COLOR.dim, size: 11 } },
      ],
    },
    section("同城对手"),
  ];
  if (v.rivals.length === 0) out.push(note("当前没有活跃的同城对手。"));
  for (const r of v.rivals) {
    out.push({
      id: `rival-card-${r.id}`,
      dir: "col",
      gap: 4,
      pad: 10,
      style: { look: "panel" },
      children: [
        { dir: "row", align: "center", children: [
          { text: r.name, grow: 1, maxLines: 1, style: { color: COLOR.text, size: 14, font: FONT.disp } },
          { text: r.styleName, style: { color: COLOR.teal, size: 12 } },
        ] },
        { text: `单量份额 ${r.share} · 车队 ${r.drivers}`, style: { color: COLOR.dim, size: 12 } },
        { dir: "row", gap: 12, children: [
          { text: `现金 ${r.cash.text}`, style: { color: r.cash.tone === "bad" ? COLOR.red : COLOR.green, size: 12 } },
          { text: r.status.text, grow: 1, maxLines: 1, style: { color: r.status.tone === "war" ? COLOR.red : COLOR.dim, size: 12 } },
        ] },
      ],
    });
  }
  out.push(section("最近战役与动态"));
  if (v.news.length === 0) out.push(note("暂无同城战报记录。"));
  v.news.forEach((n, i) => out.push({ id: `rival-news-${i}`, text: n, maxLines: 4, pad: 8, style: { fill: COLOR.panel2, color: COLOR.text, size: 12 } }));
  return out;
}
