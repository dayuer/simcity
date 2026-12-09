// 战报页签的「服务商合同」页（画布版）：开放时间、条款摘要、签约 / 终止、档位与月度考核进度。
// 视图数据：core/day/contractView.ts（纯函数）。命令走 onCmd，和网页版发的一样。
// 终止的「二次确认」写在按钮文案里（保证金 ¥N 不退），不做弹窗二段。

import type { Command, DayInfo, State } from "../core/api/gen";
import { contractPageView } from "../core/day/contractView";
import { COLOR, FONT, LABEL_BG } from "../../../../platform/web/src/ui/theme";
import { button } from "../../../../platform/web/src/ui/widgets";
import type { UiNode } from "../../../../platform/web/src/ui/layout";
import { fmtYuan } from "./format";

export interface ContractActions {
  onCmd: (cmd: Command) => void;
}

const section = (title: string): UiNode => ({ text: title, pad: 6, style: { fill: LABEL_BG, color: COLOR.amber, size: 16, font: FONT.disp } });
const note = (text: string, color: string = COLOR.dim): UiNode => ({ text, maxLines: 8, pad: 6, style: { fill: LABEL_BG, color, size: 12 } });

export function contractBody(st: State, info: Pick<DayInfo, "yearNo" | "month" | "day">, act: ContractActions): UiNode[] {
  const v = contractPageView(st, info);
  const out: UiNode[] = [];
  if (!v.configLoaded) {
    out.push(note("合同条款需要游戏配置：正式模式从服务器取；演示模式暂缺。签约请走经营页。", COLOR.amber));
    return out;
  }
  for (const r of v.rows) {
    const children: UiNode[] = [{ text: r.name, style: { color: COLOR.text, size: 15, font: FONT.disp } }];
    if (r.signed) {
      const c = st.contracts.find((x) => x.key === r.key)!;
      children.push(note(`已签约 · 考核档位：${r.tierName}（佣金 ${["10%", "8%", "6%", "4%"][r.tier] ?? "—"}） · 代管保证金 ${fmtYuan(r.deposit)}（退出不退）`));
      if (r.nextPayment) {
        children.push(
          note(
            r.nextPayment.nightsLeft > 0
              ? `下一笔：还有 ${r.nextPayment.nightsLeft} 晚（第 ${r.nextPayment.atNight} 晚）${r.nextPayment.label} ${fmtYuan(r.nextPayment.amount)}。`
              : `今晚收工就付：${r.nextPayment.label} ${fmtYuan(r.nextPayment.amount)}。`,
          ),
        );
      } else {
        children.push(note("三笔固定费已付清。"));
      }
      if (r.subsidy) {
        children.push(
          note(
            `补贴账户余额 ${fmtYuan(r.subsidy.balance)}。补贴单按单从账户里扣，账户空了平台停发这一半导流；` +
              `累计充值每满一万，服务费让半厘（封顶四厘）。`,
          ),
        );
        const short = st.cash < 10_000;
        children.push(
          button({
            id: `contract-${r.key}-topup`,
            text: short ? "现金不够（充值 ¥10,000）" : "补贴账户充值 ¥10,000",
            w: "fill",
            h: 48,
            size: 14,
            disabled: short,
            onTap: () => act.onCmd({ type: "topUpSubsidy", amount: 10_000 }),
          }),
        );
      }
      children.push(section("本月考核（月初结账定档）"));
      for (const row of r.monthRows) {
        children.push({
          id: `contract-${r.key}-month-${row.name}`,
          text: `${row.ok ? "√" : "×"} ${row.name}：${row.now}（目标 ${row.goal}）`,
          maxLines: 2,
          pad: 4,
          style: { fill: LABEL_BG, color: row.ok ? COLOR.green : COLOR.red, size: 12 },
        });
      }
      children.push({
        id: `contract-${r.key}-terminate`,
        ...button({
          id: `contract-${r.key}-terminate-btn`,
          text: `终止合同（保证金 ${fmtYuan(r.deposit)} 不退）`,
          w: "fill",
          h: 48,
          size: 14,
          onTap: () => act.onCmd({ type: "terminate", key: r.key }),
        }),
      });
      void c;
    } else if (r.notOfferedYet) {
      children.push(note(`${r.offerDate} 起开放签约。`));
      children.push(button({ id: `contract-${r.key}-sign`, text: "未开放", w: "fill", h: 48, size: 14, disabled: true, onTap: () => {} }));
    } else {
      for (const line of r.summary) children.push(note(line));
      children.push(note(`签约当场付：首笔 ${fmtYuan(Math.round(r.firstDue - r.deposit))} + 保证金 ${fmtYuan(r.deposit)}。`));
      const short = r.cashShort > 0;
      children.push(
        button({
          id: `contract-${r.key}-sign`,
          text: short ? `现金不够（差 ${fmtYuan(r.cashShort)}）` : `签约（当场付 ${fmtYuan(r.firstDue)}）`,
          w: "fill",
          h: 48,
          size: 14,
          primary: !short,
          disabled: short,
          onTap: () => act.onCmd({ type: "signContract", key: r.key }),
        }),
      );
    }
    out.push({ id: `contract-${r.key}`, dir: "col", gap: 6, pad: 12, style: { look: "panel" }, children });
  }
  return out;
}
