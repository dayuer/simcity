// @vitest-environment jsdom
import { describe, expect, it, vi, beforeEach } from "vitest";
import { setTestDayBundle } from "./helpers-calendar";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import type { State } from "../../../games/daijia/web/core/api/gen";
import { procureView } from "../../../games/daijia/web/day/procure";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import { preNightHudView, renderPreNightHud, renderShopPanel } from "../../../games/daijia/web/hud";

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

describe("DS-194 市场对标 P2 界面接入（押金与入职培训）", () => {
  it("看板渲染「押金余额」指标并带一句说明", async () => {
    const st = freshState();
    st.drivers[0]!.deposit = 300;
    st.drivers[1]!.deposit = 300;

    const { card } = await dashText(st, tables);
    expect(card("depositBalance")).toContain("¥600");
    expect(card("depositBalance")).toContain("收 ¥300 押金进负债（离职退还）");
  });

  it("招人面板两个选项带说明并触发对应 Hire Command", () => {
    const st = freshState();
    st.cash = 3000;
    const pv = procureView(st, tables);
    const sheet = document.createElement("div");

    const onHire = vi.fn((opts: { deposit: boolean; training: boolean }) => {
      const res = JSON.parse(
        sim.apply_command_json(
          JSON.stringify(st),
          JSON.stringify({ type: "hire", senior: false, ...opts }),
        ),
      );
      expect(res.error).toBeUndefined();
      const hired = res.state.drivers[res.state.drivers.length - 1];
      expect(hired.deposit).toBe(opts.deposit ? 300 : 0);
      expect(hired.training).toBe(opts.training);
      if (opts.training) {
        expect(hired.stars).toBeCloseTo(4.8, 5);
      }
    });

    renderShopPanel(sheet, pv, st, "driver", {
      onTab: () => {},
      onBuyUpgrade: () => {},
      onHire,
      onHireSenior: () => {},
      onTrain: () => {},
      onSetShift: () => {}, onSetNoRemote: () => {},
      onClose: () => {},
    });

    expect(sheet.textContent).toContain("收押金 ¥300 / 免押");
    expect(sheet.textContent).toContain("收押金离职少");
    expect(sheet.textContent).toContain("培训一晚 +0.1 星");
    expect(sheet.textContent).toContain("招人慢：该司机第一晚不上线");

    const depCb = sheet.querySelector<HTMLInputElement>('input[data-hire-opt="deposit"]')!;
    const trainCb = sheet.querySelector<HTMLInputElement>('input[data-hire-opt="training"]')!;
    expect(depCb.checked).toBe(true);
    expect(trainCb.checked).toBe(false);

    trainCb.checked = true;
    sheet.querySelector<HTMLButtonElement>('[data-action="hire-driver"]')!.click();
    expect(onHire).toHaveBeenCalledWith({ deposit: true, training: true });

    depCb.checked = false;
    trainCb.checked = false;
    sheet.querySelector<HTMLButtonElement>('[data-action="hire-driver"]')!.click();
    expect(onHire).toHaveBeenCalledWith({ deposit: false, training: false });
  });
});
