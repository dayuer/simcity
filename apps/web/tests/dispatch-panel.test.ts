// @vitest-environment jsdom
// DS-266 调度页签、不接偏远单拨杆、夜里溢价角标（规格 2026-11-21-dispatch-matching.md §4.2、§5.3）：
// 1) 经营面板「调度」页签：策略四选一、溢价上限四档，选项全来自 sim 的 tables_json，点击发对应命令
// 2) 车行司机页「不接偏远单」+/− 拨杆（+ 给星最低的没开的司机开，− 给星最高的开着的人关）
// 3) 夜里地图：surge > 1 的商圈画 ×1.x 角标

import { describe, expect, it, vi } from "vitest";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import type { State } from "../../../games/daijia/web/core/api/gen";
import { GAMEPLAY } from "./gameplay";

const newState = (): State => JSON.parse(sim.new_state_json()) as State;

describe("经营面板「调度」页签（规格 2026-11-21）", () => {
  it("策略四选一、溢价上限四档都来自 sim 规则表，点了发对应命令", async () => {
    const { dispatchPanelView, renderDispatchPanel } = await import("../../../games/daijia/web/hud/dispatchPanel");
    const st = newState();
    const v = dispatchPanelView(st, GAMEPLAY);
    expect(v.strategies.map((s) => s.key)).toEqual(["nearest", "quality", "idle", "global"]);
    expect(v.strategies.find((s) => s.active)!.key).toBe("nearest");
    expect(v.caps.map((c) => c.label)).toEqual(["关", "×1.2", "×1.3", "×1.5"]);
    expect(v.caps.find((c) => c.active)!.pct).toBe(Math.round(GAMEPLAY.dispatch.surgeCapDefault * 100));

    const body = document.createElement("div");
    const onStrategy = vi.fn();
    const onCap = vi.fn();
    renderDispatchPanel(body, v, { onSetStrategy: onStrategy, onSetSurgeCap: onCap });
    (body.querySelector("[data-strategy='idle']") as HTMLButtonElement).click();
    expect(onStrategy).toHaveBeenCalledWith("idle");
    (body.querySelector("[data-cap='150']") as HTMLButtonElement).click();
    expect(onCap).toHaveBeenCalledWith(150);
  });

  it("sim 接受面板发出的命令", () => {
    const st = newState();
    const a = JSON.parse(sim.apply_command_json(JSON.stringify(st), JSON.stringify({ type: "setDispatchStrategy", key: "quality" })));
    expect(a.state.dispatchStrategy).toBe("quality");
    const b = JSON.parse(sim.apply_command_json(JSON.stringify(a.state), JSON.stringify({ type: "setSurgeCap", pct: 130 })));
    expect(b.state.surgeCap).toBe(1.3);
  });
});

describe("司机页「不接偏远单」拨杆", () => {
  it("+ 给星最低、还没开的司机开；− 给星最高、开着的司机关", async () => {
    const { procureView } = await import("../../../games/daijia/web/day/procure");
    const st = newState();
    st.drivers[0]!.stars = 4.6;
    st.drivers[1]!.stars = 4.9;
    const v0 = procureView(st, GAMEPLAY);
    expect(v0.noRemoteCount).toBe(0);
    expect(v0.noRemoteNextId).toBe(st.drivers[0]!.id);
    expect(v0.remoteBackId).toBeNull();

    st.drivers[0]!.noRemote = true;
    st.drivers[1]!.noRemote = true;
    const v1 = procureView(st, GAMEPLAY);
    expect(v1.noRemoteCount).toBe(2);
    expect(v1.remoteBackId).toBe(st.drivers[1]!.id);
  });
});

describe("夜里商圈溢价角标", () => {
  it("surge > 1 的商圈画 ×1.x 角标，其余不画", async () => {
    const { MapMarkersLayer, zoneSlots } = await import("../../../games/daijia/web/hud");
    const city = JSON.parse(sim.city_json()) as import("../../../platform/web/src/city/city").CityData;
    const zones = zoneSlots(city).slice(0, 2).map((z, i) => ({ ...z, surge: i === 0 ? 1.2 : 1 }));
    const root = document.createElement("div");
    new MapMarkersLayer().render(root, {
      city, unlocked: false, districtData: null, myPlayerId: null, stolenReports: [],
      hasIncident: false, zones, onSelectTurf: vi.fn(), onSelectIncident: vi.fn(), onSelectZone: vi.fn(),
    }, 0, 0, 1);
    const tags = root.querySelectorAll(".zone-tag.surge");
    expect(tags).toHaveLength(1);
    expect(tags[0]!.textContent).toBe("×1.2");
  });
});
