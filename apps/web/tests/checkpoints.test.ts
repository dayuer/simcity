import { describe, expect, it } from "vitest";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import { GameApi } from "../../../games/daijia/web/core/api/client";
import type { KeyValueStore } from "../../../games/daijia/web/core/api/night-store";
import type { State } from "../../../games/daijia/web/core/api/gen";
import { WasmDriver } from "../../../games/daijia/web/core/night/driver";
import { NightRun } from "../../../games/daijia/web/core/night/run";

function memStore(): KeyValueStore {
  const m = new Map<string, string>();
  return {
    getItem: (k) => m.get(k) ?? null,
    setItem: (k, v) => void m.set(k, v),
    removeItem: (k) => void m.delete(k),
  };
}

describe("检查点哈希客户端记录与提交", () => {
  it("NightRun 记录的检查点与直接按 checkpointTicks 调 state_hash_now 一致，且 finish 请求体带上 checkpoints", async () => {
    wasm.install_default_config();
    const start = JSON.parse(wasm.new_state_json()) as State;
    const ctx = { ownedSlots: [], fareBonusPct: 0 };
    const seed = 20261124;
    const checkpointTicks = (JSON.parse(wasm.rules_json()) as { checkpointTicks: number }).checkpointTicks;
    expect(checkpointTicks).toBeGreaterThan(0);

    const posted: Array<{ url: string; body: Record<string, unknown> }> = [];
    const fetchMock = async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const body = init?.body ? (JSON.parse(String(init.body)) as Record<string, unknown>) : {};
      posted.push({ url, body });
      if (url === "/api/daijia/run/start") {
        return new Response(JSON.stringify({ nightId: 11, seed, start, ctx, startedAt: 1000 }), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        });
      }
      if (url === "/api/daijia/run/finish") {
        const result = JSON.parse(wasm.run_night_json(JSON.stringify(start), JSON.stringify(ctx), seed, "[]"));
        return new Response(JSON.stringify({ result, version: 2, hashMatch: true, versionChanged: true }), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        });
      }
      throw new Error(`unexpected url ${url}`);
    };

    const store = memStore();
    const api = new GameApi({ store, simVersion: 1, configHash: wasm.config_hash(), fetch: fetchMock as typeof fetch });
    const run = new NightRun({
      api,
      driver: new WasmDriver(wasm),
      hashOf: (r) => wasm.state_hash_json(JSON.stringify(r.state)),
      onSnapshot: () => {},
      onEnd: () => {},
    });
    await run.begin(false);
    run.skipToEnd();
    await run.finish();

    // 直接按规则跑一遍（带上同样的 inputs）比对
    wasm.new_night(JSON.stringify(start), JSON.stringify(ctx), seed);
    const inputs = run.controller.inputs;
    let idx = 0;
    const expected: string[] = [];
    for (let tick = 1; tick <= 2880; tick++) {
      const done = wasm.tick();
      while (idx < inputs.length && inputs[idx].tick === tick - 1) {
        wasm.input_json(JSON.stringify(inputs[idx]));
        idx++;
      }
      if (tick % checkpointTicks === 0) {
        expected.push(wasm.state_hash_now());
      }
      if (done) break;
    }

    expect(run.controller.checkpoints).toEqual(expected);
    const fin = posted.find((p) => p.url === "/api/daijia/run/finish");
    expect(fin).toBeDefined();
    expect(fin!.body.checkpoints).toEqual(expected);
  });

  it("切后台落盘后新建 GameApi 恢复提交，仍携带完整 checkpoints", async () => {
    wasm.install_default_config();
    const start = JSON.parse(wasm.new_state_json()) as State;
    const ctx = { ownedSlots: [], fareBonusPct: 0 };
    const store = memStore();
    const posted: Array<Record<string, unknown>> = [];

    const fetchMock = async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const body = init?.body ? (JSON.parse(String(init.body)) as Record<string, unknown>) : {};
      if (url === "/api/daijia/run/start") {
        return new Response(JSON.stringify({ nightId: 22, seed: 7, start, ctx, startedAt: 1000 }), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        });
      }
      if (url === "/api/daijia/run/finish") {
        posted.push(body);
        const result = JSON.parse(wasm.run_night_json(JSON.stringify(start), JSON.stringify(ctx), 7, "[]"));
        return new Response(JSON.stringify({ result, version: 3, hashMatch: true, versionChanged: true }), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        });
      }
      throw new Error(`unexpected url ${url}`);
    };

    const api1 = new GameApi({ store, simVersion: 1, configHash: wasm.config_hash(), fetch: fetchMock as typeof fetch });
    await api1.startNight();
    const cps = ["h1", "h2", "h3"];
    api1.recordCheckpoints(cps);

    // 模拟切后台/刷新后用新 GameApi 恢复提交
    const api2 = new GameApi({ store, simVersion: 1, configHash: wasm.config_hash(), fetch: fetchMock as typeof fetch });
    await api2.settleRunningNight({ nightId: 22 });

    expect(posted).toHaveLength(1);
    expect(posted[0].nightId).toBe(22);
    expect(posted[0].checkpoints).toEqual(cps);
  });
});
