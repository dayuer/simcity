// 收工结算页（画布版）：标题、今晚净收入、账本、司机、江城晚报、说明、继续按钮。数据来自 core/summary/settleView.ts。
// 内容可滚动；标题和底部按钮不透明并排在列表之后（遮罩法），内容滚动时不会从上下漏出来。

import type { SettleView } from "../core/summary/settleView";
import { COLOR, FONT } from "../../../../platform/web/src/ui/theme";
import { button } from "../../../../platform/web/src/ui/widgets";
import type { UiNode } from "../../../../platform/web/src/ui/layout";

export interface WeeklySummaryCard {
  title: string;
  lines: string[];
}

export interface SettleScreenUi {
  /** 刘海 / 胶囊按钮下沿。 */
  top: number;
  /** 底部安全区。 */
  bottom: number;
  scrollY: (id: string) => number;
  /** 周日结算附带的本周复盘卡（补齐小游戏周报闭环）。 */
  weekly?: WeeklySummaryCard | null;
}

export interface SettleActions {
  onContinue: () => void;
}

const rowColor = (cls: string): string => (cls === "negc" ? COLOR.red : cls === "pos" ? COLOR.green : COLOR.text);

const section = (title: string): UiNode => ({ text: title, style: { color: COLOR.amber, size: 14, font: FONT.disp } });

export function settleRoot(v: SettleView, ui: SettleScreenUi, act: SettleActions): UiNode {
  const body: UiNode[] = [
    {
      id: "settle-net-panel",
      dir: "col",
      gap: 4,
      pad: 14,
      align: "center",
      style: { look: "panel" },
      children: [
        { text: "今晚净收入", style: { color: COLOR.dim, size: 12, textAlign: "center" } },
        { id: "settle-net", text: v.tot, style: { color: v.totNeg ? COLOR.red : COLOR.green, size: 26, font: FONT.num, textAlign: "center" } },
      ],
    },
    {
      id: "settle-rows",
      dir: "col",
      gap: 6,
      pad: 12,
      style: { look: "panel" },
      children: v.rows.map(([label, value, cls], i) => ({
        id: `settle-row-${i}`,
        dir: "row",
        gap: 8,
        children: [
          { text: label, grow: 1, maxLines: 2, style: { color: COLOR.dim, size: 13 } },
          { text: value, style: { color: rowColor(cls), size: 13, font: FONT.num } },
        ],
      })),
    },
    {
      id: "settle-drivers",
      dir: "col",
      gap: 2,
      pad: 12,
      style: { look: "panel" },
      children: [
        { text: `${v.drivers.count} 名司机上工 · 人均 ${v.drivers.avgEarn}`, style: { color: COLOR.text, size: 14 } },
        ...(v.drivers.tiredCount > 0 ? [{ text: `其中 ${v.drivers.tiredCount} 人累得不轻`, style: { color: COLOR.amber, size: 12 } } as UiNode] : []),
      ],
    },
  ];
  if (ui.weekly) {
    body.push(section(ui.weekly.title));
    body.push({
      id: "settle-weekly",
      dir: "col",
      gap: 4,
      pad: 12,
      style: { look: "panel", fill: "#1d2340" },
      children: ui.weekly.lines.map((line, i) => ({
        id: `settle-weekly-${i}`,
        text: line,
        maxLines: 3,
        style: { color: i === 0 ? COLOR.amber : COLOR.text, size: 13 },
      })),
    });
  }
  if (v.notes.length) {
    body.push(section("今晚小结"));
    v.notes.forEach((n, i) => body.push({ id: `settle-note-${i}`, text: n, maxLines: 8, style: { color: COLOR.text, size: 13 } }));
  }
  if (v.paper.length) {
    body.push(section("江城晚报"));
    v.paper.forEach((p, i) => body.push({ id: `settle-paper-${i}`, text: p, maxLines: 8, pad: 10, style: { fill: COLOR.panel2, color: COLOR.text, size: 12 } }));
  }
  if (v.costNote) body.push({ id: "settle-cost-note", text: v.costNote, maxLines: 6, style: { color: COLOR.dim, size: 11 } });

  return {
    id: "settle",
    dir: "col",
    w: "fill",
    h: "fill",
    style: { fill: COLOR.ink },
    children: [
      { id: "safe-top", h: ui.top, z: 1, style: { fill: COLOR.ink } },
      {
        id: "settle-head",
        dir: "col",
        gap: 4,
        pad: 12,
        z: 1,
        style: { fill: COLOR.ink },
        children: [
          { id: "settle-title", text: v.head, maxLines: 2, style: { color: COLOR.amber, size: 22, font: FONT.disp } },
          { id: "settle-sub", text: v.sub, maxLines: 3, style: { color: COLOR.dim, size: 12 } },
        ],
      },
      { id: "settle-scroll", dir: "col", grow: 1, gap: 10, pad: 12, scroll: { y: ui.scrollY("settle-scroll") }, children: body },
      {
        id: "settle-bottom",
        dir: "col",
        pad: 12,
        z: 1,
        style: { fill: COLOR.ink },
        children: [button({ id: "settle-continue", text: v.button, primary: true, onTap: act.onContinue })],
      },
      { h: ui.bottom, z: 1, style: { fill: COLOR.ink } },
    ],
  };
}
