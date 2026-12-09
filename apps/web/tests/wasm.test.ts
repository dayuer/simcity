// WASM 驱动测试：Node 胶水加载真实模块，开一晚、tick、快照、收工。
import { describe, expect, it } from "vitest";
import { WasmDriver } from "../../../games/daijia/web/core/night/driver";
import type { WasmSim } from "../../../games/daijia/web/core/night/driver";

async function load(): Promise<WasmSim> {
  // nodejs 胶水 import 时自动初始化；web 胶水要调 default()
  const mod = (await import("../../../games/daijia/web/wasm/node/daijia.js")) as unknown as { default?: unknown } & WasmSim;
  if (typeof mod.default === "function") await (mod.default as () => Promise<unknown>)();
  return mod;
}

describe("WasmDriver", () => {
  it("能开夜、逐 tick 推进、拿快照、收工", async () => {
    const mod = await load();
    const driver = new WasmDriver(mod);
    const state = JSON.parse(mod.new_state_json());
    driver.newNight(state, { ownedSlots: [], fareBonusPct: 0 }, 20261120);
    let snap = driver.snapshot();
    expect(snap.t).toBe(1080);
    expect(snap.season).toBe("spring"); // 第 1 晚是春天
    for (let i = 0; i < 1200 && !snap.dueEnd; i++) {
      driver.tick();
      snap = driver.snapshot();
    }
    expect(snap.t).toBeGreaterThan(1300);
    expect(snap.done + snap.lost).toBeGreaterThan(0);
    const r = driver.finish();
    expect(r.state.day).toBe(2);
    expect(["normal", "bankrupt"]).toContain(r.end);
    // 再收工一次返回同一结果
    expect(driver.finish()).toEqual(r);
  });

  it("操作必须在当 tick；超前的会被拒", async () => {
    const mod = await load();
    const driver = new WasmDriver(mod);
    const state = JSON.parse(mod.new_state_json());
    driver.newNight(state, { ownedSlots: [], fareBonusPct: 0 }, 7);
    // 还没 tick：任何 input 都是「超前」
    expect(driver.input({ type: "rest", tick: 0, driver: 1 })).toBe(false);
    driver.tick();
    // tick 0 刚完成：tick 0 的 rest 应该生效
    expect(driver.input({ type: "rest", tick: 0, driver: 1 })).toBe(true);
  });
});
