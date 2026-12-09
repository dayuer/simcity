// @vitest-environment jsdom
import { describe, expect, it, vi, beforeEach } from "vitest";
import { setTestDayBundle } from "./helpers-calendar";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import type { State } from "../../../games/daijia/web/core/api/gen";
import { BoardDom, boardView } from "../../../games/daijia/web/day/board";
import { procureView } from "../../../games/daijia/web/day/procure";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import { GAMEPLAY } from "./gameplay";
import {
  DialogQueue,
  buildCashRunwayWarningItem,
  preNightHudView,
  renderDispatcherDialog,
  renderOpsPanel,
  renderPreNightHud,
} from "../../../games/daijia/web/hud";

beforeEach(() => setTestDayBundle());

const tables = JSON.parse(sim.tables_json()) as Tables;

function freshState(): State {
  return JSON.parse(sim.new_state_json()) as State;
}


/** 看板面板的文字（成本、渠道、司机结构的指标都在看板里，不在开工前地图上方）。 */
async function dashText(st: State, tables: Tables): Promise<{ text: string; card: (k: string) => string }> {
  const { dashboardView, renderDashboardPanel } = await import("../../../games/daijia/web/hud/dashboard");
  const sheet = document.createElement("div");
  renderDashboardPanel(sheet, dashboardView(st, tables), document.createElement("div"));
  return {
    text: sheet.textContent ?? "",
    card: (k: string) => sheet.querySelector(`[data-metric="${k}"]`)?.textContent ?? "",
  };
}

describe("DS-185 市场对标 P1 界面接入", () => {
  it("看板渲染四项 P1 指标并各带一句说明（在看板面板里，不在开工前地图上方）", async () => {
    const st = freshState();
    st.receivables = [{ dueDay: 31, amount: 880, source: "enterprise", badDebtRate: null }];
    st.ops.partner_food = true;
    st.partnerRebate = 1; // ¥5/单

    const { text, card } = await dashText(st, tables);
    expect(card("receivable")).toContain("¥880");
    expect(text).toContain("企业月结单满 30 晚回款");
    expect(card("partnerRebate")).toContain("餐饮 ¥5/单");
    expect(text).toContain("返佣越高商圈单量越多");
    expect(card("fareStruct")).toContain("短途3km");
    expect(card("fareStruct")).toContain("长途40km");
    expect(card("expectedOnline")).toContain("人");
    expect(text).toContain("兼职司机按近期时薪与天气决定上线");

    // 开工前 HUD 上方只留任务追踪，不再放这排指标（会把地图压小）
    const v = preNightHudView(st, tables, { companyName: "夜鹰代驾", charges: 4, unreadReportsCount: 0 });
    const top = document.createElement("div");
    const mid = document.createElement("div");
    const bot = document.createElement("div");
    renderPreNightHud(top, mid, bot, v, {
      onOpenCompany: () => {}, onOpenChapter: () => {}, onOpenShop: () => {}, onOpenReports: () => {}, onStartNight: () => {}, onBatchNight: () => {},
    });
    expect(mid.textContent).not.toContain("应收账款");
    expect(mid.querySelector(".hud-cost-strip")).toBeNull();
  });

  it("运营面板返佣按钮与看板价格方案按钮触发对应 Command，且显示短途/长途例", () => {
    const st = freshState();
    st.day = 10;
    st.ops.partner_food = true;

    const sheet = document.createElement("div");
    const onSetPartnerRebate = vi.fn((partner: "food" | "night", i: number) => {
      const res = JSON.parse(sim.apply_command_json(JSON.stringify(st), JSON.stringify({ type: "setPartnerRebate", i, partner })));
      expect(res.error).toBeUndefined();
      expect(partner === "food" ? res.state.partnerRebate : res.state.partnerRebateNight).toBe(i);
    });
    renderOpsPanel(sheet, st, tables, {
      onToggleOp: () => {},
      onSetPartnerRebate,
      onClose: () => {},
    });

    // 返佣档位餐饮、酒吧各设各的：只签了餐饮就只有餐饮一行，签约卡说明写当前档位
    expect(sheet.querySelectorAll(".ops-rebate-row")).toHaveLength(1);
    expect(sheet.querySelector(".ops-rebate-row")?.getAttribute("data-partner")).toBe("food");
    const both = document.createElement("div");
    renderOpsPanel(both, { ...st, ops: { ...st.ops, partner_night: true }, partnerRebateNight: 2 }, tables, { onToggleOp: () => {}, onSetPartnerRebate, onClose: () => {} });
    expect(both.querySelectorAll(".ops-rebate-row")).toHaveLength(2);
    expect(both.textContent).toContain("每单返店家 ¥8"); // 酒吧单独设成 ¥8
    expect(sheet.textContent).toContain(`每单返店家 ¥${[3, 5, 8][st.partnerRebate ?? 0]}`);
    const unsigned = document.createElement("div");
    renderOpsPanel(unsigned, { ...st, ops: {} }, tables, { onToggleOp: () => {}, onSetPartnerRebate, onClose: () => {} });
    expect(unsigned.querySelectorAll(".ops-rebate-row")).toHaveLength(0); // 一家都没签就不出现

    const rebateBtn = sheet.querySelector<HTMLButtonElement>('[data-action="set-partner-rebate"][data-partner="food"][data-rebate="2"]')!;
    expect(rebateBtn.disabled).toBe(false);
    rebateBtn.click();
    expect(onSetPartnerRebate).toHaveBeenCalledWith("food", 2);

    const onSetPrice = vi.fn((i: number) => {
      const res = JSON.parse(sim.apply_command_json(JSON.stringify(st), JSON.stringify({ type: "setFarePlan", i })));
      expect(res.error).toBeUndefined();
      expect(res.state.farePlan).toBe(i);
    });
    const bv = boardView(st, tables, { companyName: "夜鹰", charges: 5, stolenReports: [] });
    const bdRoot = document.createElement("div");
    const bDom = new BoardDom({
      onSettings: () => {},
      onCounterAttack: () => {},
      onCardChoice: () => {},
      onToggleOp: () => {},
      onSetPrice,
      onSetTake: () => {},
      onGoProcure: () => {},
      onStartNight: () => {},
      onBatchNight: () => {},
    });
    bDom.render(bdRoot, bv);
    expect(bdRoot.textContent).toContain("价格方案");
    expect(bdRoot.textContent).toContain("短途3km");
    expect(bdRoot.textContent).toContain("长途40km");
    const planBtn = bdRoot.querySelector<HTMLButtonElement>('[data-action="set-fare-plan"][data-plan="2"]')!;
    planBtn.click();
    expect(onSetPrice).toHaveBeenCalledWith(2);
  });

  it("现金能撑几晚预警进调度员对话框，且采购摘要显示今晚预计上线 N 人", () => {
    const st = freshState();
    st.cash = 900;
    st.receivables = [{ dueDay: 31, amount: 3600, source: "enterprise", badDebtRate: null }];

    const warnItem = buildCashRunwayWarningItem(st, GAMEPLAY);
    expect(warnItem).not.toBeNull();
    expect(warnItem!.kind).toBe("cashWarning");

    const q = new DialogQueue();
    q.sync([warnItem!]);
    const dlg = document.createElement("div");
    renderDispatcherDialog(dlg, q, () => {});
    expect(dlg.textContent).toContain("现金流预警");
    expect(dlg.textContent).toContain("3,600");

    const pv = procureView(st, tables);
    expect(pv.driverSummary).toContain("今晚预计上线");
    expect(pv.driverSummary).not.toContain("人今晚休息");
  });
});
