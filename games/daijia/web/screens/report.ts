// 战报页签的详情页，下标和 hub.ts 的 REPORT_SUBS 一致：0–3 账本的四页（走势、热力图、商圈口碑、财报），4 平台与联盟，5 服务商合同，6 同行与威胁，7 设置（改公司名）。后面的片区往这里加。

import type { Command, DayInfo, State } from "../core/api/gen";
import type { Tables } from "../core/day/tables";
import { dayBundle } from "../core/day/dayInfo";
import { ledgerPanelView } from "../hud/ledgerPanel";
import { ledgerPage } from "./ledger";
import { platformBody } from "./platform";
import { competitionBody } from "./competition";
import { contractBody } from "./contract";

import { COLOR, FONT, LABEL_BG } from "../../../../platform/web/src/ui/theme";
import { button } from "../../../../platform/web/src/ui/widgets";
import type { UiNode } from "../../../../platform/web/src/ui/layout";

export interface ReportUi {
  company: string | null;
}

export interface ReportActions {
  /** 发一条白天命令（平台页的签约、结盟、收购，合同页的签约与终止）。 */
  onCmd: (cmd: Command) => void;
  /** 点「改名」：调用方弹输入框。 */
  onRename: () => void;
}

const note = (text: string): UiNode => ({ text, maxLines: 6, pad: 6, style: { fill: LABEL_BG, color: COLOR.dim, size: 12 } });

export function reportBody(sub: number, st: State, tables: Tables, ui: ReportUi, act: ReportActions): UiNode[] {
  if (sub <= 3) return ledgerPage(((["trend", "heat", "zones", "report"]) as const)[sub]!, ledgerPanelView(st));
  if (sub === 4) return platformBody(st, tables, { onCmd: act.onCmd });
  if (sub === 5) {
    // 当天日期给「开放签约」的置灰判断用；日历没装好就交给服务端的 ContractUnavailable 兜底
    let info: Pick<DayInfo, "yearNo" | "month" | "day"> = { yearNo: -1, month: 1, day: 1 };
    try {
      info = dayBundle().view.info;
    } catch {
      /* 日历还没装：全部按未开放显示 */
    }
    return contractBody(st, info, { onCmd: act.onCmd });
  }
  if (sub === 6) return competitionBody(st, tables);
  return [
    {
      id: "settings-company",
      dir: "col",
      gap: 8,
      pad: 14,
      style: { look: "panel" },
      children: [
        { text: "公司名", style: { color: COLOR.dim, size: 12 } },
        { id: "settings-company-name", text: ui.company || "未命名公司", maxLines: 1, style: { color: COLOR.amber, size: 22, font: FONT.disp } },
        button({ id: "settings-rename", text: "改名", w: "fill", h: 48, onTap: act.onRename }),
      ],
    },
    note("2–8 个字，汉字、字母、数字；不能含敏感词，名字会过微信的内容安全检查。"),
  ];
}
