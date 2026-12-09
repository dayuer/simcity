// @vitest-environment jsdom
import { describe, expect, it, vi } from "vitest";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import type { NightResult, State } from "../../../games/daijia/web/core/api/gen";
import { procureView } from "../../../games/daijia/web/day/procure";
import { fleetHourly, recruitPerNight, retentionView } from "../../../games/daijia/web/core/day/retention";
import { renderShopPanel } from "../../../games/daijia/web/hud/panels";
import { GAMEPLAY } from "./gameplay";

const fresh = () => JSON.parse(sim.new_state_json()) as State;

describe("司机留存与招募广告（v46）", () => {
  it("还没跑过夜：提示城市预期时薪，招募广告按城市预期估来人", () => {
    const st = fresh();
    expect(fleetHourly(st)).toBeNull();
    const v = retentionView(st, GAMEPLAY);
    expect(v.line).toContain(`城市预期时薪 ¥${Math.round(GAMEPLAY.retention.expectHourly)}`);
    const r = GAMEPLAY.retention;
    expect(recruitPerNight(st, GAMEPLAY)).toBeCloseTo(r.recruitTries * r.recruitBaseP);
  });

  it("车队时薪低于预期标红，有离职风险的人数单独写出来", () => {
    const st = fresh();
    const r = GAMEPLAY.retention;
    st.drivers.forEach((d, i) => {
      d.incomeEma = r.expectHourly * 0.5;
      d.idleEma = 0.8;
      if (i === 0) d.morale = r.riskMorale - 1;
    });
    const v = retentionView(st, GAMEPLAY);
    expect(v.tone).toBe("bad");
    expect(v.atRisk).toBe(1);
    expect(v.line).toContain("1 人有离职风险");
    expect(v.line).toContain("空驶率 80%");
    expect(recruitPerNight(st, GAMEPLAY)).toBeCloseTo(r.recruitTries * r.recruitBaseP * 0.5);
  });

  it("招募广告排满后按钮禁用；投广告走 recruitAd 命令", () => {
    const st = fresh();
    st.cash = 10_000;
    const r = GAMEPLAY.retention;
    const onRecruitAd = vi.fn();
    const render = (s: State) => {
      const sh = document.createElement("div");
      renderShopPanel(sh, procureView(s, GAMEPLAY), s, "driver", {
        onTab: vi.fn(),
        onBuyUpgrade: vi.fn(),
        onHire: vi.fn(),
        onHireSenior: vi.fn(),
        onTrain: vi.fn(),
        onSetShift: vi.fn(),
        onSetNoRemote: vi.fn(),
        onRecruitAd,
        onClose: vi.fn(),
      });
      return sh;
    };
    const sh = render(st);
    const btn = sh.querySelector<HTMLButtonElement>("[data-action=recruit-ad]")!;
    expect(btn.disabled).toBe(false);
    expect(btn.textContent).toContain(String(r.recruitCost));
    btn.click();
    expect(onRecruitAd).toHaveBeenCalledTimes(1);

    const after = JSON.parse(sim.apply_command_json(JSON.stringify(st), JSON.stringify({ type: "recruitAd" }))).state as State;
    expect(after.recruitLeft).toBe(r.recruitNights);
    expect(after.cash).toBe(st.cash - r.recruitCost);
    after.recruitLeft = r.recruitMaxLeft;
    const full = render(after);
    expect(full.querySelector<HTMLButtonElement>("[data-action=recruit-ad]")!.disabled).toBe(true);
    expect(full.querySelector("[data-retention=recruit-hint]")!.textContent).toContain("排满了");
  });

  it("跑过一晚后：司机有了时薪和空驶率，车队一行显示和城市预期对比", () => {
    let st = fresh();
    const res = JSON.parse(sim.run_night_json(JSON.stringify(st), JSON.stringify({ ownedSlots: [], fareBonusPct: 0 }), 11, "[]")) as NightResult;
    st = res.state;
    expect(st.drivers.some((d) => d.incomeEma > 0)).toBe(true);
    const v = retentionView(st, GAMEPLAY);
    expect(v.line).toMatch(/车队时薪 ¥\d+\/小时（城市预期 ¥\d+）/);
  });
});
