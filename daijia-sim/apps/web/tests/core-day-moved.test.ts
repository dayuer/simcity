import { describe, expect, it } from "vitest";
import * as wasm from "../src/games/daijia/wasm/node/daijia.js";
import { dayOfChapter, lockStageTxt, unlockCh, unlockDay } from "../src/games/daijia/core/day/unlock";
import { procureView, VETERAN_STARS } from "../src/games/daijia/core/day/procureView";
import { dispatchPanelView } from "../src/games/daijia/core/day/dispatchView";
import type { State } from "../src/games/daijia/core/api/gen";
import type { Tables } from "../src/games/daijia/core/day/tables";

const tables = JSON.parse(wasm.tables_json()) as Tables;
const fresh = () => JSON.parse(wasm.new_state_json()) as State;

describe("搬进 core 的视图模型", () => {
  it("解锁表：第一天全部开放；锁定文案按阶段名", () => {
    expect(dayOfChapter(1)).toBe(1);
    expect(unlockDay(tables, "ops", tables.ops[0]!.key)).toBe(1);
    expect(unlockCh(tables, "ups", "no-such-key")).toBe(tables.chapters.length + 1);
    expect(lockStageTxt(1)).toContain("个体户");
  });
  it("procureView：新档有系统 / 装备条目、招人价、熟手价", () => {
    const v = procureView(fresh(), tables);
    expect(v.systems.length).toBeGreaterThan(0);
    expect(v.equipment.length).toBeGreaterThan(0);
    expect(v.hireCost).toBeGreaterThanOrEqual(0);
    expect(v.seniorCost).toBe(tables.seniorHireCost);
    expect(VETERAN_STARS).toBe(4.85);
  });
  it("dispatchPanelView：恰有一个当前策略", () => {
    const v = dispatchPanelView(fresh(), tables);
    expect(v.strategies.filter((s) => s.active)).toHaveLength(1);
    expect(v.caps.length).toBe(tables.dispatch.surgeCapOptions.length);
  });
  it("网页版原路径仍能取到同一批函数", async () => {
    const manage = await import("../src/games/daijia/day/manage");
    const procure = await import("../src/games/daijia/day/procure");
    const dispatch = await import("../src/games/daijia/hud/dispatchPanel");
    expect(manage.unlockCh).toBe(unlockCh);
    expect(manage.lockStageTxt).toBe(lockStageTxt);
    expect(procure.procureView).toBe(procureView);
    expect(dispatch.dispatchPanelView).toBe(dispatchPanelView);
  });
});
