// 晨报的画布界面：把 morningView 给出的 CardView 排成一页。顶部让出 top 像素，中间可滚动，底部固定操作区。

import type { CardView } from "../core/day/morningView";
import { COLOR, FONT } from "../../../../platform/web/src/ui/theme";
import { button } from "../../../../platform/web/src/ui/widgets";
import { headlineBar } from "../hud/headlineBar";
import type { UiNode } from "../../../../platform/web/src/ui/layout";

export interface MorningOpts {
  /** 刘海 / 胶囊按钮下沿。 */
  top: number;
  /** 当天的时代头条（era；有头条才在卡顶显示一条，任务 17）。 */
  headlines?: string[];
  /** 滚动容器当前偏移（舞台保存，重建树时带回）。 */
  scrollY: number;
  onPick: (i: number) => void;
  onBuff: (i: number) => void;
  /** 终局（破产/被收购）后点「重开一家」重开新局。 */
  onReset?: () => void;
}

const infoBox = (title: string, body: string, hol: boolean): UiNode => ({
  dir: "col",
  gap: 4,
  pad: 12,
  style: { look: "panel", fill: hol ? "#243056" : COLOR.panelHud },
  children: [
    { text: title, style: { color: COLOR.amber, size: 15, font: FONT.disp } },
    { text: body, style: { color: COLOR.text, size: 14 } },
  ],
});

export function morningScreen(v: CardView, o: MorningOpts): UiNode {
  const body: UiNode[] = [];
  const bar = headlineBar(o.headlines ?? []);
  if (bar) body.push(bar);
  body.push(
    { text: v.sub, maxLines: 3, style: { color: COLOR.dim, size: 13 } },
    { text: v.title, maxLines: 3, style: { color: COLOR.amber, size: 24, font: FONT.disp } },
  );
  if (v.text) body.push({ text: v.text, style: { color: COLOR.text, size: 15 } });
  if (v.metrics) {
    v.metrics.forEach((m, i) =>
      body.push({
        id: `metric-${i}`,
        dir: "col",
        gap: 2,
        pad: 10,
        style: { fill: COLOR.panel2 },
        children: [
          {
            dir: "row",
            children: [
              { text: m.n, grow: 1, style: { color: COLOR.text, size: 15, font: FONT.disp } },
              { text: m.v, style: { color: COLOR.green, size: 14, font: FONT.num, textAlign: "right" } },
            ],
          },
          { text: m.d + (m.prev ? ` 上一章是 ${m.prev}。` : ""), style: { color: COLOR.dim, size: 12 } },
        ],
      }),
    );
  }
  if (v.goalBox) body.push(infoBox("这一章的目标", v.goalBox, true));
  if (v.lesson) body.push(infoBox("这一章教的事", v.lesson, true));
  if (v.opBox) body.push(infoBox(v.opBox.n, v.opBox.d, false));
  if (v.buffs) {
    v.buffs.forEach((b, i) =>
      body.push({
        id: `buff-${i}`,
        dir: "col",
        gap: 4,
        pad: 14,
        onTap: () => o.onBuff(i),
        style: { look: "secondary" },
        children: [
          { text: b.n, style: { color: COLOR.amber, size: 18, font: FONT.disp } },
          { text: b.d, style: { color: COLOR.text, size: 14 } },
          { text: b.layers ? `已有 ${b.layers} 层` : "新", style: { color: COLOR.teal, size: 12 } },
        ],
      }),
    );
  }

  const bottom: UiNode[] = [];
  if (v.options) {
    v.options.forEach((label, i) => bottom.push(button({ id: `opt-${i}`, text: label, primary: i === 0, onTap: () => o.onPick(i) })));
  }
  if (v.kind === "review" && v.metrics) {
    // 评级结果已并进每一行的说明里（screens/morning 的 metrics 行没有 sub 槽位，这里只标注达标与否）
    body.push({ text: "带（达成）/（没达成）的是章末评级；评级不拦路，走完时间窗就换章。", maxLines: 2, style: { color: COLOR.dim, size: 12 } });
  }
  if (v.opBox && v.options) bottom.push({ text: "以后可以在经营页的“运营手段”里随时开关。", maxLines: 2, style: { color: COLOR.dim, size: 12 } });

  return {
    id: "morning",
    dir: "col",
    w: "fill",
    h: "fill",
    style: { fill: COLOR.ink },
    children: [
      { id: "safe-top", h: o.top, z: 1, style: { fill: COLOR.ink } }, // 不透明遮罩：内容滚上去不能漏到刘海 / 胶囊下面
      { id: "morning-scroll", dir: "col", grow: 1, gap: 10, pad: 16, scroll: { y: o.scrollY }, children: body },
      { id: "morning-actions", dir: "col", gap: 8, pad: 12, z: 1, style: { fill: COLOR.ink }, children: bottom },
    ],
  };
}
