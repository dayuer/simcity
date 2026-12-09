// 头条栏（历史线任务 17）：era 的时代声音，白天面板和晨报卡顶部一条。
// 当天有头条才占位（headlines 来自 wasm 的 day_info_json，按 st.date 查配置）。

import { COLOR, FONT, LABEL_BG } from "../../../../platform/web/src/ui/theme";
import type { UiNode } from "../../../../platform/web/src/ui/layout";

/** 当天的头条列表（day_info_json 的 headlines 字段）；没有的日子返回空表，页面不占位。 */
export function headlinesOf(view: { headlines?: string[] } | null | undefined): string[] {
  return view?.headlines ?? [];
}

/** 头条栏节点：多条按顺序排；没有头条返回 null（调用方不插）。 */
export function headlineBar(headlines: string[]): UiNode | null {
  if (headlines.length === 0) {
    return null;
  }
  return {
    id: "headline-bar",
    dir: "col",
    gap: 4,
    pad: 8,
    style: { look: "panel", fill: LABEL_BG },
    children: headlines.map((h, i) => ({
      id: `headline-${i}`,
      text: h,
      maxLines: 2,
      style: { color: COLOR.amber, size: 12, font: FONT.disp },
    })),
  };
}
