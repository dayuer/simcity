// 「补一晚」页：夜晚储备用完时，看 30 秒经营小知识（不放真广告，文案在 day/adTips.ts），满 30 秒由服务器发一晚。
// 三个阶段：ready（说明 + 开始 / 不看了）→ running（小知识轮播 + 进度条）→ 领取（调用方在满 30 秒后调 /api/ad/claim）。

import { COLOR, FONT } from "../../../../platform/web/src/ui/theme";
import { button } from "../../../../platform/web/src/ui/widgets";
import type { UiNode } from "../../../../platform/web/src/ui/layout";

/** 看多久（秒）和每条小知识停多久（秒）；条数 = 总秒数 / 每条秒数。 */
export const AD_SECONDS = 30;
export const AD_TIP_SECONDS = 6;
export const AD_TIP_COUNT = AD_SECONDS / AD_TIP_SECONDS;

export interface AdTipsUi {
  top: number;
  bottom: number;
  phase: "ready" | "running";
  /** 本次抽出的小知识（AD_TIP_COUNT 条）。 */
  tips: string[];
  /** 已经看了几秒（running 阶段）。 */
  secs: number;
}

export interface AdTipsActions {
  onStart: () => void;
  onCancel: () => void;
}

/** 当前该显示第几条。 */
export const tipIndex = (secs: number, count: number): number => Math.max(0, Math.min(count - 1, Math.floor(secs / AD_TIP_SECONDS)));

export function adTipsRoot(ui: AdTipsUi, act: AdTipsActions): UiNode {
  const running = ui.phase === "running";
  const left = Math.max(0, Math.ceil(AD_SECONDS - ui.secs));
  const pct = Math.max(0, Math.min(1, ui.secs / AD_SECONDS));
  const BAR_W = 320;
  return {
    id: "ad",
    dir: "col",
    w: "fill",
    h: "fill",
    pad: 16,
    gap: 14,
    style: { fill: COLOR.ink },
    children: [
      { id: "safe-top", h: ui.top },
      { id: "ad-title", text: "夜晚储备用完了", style: { color: COLOR.amber, size: 22, font: FONT.disp } },
      { text: running ? "看完这几条经营小知识，马上补一晚。" : `看 ${AD_SECONDS} 秒经营小知识，就能马上补一晚、接着开工。`, maxLines: 3, style: { color: COLOR.dim, size: 13 } },
      {
        id: "ad-card",
        dir: "col",
        gap: 10,
        pad: 16,
        style: { look: "panel" },
        children: [
          { text: "经营小知识", style: { color: COLOR.dim, size: 11 } },
          { id: "ad-tip", text: running ? ui.tips[tipIndex(ui.secs, ui.tips.length)] ?? "" : "点「开始」，每 6 秒换一条。", maxLines: 6, h: 96, style: { color: COLOR.text, size: 17, font: FONT.disp } },
        ],
      },
      {
        id: "ad-bar",
        w: BAR_W,
        h: 8,
        style: { fill: COLOR.panel2 },
        children: [{ id: "ad-bar-fill", w: Math.max(0, Math.round(BAR_W * pct)), h: 8, style: { fill: COLOR.amber } }],
      },
      { id: "ad-left", text: running ? (left > 0 ? `${left} 秒后可领取` : "正在领取…") : `${AD_SECONDS} 秒后可领取`, style: { color: COLOR.dim, size: 12 } },
      { grow: 1 },
      ...(running ? [] : [button({ id: "ad-start", text: "开始", primary: true, onTap: act.onStart })]),
      button({ id: "ad-cancel", text: "不看了", onTap: act.onCancel }),
      { h: ui.bottom },
    ],
  };
}
