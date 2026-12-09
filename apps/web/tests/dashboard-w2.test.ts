import { describe, expect, it, beforeEach } from "vitest";
import { setTestDayBundle } from "./helpers-calendar";
import type { State } from "../../../games/daijia/web/core/api/gen";
import { dashboardView } from "../../../games/daijia/web/hud/dashboard";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";

beforeEach(() => setTestDayBundle());

describe("DS-209 看板司机满意度与本周被夸次数", () => {
  const tables = JSON.parse(wasm.tables_json()) as Tables;

  it("看板包含司机满意度与本周被夸次数及一句说明", () => {
    const st = JSON.parse(wasm.new_state_json()) as State;
    st.drivers[0]!.morale = 80;
    st.drivers[1]!.morale = 60;
    st.drivers[2]!.morale = 70;
    st.drivers[3]!.morale = 70;
    st.weeklyPraises = 3;

    const v = dashboardView(st, tables);
    const driverSec = v.sections.find((s) => s.title === "司机")!;
    const sat = driverSec.items.find((x) => x.key === "driverSatisfaction")!;
    const praises = driverSec.items.find((x) => x.key === "weeklyPraises")!;

    expect(sat.name).toBe("司机满意度");
    expect(sat.value).toBe("70 分");
    expect(sat.desc.length).toBeGreaterThan(8);

    expect(praises.name).toBe("本周被夸次数");
    expect(praises.value).toBe("3 次");
    expect(praises.desc.length).toBeGreaterThan(8);
  });
});

describe("DS-213 看板客诉率", () => {
  const tables = JSON.parse(wasm.tables_json()) as Tables;

  it("客诉率 = 本周投诉 ÷ 本周单量，带说明；没跑过夜时只显示起数", () => {
    const st = JSON.parse(wasm.new_state_json()) as State;
    st.stat.nights = 3;
    st.weeklyComplaints = 2;

    const v = dashboardView(st, tables, null, { orders: 100, prevOrders: null });
    const svc = v.sections.find((s) => s.title === "服务")!;
    const rate = svc.items.find((x) => x.key === "complaintRate")!;
    expect(rate.name).toBe("客诉率");
    expect(rate.value).toBe("2.0%（本周 2 起 / 100 单）");
    expect(rate.tone).toBe("bad"); // 2% 正好踩到红线
    expect(rate.desc).toContain("记录仪");

    // 没有周记录时退回「本周 N 起」
    const bare = dashboardView(st, tables);
    const bareRate = bare.sections.find((s) => s.title === "服务")!.items.find((x) => x.key === "complaintRate")!;
    expect(bareRate.value).toBe("本周 2 起");
    expect(bareRate.tone).toBe("plain");

    // 干净的一周：0 起是 good
    const clean = JSON.parse(wasm.new_state_json()) as State;
    clean.stat.nights = 3;
    clean.weeklyComplaints = 0;
    const cleanRate = dashboardView(clean, tables, null, { orders: 50, prevOrders: null })
      .sections.find((s) => s.title === "服务")!.items.find((x) => x.key === "complaintRate")!;
    expect(cleanRate.value).toBe("0.0%（本周 0 起 / 50 单）");
    expect(cleanRate.tone).toBe("good");
  });
});
