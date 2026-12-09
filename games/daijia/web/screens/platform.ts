// 战报页签的「平台与联盟」页（画布版）：万象出行阶段与新闻 + 接入、连横渠道合作、合纵结盟与收购、盟友账目。
// 视图数据：core/day/platformPage.ts（纯函数）和 hud/allyPanel.ts 的 allyPanelView。命令走 onCmd，和网页版发的一样。

import type { Command, State } from "../core/api/gen";
import { platformPageView } from "../core/day/platformPage";
import type { Tables } from "../core/day/tables";
import { allyPanelView, allyPartners } from "../hud/allyPanel";
import { COLOR, FONT, LABEL_BG } from "../../../../platform/web/src/ui/theme";
import { button } from "../../../../platform/web/src/ui/widgets";
import type { UiNode } from "../../../../platform/web/src/ui/layout";
import { fmtYuan } from "./format";

export interface PlatformActions {
  onCmd: (cmd: Command) => void;
}

const section = (title: string): UiNode => ({ text: title, pad: 6, style: { fill: LABEL_BG, color: COLOR.amber, size: 16, font: FONT.disp } });
const note = (text: string, color: string = COLOR.dim): UiNode => ({ text, maxLines: 6, pad: 6, style: { fill: LABEL_BG, color, size: 12 } });

export function platformBody(st: State, tables: Tables, act: PlatformActions): UiNode[] {
  const v = platformPageView(st, tables);
  const out: UiNode[] = [];

  // 1. 万象出行
  out.push({
    id: "platform-phase",
    dir: "col",
    gap: 6,
    pad: 12,
    style: { look: "panel" },
    children: [
      { text: v.phaseTitle, style: { color: COLOR.text, size: 15, font: FONT.disp } },
      note(v.phaseDesc),
      ...v.news.map((n, i): UiNode => ({ id: `platform-news-${i}`, text: n, maxLines: 4, style: { color: COLOR.text, size: 12 } })),
    ],
  });

  // 2. 连横：跨界渠道合作
  out.push(section("连横 · 跨界渠道合作"));
  if (v.channelHint) out.push({ id: "platform-channel-hint", ...note(v.channelHint, COLOR.amber) });
  for (const ch of v.channels) {
    out.push({
      id: `channel-${ch.key}`,
      dir: "row",
      gap: 8,
      pad: 10,
      align: "center",
      style: { look: "panel" },
      children: [
        {
          dir: "col",
          gap: 2,
          grow: 1,
          children: [
            { text: ch.name, style: { color: COLOR.text, size: 14, font: FONT.disp } },
            { text: ch.desc, maxLines: 4, style: { color: COLOR.dim, size: 11 } },
          ],
        },
        button({ id: `channel-${ch.key}-sign`, text: ch.signed ? "已签约" : `签约 ${fmtYuan(ch.cost)}`, w: 96, h: 44, size: 14, disabled: ch.signed || !ch.canSign, onTap: () => act.onCmd({ type: "signChannel", channel: ch.key }) }),
      ],
    });
  }

  // 3. 合纵：结盟与收购
  out.push(section("合纵 · 结盟与吞并"));
  if (v.allianceHint) out.push({ id: "platform-alliance-hint", ...note(v.allianceHint, COLOR.amber) });
  for (const r of v.rivals) {
    const buttons: UiNode[] = [];
    if (!r.acquired) {
      buttons.push(
        r.allied
          ? button({ id: `rival-${r.id}-break`, text: "解约", w: 84, h: 44, size: 14, onTap: () => act.onCmd({ type: "breakAlliance", rival_id: r.id }) })
          : button({ id: `rival-${r.id}-ally`, text: `结盟 ${fmtYuan(v.allianceFee)}`, w: 112, h: 44, size: 14, disabled: !r.canAlly, onTap: () => act.onCmd({ type: "formAlliance", rival_id: r.id }) }),
      );
      if (r.showAcquire) buttons.push(button({ id: `rival-${r.id}-acquire`, text: `收购 ${fmtYuan(r.acquireCost)}`, w: 124, h: 44, size: 14, disabled: !r.canAcquire, onTap: () => act.onCmd({ type: "acquireRival", rival_id: r.id }) }));
    }
    out.push({
      id: `rival-${r.id}`,
      dir: "col",
      gap: 6,
      pad: 10,
      style: { look: "panel" },
      children: [
        { text: r.name, maxLines: 2, style: { color: COLOR.text, size: 14, font: FONT.disp } },
        { text: r.desc, maxLines: 6, style: { color: COLOR.dim, size: 11 } },
        ...(buttons.length ? [{ dir: "row", gap: 8, justify: "end", children: buttons } as UiNode] : []),
      ],
    });
  }

  // 4. 盟友账目（结过盟的才有）
  if (allyPartners(st).length) {
    const a = allyPanelView(st, tables);
    out.push(section("盟友账目"));
    out.push({ id: "ally-summary", ...note(a.summary) });
    a.rows.forEach((r) =>
      out.push({
        id: `ally-${r.id}`,
        dir: "col",
        gap: 2,
        pad: 10,
        style: { fill: COLOR.panel2 },
        children: [
          { text: `${r.name} · ${r.status}`, maxLines: 2, style: { color: r.statusTone === "bad" ? COLOR.red : COLOR.text, size: 13, font: FONT.disp } },
          { text: r.meta, maxLines: 3, style: { color: COLOR.dim, size: 11 } },
          { text: r.totals, maxLines: 3, style: { color: COLOR.dim, size: 11 } },
          { id: `ally-${r.id}-money`, text: r.money, maxLines: 3, style: { color: r.net >= 0 ? COLOR.green : COLOR.red, size: 11 } },
          { text: r.last, maxLines: 3, style: { color: COLOR.dim, size: 11 } },
        ],
      }),
    );
    out.push(note("等太久没人接的单子轮流转给盟友：盟友接满了算丢单；没跑成也算我司丢单，被投诉记在我司头上。"));
  }
  return out;
}
