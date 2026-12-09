// 加载 / 登录页和空白的白天界面（M3）：只有节点树，不碰画布。

import type { MeResp } from "../core/api/gen";
import { formatMaintenanceUntil } from "../core/opsNotice";
import { COLOR, FONT } from "../../../../platform/web/src/ui/theme";
import type { UiNode } from "../../../../platform/web/src/ui/layout";

export type LoginView =
  | { kind: "busy"; text: string }
  | { kind: "error"; text: string; onRetry: () => void };

const title = (): UiNode => ({
  text: "代驾模拟",
  style: { color: COLOR.amber, size: 34, font: FONT.disp, textAlign: "center" },
});

/** 登录页：居中的标题 + 状态文字，出错时多一个「重试」按钮。 */
export function loginScreen(v: LoginView): UiNode {
  const kids: UiNode[] = [
    title(),
    { text: "夜晚接单，白天经营", style: { color: COLOR.dim, size: 14, textAlign: "center" } },
    { h: 28 },
    { text: v.text, maxLines: 3, style: { color: v.kind === "error" ? COLOR.red : COLOR.text, size: 15, textAlign: "center" } },
  ];
  if (v.kind === "error") {
    kids.push({ h: 20 });
    kids.push({
      id: "retry",
      text: "重试",
      w: 160,
      h: 52,
      pad: 12,
      onTap: v.onRetry,
      style: { look: "primary", color: COLOR.onAmber, size: 20, font: FONT.disp, textAlign: "center" },
    });
  }
  return {
    id: "login",
    dir: "col",
    w: "fill",
    h: "fill",
    pad: 24,
    align: "center",
    justify: "center",
    style: { fill: COLOR.ink },
    children: kids.map((k) => (k.w === undefined && k.text !== undefined ? { ...k, w: "fill" } : k)),
  };
}

/** 维护页：显示服务器下发的维护文案与预计恢复时间，等待自动恢复。 */
export function maintenanceScreen(info: { text: string; until: number | null }): UiNode {
  const untilText = formatMaintenanceUntil(info.until);
  const kids: UiNode[] = [
    {
      text: "系统维护中",
      style: { color: COLOR.amber, size: 28, font: FONT.disp, textAlign: "center" },
    },
    { h: 16 },
    {
      text: info.text || "系统正在例行维护，请稍候",
      maxLines: 5,
      style: { color: COLOR.text, size: 15, textAlign: "center" },
    },
  ];
  if (untilText) {
    kids.push({ h: 12 });
    kids.push({
      text: untilText,
      style: { color: COLOR.dim, size: 13, textAlign: "center" },
    });
  }
  kids.push({ h: 24 });
  kids.push({
    text: "维护结束后将自动回到游戏",
    style: { color: COLOR.dim, size: 13, textAlign: "center" },
  });
  return {
    id: "maintenance",
    dir: "col",
    w: "fill",
    h: "fill",
    pad: 24,
    align: "center",
    justify: "center",
    style: { fill: COLOR.ink },
    children: kids.map((k) => (k.w === undefined && k.text !== undefined ? { ...k, w: "fill" } : k)),
  };
}

export interface DayActions {
  /** 进夜晚地图（调试入口，M4 以后由白天界面的「开工」代替）。 */
  onNight: () => void;
}

/** 空白的白天界面：只显示公司和天数，验证登录和存档读到了。顶部让出 top 像素（刘海 / 胶囊按钮）。 */
export function blankDayScreen(me: MeResp, top: number, act: DayActions): UiNode {
  const name = me.companyName || "未命名公司";
  return {
    id: "day",
    dir: "col",
    w: "fill",
    h: "fill",
    pad: 16,
    gap: 12,
    style: { fill: COLOR.ink },
    children: [
      { h: top },
      { text: name, style: { color: COLOR.amber, size: 24, font: FONT.disp } },
      {
        dir: "col",
        pad: 14,
        gap: 6,
        style: { look: "panel" },
        children: [
          { text: `${me.cityName} · 第 ${me.state.day} 天`, style: { color: COLOR.text, size: 16 } },
          { text: `现金 ${me.state.cash}`, style: { color: COLOR.green, size: 14 } },
        ],
      },
      { text: "白天界面还没做（M4）", style: { color: COLOR.dim, size: 14 } },
      { grow: 1 },
      {
        id: "to-night",
        text: "看夜晚地图（调试）",
        h: 52,
        pad: 12,
        onTap: act.onNight,
        style: { look: "secondary", color: COLOR.text, size: 18, font: FONT.disp, textAlign: "center" },
      },
    ],
  };
}
