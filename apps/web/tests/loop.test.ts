// 离线完整循环（DS-42 验收）：Node 胶水跑「白天命令 → 夜晚 → 结算 → 复盘/BUFF → 下一章」。
// 不做 DOM，只验状态流转和结算数字。

import { describe, expect, it } from "vitest";
import type { State, NightSummary } from "../../../games/daijia/web/core/api/gen";
import type { WasmSim } from "../../../games/daijia/web/core/night/driver";

async function load(): Promise<WasmSim> {
  const mod = (await import("../../../games/daijia/web/wasm/node/daijia.js")) as unknown as { default?: unknown } & WasmSim;
  if (typeof mod.default === "function") await (mod.default as () => Promise<unknown>)();
  return mod;
}

function cmd(mod: WasmSim, st: State, c: unknown): State {
  const out = JSON.parse(mod.apply_command_json(JSON.stringify(st), JSON.stringify(c)));
  if (out.error) throw new Error(`命令被拒 ${JSON.stringify(c)}：${out.error}`);
  return out.state;
}

/** 固定策略跑一晚：有钱就招人，第 2 章开两张商户卡给的运营。 */
function playNight(mod: WasmSim, st: State, seed: number) {
  const driver = mod.new_night(JSON.stringify(st), JSON.stringify({ ownedSlots: [], fareBonusPct: 0 }), seed);
  void driver;
  let snap = JSON.parse(mod.snapshot_json());
  for (let i = 0; i < 3000 && !snap.dueEnd; i++) {
    mod.tick();
    snap = JSON.parse(mod.snapshot_json());
  }
  return JSON.parse(mod.finish_json()) as { state: State; summary: NightSummary; net: number };
}

describe("离线循环", () => {
  it("新开 → 章节开场 → 开局卡 → 晚 → 小周卡 → 晚 → 存档推进", async () => {
    const mod = await load();
    let st: State = JSON.parse(mod.new_state_json());
    expect(st.morningQ).toEqual([]); // 先看第 1 章开场

    st = cmd(mod, st, { type: "ackChapter" });
    expect(st.morningQ[0]).toEqual({ k: "opening" });
    st = cmd(mod, st, { type: "pickCard", choice: 1 }); // 正常 15% 抽成
    expect(st.take).toBe(2);

    const n1 = playNight(mod, st, 20261120);
    st = n1.state;
    expect(st.day).toBe(2);
    expect(n1.summary.done + n1.summary.lost).toBeGreaterThan(0);
    expect(n1.summary.net).toBe(n1.net);
    // 按单保险从司机收入代扣（历史线任务 18：费率在 insurance 配置，初值 3）
    expect(n1.summary.ins).toBe(n1.summary.done * JSON.parse(mod.tables_json()).insurance.perOrder);
    expect(st.stat.nights).toBe(1);
    // 改版：小周的调度员卡删了，早上只剩经营池卡
    expect(["opening", "pool"]).toContain(st.morningQ[0]!.k);

    const n2 = playNight(mod, st, 777);
    st = n2.state;
    expect(st.day).toBe(3);
    expect(st.stat.nights).toBe(2);
  });

  it("达成章节目标 → 复盘确认 → 免费 BUFF → 新章节开场", async () => {
    const mod = await load();
    let st: State = JSON.parse(mod.new_state_json());
    st = cmd(mod, st, { type: "ackChapter" });
    st = cmd(mod, st, { type: "pickCard", choice: 1 });
    // 直接把第 1 章标成达成（夜晚数值达成在 sim 的单测里覆盖）
    st.chDone = true;
    st = cmd(mod, st, { type: "reviewAck" });
    expect(st.ch).toBe(1);
    expect(st.buffOffer).not.toBeNull();
    expect(st.buffFree).toBe(true);
    const layer0 = st.buffs[st.buffOffer![0]] ?? 0;
    st = cmd(mod, st, { type: "pickBuff", i: 0 });
    expect(st.buffs[Object.keys(st.buffs)[0]]).toBe(layer0 + 1);
    expect(st.msIdx).toBe(0);
    // 历史线任务 5：复盘确认后先出跳年页，确认了才有新章节开场
    expect(st.jumpReport).not.toBeNull();
    st = cmd(mod, st, { type: "ackJump" });
    expect(st.jumpReport).toBeNull();
    // 新章节开场 → 晨间卡
    st = cmd(mod, st, { type: "ackChapter" });
    expect(st.chSeen).toBe(2);
    expect(st.morningQ.length).toBeGreaterThan(0);
    // 运营手段第 1 天就能开（只看钱）
    st = cmd(mod, st, { type: "toggleOp", key: "coupon" });
    expect(st.ops.coupon).toBe(true);
  });

  it("白天改价 / 培训 / 广告都改存档", async () => {
    const mod = await load();
    let st: State = JSON.parse(mod.new_state_json());
    st = cmd(mod, st, { type: "ackChapter" });
    st = cmd(mod, st, { type: "pickCard", choice: 1 });
    st = cmd(mod, st, { type: "setFarePlan", i: 0 });
    expect(st.farePlan).toBe(0);
    st = cmd(mod, st, { type: "ads" });
    expect(st.adsLeft).toBe(3);
    expect(st.cash).toBe(3000 - 500);
    st = cmd(mod, st, { type: "train", driver: st.drivers[0].id });
    expect(st.drivers[0].stars).toBeCloseTo(4.85);
    // 第 1 晚免佣还能切回去
    st = cmd(mod, st, { type: "setTake", i: 0 });
    expect(st.take).toBe(0);
    st = cmd(mod, st, { type: "hire" });
    expect(st.drivers.length).toBe(5);
    expect(st.cash).toBe(3000 - 500 - 300 + 0 - 200); // 免佣招人 ¥200
  });
});
