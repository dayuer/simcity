// 夜晚 HUD（叠在地图上）：顶栏（时间 / 今晚净收入）、人数、商圈抽屉（溢价、点名调人）、变速 / 跑完、拍板对话框。
// 纯 UiNode 树；数据来自 core/night/hudView.ts，动作由调用方接到 NightController。
// 没有底色的区域是透明的，没命中任何节点的触摸会让给地图拖动。

import type { DecisionView, NightStatus, ZoneRow } from "../core/night/hudView";
import { COLOR, FONT } from "../../../../platform/web/src/ui/theme";
import { button, dialog, toast } from "../../../../platform/web/src/ui/widgets";
import type { UiNode } from "../../../../platform/web/src/ui/layout";

/** 速度档，和网页版一致：一个按钮循环 1X → 2X → 4X → 1X（没有暂停）。 */
export const NIGHT_SPEEDS = [1, 2, 4] as const;
/** 点倍速按钮后的下一档。 */
export const nextSpeed = (cur: number): number => NIGHT_SPEEDS[(Math.max(0, NIGHT_SPEEDS.indexOf(cur as (typeof NIGHT_SPEEDS)[number])) + 1) % NIGHT_SPEEDS.length]!;

export interface NightScreenUi {
  /** 面板顶边（逻辑像素）：夜晚面板靠着屏幕顶部，和右上角胶囊按钮的顶边对齐。 */
  top: number;
  /** 面板总宽（含左右边距）：要让开右上角的胶囊按钮和左边的游戏手柄图标；不传就铺满。 */
  panelW?: number;
  /** 底部安全区。 */
  bottom: number;
  view: NightStatus;
  /** 商圈抽屉是否展开、各商圈的行。 */
  zonesOpen: boolean;
  zones: ZoneRow[];
  scrollY: (id: string) => number;
  dec: DecisionView | null;
  toast: string | null;
}

export interface NightActions {
  /** 点倍速按钮：调用方自己决定下一档（用 nextSpeed）。 */
  onCycleSpeed: () => void;
  /** 点「N 单在等司机」：把地图滚到等得最久的那单。 */
  onFocusWaiting: () => void;
  onSkip: () => void;
  onToggleZones: () => void;
  onCallZone: (slot: number) => void;
  onDecide: (choice: number) => void;
}

const BAR = "rgba(12,13,24,0.82)";

const chip = (text: string, color: string): UiNode => ({ text, style: { color, size: 12, font: FONT.disp } });

function zoneRow(z: ZoneRow, act: NightActions): UiNode {
  const cooling = z.cdLeft > 0;
  return {
    id: `zone-${z.slot}`,
    dir: "row",
    gap: 8,
    pad: 8,
    align: "center",
    style: { fill: COLOR.panel2 },
    children: [
      { text: z.name, grow: 1, maxLines: 1, style: { color: COLOR.text, size: 14, font: FONT.disp } },
      ...(z.surge > 1 ? [{ id: `zone-${z.slot}-surge`, text: `溢价 ×${z.surge.toFixed(1)}`, style: { color: COLOR.amber, size: 12, font: FONT.num } } as UiNode] : []),
      button({ id: `zone-call-${z.slot}`, text: cooling ? `${z.cdLeft}分` : "调人", w: 76, h: 40, disabled: cooling, onTap: () => act.onCallZone(z.slot) }),
    ],
  };
}

/** 状态胶囊：彩点 + 文字，扁平的小标签（不带立体边框，放在顶部面板里）。 */
function pill(id: string, dot: string, text: string, onTap?: () => void): UiNode {
  return {
    id,
    dir: "row",
    gap: 3,
    pad: 4,
    align: "center",
    onTap,
    style: { fill: COLOR.panel2 },
    children: [
      { w: 5, h: 5, style: { fill: dot } },
      { text, maxLines: 1, style: { color: COLOR.text, size: 10, font: FONT.disp } },
    ],
  };
}

export function nightRoot(ui: NightScreenUi, act: NightActions): UiNode {
  const v = ui.view;
  const overlay: UiNode[] = [];
  if (ui.toast) overlay.push(toast(ui.toast));
  if (ui.dec) {
    const d = ui.dec;
    overlay.push(
      dialog({
        title: d.title,
        body: `${d.body}\n\n（${d.leftMin} 分钟后自动选「${d.options[d.def] ?? ""}」）`,
        buttons: d.options.map((text, i) => ({ id: `dec-${i}`, text, primary: i === d.def, onTap: () => act.onDecide(i) })),
      }),
    );
  }

  // 列表溢出靠不透明的节点盖住（M4 总览的「遮罩法」）：抽屉展开时标题、底部操作台、底部安全区都要不透明并排在列表之后（z:1）；
  // 收起时操作台是透明的，地图从后面透出来
  const mask = ui.zonesOpen ? { z: 1, style: { fill: COLOR.ink } } : {};
  const zonesSheet: UiNode[] = ui.zonesOpen
    ? [
        {
          id: "zones-sheet",
          dir: "col",
          h: 280,
          style: { fill: COLOR.ink },
          children: [
            { id: "zones-head", z: 1, text: "商圈：点「调人」让最近的 3 个空闲司机过去蹲守", pad: 8, maxLines: 2, style: { fill: COLOR.ink, color: COLOR.dim, size: 12 } },
            { id: "zones-scroll", dir: "col", grow: 1, gap: 4, pad: 8, scroll: { y: ui.scrollY("zones-scroll") }, children: ui.zones.map((z) => zoneRow(z, act)) },
          ],
        },
      ]
    : [];

  return {
    id: "night",
    dir: "col",
    w: "fill",
    h: "fill",
    children: [
      { h: ui.top },
      {
        id: "night-hud-wrap",
        dir: "col",
        w: ui.panelW ?? "fill",
        pad: 8,
        children: [
          {
            // 顶部一块紧凑面板（窄屏排法，右边要让开胶囊按钮）：第一行 时间 + 今晚净收入，第二行 日期天气，第三行 三个状态标签
            id: "night-hud",
            dir: "col",
            gap: 4,
            pad: 8,
            style: { look: "panel" },
            children: [
              {
                id: "night-top",
                dir: "row",
                gap: 8,
                align: "center",
                children: [
                  { id: "night-clock", text: v.clockTime, grow: 1, style: { color: COLOR.amber, size: 20, font: FONT.num } },
                  { id: "night-net", text: v.nightNetText, style: { color: v.nightNetNeg ? COLOR.red : COLOR.green, size: 14, font: FONT.disp } },
                ],
              },
              { id: "night-meta", text: v.clockMeta, maxLines: 1, style: { color: COLOR.dim, size: 11 } },
              {
                id: "night-counts",
                dir: "row",
                gap: 3,
                children: [
                  pill("night-road", COLOR.red, `忙碌 ${v.onRoadCount}`),
                  pill("night-idle", COLOR.teal, `空闲 ${v.idleCount}`),
                  pill("night-wait", "#ffd24a", `${v.waitingCount} 单在等`, v.waitingCount > 0 ? act.onFocusWaiting : undefined),
                ],
              },
            ],
          },
        ],
      },
      { grow: 1 }, // 透明：触摸让给地图
      ...zonesSheet,
      {
        id: "night-bottom",
        dir: "row",
        pad: 8,
        gap: 8,
        align: "end",
        ...mask,
        children: [
          button({ id: "speed-btn", text: `${v.speed}×`, w: 76, h: 56, onTap: act.onCycleSpeed }),
          button({ id: "zones-btn", text: "商圈", w: 72, h: 56, primary: ui.zonesOpen, onTap: act.onToggleZones }),
          {
            id: "skip-btn",
            dir: "col",
            grow: 1,
            h: 56,
            pad: 6,
            gap: 1,
            align: "center",
            justify: "center",
            onTap: act.onSkip,
            style: { look: "primary" },
            children: [
              { text: "跑完今晚", style: { color: COLOR.onAmber, size: 16, font: FONT.disp, textAlign: "center" } },
              { text: "剩下的交给小周，直接收工结算", maxLines: 1, style: { color: COLOR.onAmber, size: 10, textAlign: "center" } },
            ],
          },
        ],
      },
      { h: ui.bottom, ...mask },
      ...overlay,
    ],
  };
}
