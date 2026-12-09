// 首页的节点树（小游戏用画布画它；网页版是 home/dom.ts 的 DOM）。只有节点树，不碰画布。
import type { UiNode } from "../../../../platform/web/src/ui/layout";
import { COLOR, FONT } from "../../../../platform/web/src/ui/theme";
import { GAMES, HOME_SUBTITLE, HOME_TITLE } from "./games";

export interface HomeView {
  /** 正在进某个剧本（分包下载中）时给出它的 id 和进度文字，卡片都不可点。 */
  loading?: { id: string; text: string };
  /** 进剧本失败时的提示。 */
  error?: string;
  onPick: (id: string) => void;
}

/**
 * 微信分包下载底层边传边解压，真机上 totalBytesWritten 常按解压后算而 totalBytesExpectedToWrite 按压缩包算，
 * 导致 r.progress 超过 100（甚至数百）或偶发回退；这里夹紧到 0..=100 且保证单调不退。
 */
export function subpackageProgressPct(
  prev: number,
  r: { progress: number; totalBytesWritten?: number; totalBytesExpectedToWrite?: number },
): number {
  const raw = Number.isFinite(r.progress) ? Math.round(r.progress) : 0;
  const clamped = Math.min(100, Math.max(0, raw));
  return Math.max(prev, clamped);
}

/** 首页：系列名 + 每个剧本一张卡片（id 为 home-game-<剧本 id>）。 */
export function homeScreen(v: HomeView): UiNode {
  const cards: UiNode[] = GAMES.map((g) => {
    const busy = v.loading?.id === g.id;
    return {
      id: `home-game-${g.id}`,
      dir: "col",
      w: "fill",
      gap: 4,
      pad: 14,
      onTap: v.loading ? undefined : () => v.onPick(g.id),
      style: { look: "panel" },
      children: [
        { text: g.title, w: "fill", style: { color: COLOR.text, size: 22, font: FONT.disp } },
        { text: busy ? v.loading!.text : g.blurb, w: "fill", maxLines: 3, style: { color: busy ? COLOR.amber : COLOR.dim, size: 13 } },
      ],
    };
  });
  const kids: UiNode[] = [
    { text: HOME_TITLE, w: "fill", style: { color: COLOR.amber, size: 32, font: FONT.disp, textAlign: "center" } },
    { text: HOME_SUBTITLE, w: "fill", style: { color: COLOR.dim, size: 14, textAlign: "center" } },
    { h: 18 },
    ...cards,
  ];
  if (v.error) {
    kids.push({ h: 12 });
    kids.push({ text: v.error, w: "fill", maxLines: 3, style: { color: COLOR.red, size: 14, textAlign: "center" } });
  }
  return {
    id: "home",
    dir: "col",
    w: "fill",
    h: "fill",
    pad: 24,
    gap: 10,
    align: "center",
    justify: "center",
    style: { fill: COLOR.ink },
    children: kids,
  };
}
