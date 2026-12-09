import { describe, expect, it } from "vitest";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import { NightRun, type NightRunApi } from "../../../games/daijia/web/core/night/run";
import { WasmDriver } from "../../../games/daijia/web/core/night/driver";
import type { Input, NightFinishResp, State } from "../../../games/daijia/web/core/api/gen";
import type { PendingNight } from "../../../games/daijia/web/core/api/night-store";

const ctx = { ownedSlots: [], fareBonusPct: 0 };
const SEED = 20261124;

/** 假 api：开夜给固定种子和新档；收工时用服务器的做法重放操作日志（run_night_json）。 */
function fakeApi() {
  const start = JSON.parse(wasm.new_state_json()) as State;
  const log: Input[] = [];
  let finishCalls = 0;
  const hashes: (string | undefined)[] = [];
  const api: NightRunApi = {
    startNight: async (): Promise<PendingNight> => ({ nightId: 7, seed: SEED, start, ctx, startedAt: 0, inputLog: [] }),
    recordInput: (i) => void log.push(i),
    finishNight: async (h?: string): Promise<NightFinishResp> => {
      finishCalls += 1;
      hashes.push(h);
      const result = JSON.parse(wasm.run_night_json(JSON.stringify(start), JSON.stringify(ctx), SEED, JSON.stringify(log)));
      return { result, version: 9, hashMatch: null, versionChanged: false };
    },
  };
  return { api, log, start, hashes, finishCalls: () => finishCalls };
}

describe("NightRun", () => {
  it("开夜用服务器给的种子和快照；记下开夜时的现金和天数", async () => {
    const f = fakeApi();
    const run = new NightRun({ api: f.api, driver: new WasmDriver(wasm), onSnapshot: () => {}, onEnd: () => {} });
    await run.begin(false);
    expect(run.day).toBe(f.start.day);
    expect(run.startCash).toBe(f.start.cash);
    expect(run.snap.tick).toBe(0);
  });

  it("本地跑完一晚（含拍板和点名调人），服务器按操作日志重放，结果与本地一致", async () => {
    const f = fakeApi();
    let ended = 0;
    const run = new NightRun({ api: f.api, driver: new WasmDriver(wasm), hashOf: (r) => wasm.state_hash_json(JSON.stringify(r.state)), onSnapshot: () => {}, onEnd: () => (ended += 1) });
    await run.begin(false);
    const c = run.controller;
    // 点名调人：第一个场所
    const city = JSON.parse(wasm.city_json()) as { venues: number[] };
    c.stepOnce();
    expect(c.callZone(city.venues[0]!, 0)).toBeNull();
    let decided = 0;
    for (let guard = 0; ended === 0 && guard < 4000; guard++) {
      c.stepOnce();
      if (run.snap.dec && decided < 2) {
        expect(run.decide(0)).toBe(true);
        decided += 1;
      }
    }
    expect(ended).toBe(1);
    expect(decided, "这个种子里应该出现过拍板").toBeGreaterThan(0);
    expect(c.inputs.some((i) => i.type === "callZone")).toBe(true);
    expect(c.inputs.some((i) => i.type === "decide")).toBe(true);

    const local = JSON.parse(wasm.finish_json()) as { state: State };
    const fin = await run.finish();
    expect(f.log).toEqual(c.inputs); // 日志原样交给服务器
    expect(wasm.state_hash_json(JSON.stringify(fin.result.state))).toBe(wasm.state_hash_json(JSON.stringify(local.state)));
    // 随收工交给服务器的本地存档哈希，和「服务器重放得到的存档」的哈希一致（服务器据此记 hashMatch）
    expect(f.hashes).toHaveLength(1);
    expect(f.hashes[0]).toBe(wasm.state_hash_json(JSON.stringify(fin.result.state)));
  });

  it("收工提交失败重试不会把操作日志记两遍", async () => {
    const f = fakeApi();
    let fail = true;
    const flaky: NightRunApi = {
      ...f.api,
      finishNight: async () => {
        if (fail) {
          fail = false;
          throw new Error("断网");
        }
        return f.api.finishNight();
      },
    };
    const run = new NightRun({ api: flaky, driver: new WasmDriver(wasm), onSnapshot: () => {}, onEnd: () => {} });
    await run.begin(false);
    run.controller.stepOnce();
    run.controller.callZone(JSON.parse(wasm.city_json()).venues[0], 0);
    await expect(run.finish()).rejects.toThrow("断网");
    const n = f.log.length;
    expect(n).toBeGreaterThan(0);
    await run.finish();
    expect(f.log.length).toBe(n);
  });

  it("skipToEnd 一口气跑到收工并触发 onEnd", async () => {
    const f = fakeApi();
    let ended = 0;
    const run = new NightRun({ api: f.api, driver: new WasmDriver(wasm), onSnapshot: () => {}, onEnd: () => (ended += 1) });
    await run.begin(false);
    run.skipToEnd();
    expect(ended).toBe(1);
    expect(run.snap.t).toBeGreaterThanOrEqual(30 * 60 - 1);
  });
});
