// 端到端：真客户端代码 ↔ 一个在跑的 v54 服务器（本机 Docker）。默认跳过；要跑：
//   E2E_BASE=http://127.0.0.1:18080 npx vitest run tests/e2e-night-server.test.ts
// 流程：匿名建号 → 白天命令走完晨报 → 开夜 → 本地跑完一晚（含拍板、点名调人）→ 收工提交 → 服务器重放结算，哈希与客户端一致。
import { describe, expect, it } from "vitest";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import { ApiError, GameApi } from "../../../games/daijia/web/core/api/client";
import type { KeyValueStore } from "../../../games/daijia/web/core/api/night-store";
import { DaySession } from "../../../games/daijia/web/core/day/session";
import { NightRun } from "../../../games/daijia/web/core/night/run";
import { WasmDriver } from "../../../games/daijia/web/core/night/driver";
import type { Command, State } from "../../../games/daijia/web/core/api/gen";
import type { Tables } from "../../../games/daijia/web/core/day/tables";

// 项目没装 @types/node：从 globalThis 取环境变量
const env = (globalThis as { process?: { env: Record<string, string | undefined> } }).process?.env ?? {};
const BASE = env.E2E_BASE;
const ORIGIN = env.E2E_ORIGIN ?? BASE ?? "";

const memStore = (): KeyValueStore => {
  const m = new Map<string, string>();
  return { getItem: (k) => m.get(k) ?? null, setItem: (k, v) => void m.set(k, v), removeItem: (k) => void m.delete(k) };
};

/** 匿名建号，拿会话 token（小游戏用 Bearer，和 Cookie 值是同一个）。 */
async function anon(): Promise<string> {
  const r = await fetch(`${BASE}/api/auth/anon`, {
    method: "POST",
    headers: { "content-type": "application/json", origin: ORIGIN, "x-forwarded-for": `10.${Math.floor(Math.random() * 255)}.${Math.floor(Math.random() * 255)}.${1 + Math.floor(Math.random() * 250)}` },
    body: JSON.stringify({ city: "jiangcheng" }),
  });
  expect(r.ok, `匿名建号失败 ${r.status}`).toBe(true);
  const cookie = r.headers.get("set-cookie") ?? "";
  const m = /__Host-sid=([^;]+)/.exec(cookie);
  expect(m, `没有会话 cookie：${cookie}`).not.toBeNull();
  return m![1]!;
}

describe.skipIf(!BASE)("整晚：客户端 ↔ 本机 v54 服务器", () => {
  const tables = JSON.parse(wasm.tables_json()) as Tables;

  it("sim 版本对不上时开夜被拒（426），和线上 v53 服务器对 v54 客户端的表现一致", async () => {
    const token = await anon();
    const api = new GameApi({ baseUrl: BASE, fetch: fetch as never, store: memStore(), simVersion: wasm.sim_version() - 1, configHash: wasm.config_hash(), getToken: () => token });
    await api.me();
    await expect(api.startNight()).rejects.toMatchObject({ status: 426 });
    expect(await api.startNight().catch((e) => (e instanceof ApiError ? e.status : 0))).toBe(426);
  });

  it("开夜 → 本地跑完 → 收工提交：服务器重放结果和客户端哈希一致，存档前进一天", async () => {
    const token = await anon();
    const store = memStore();
    const api = new GameApi({ baseUrl: BASE, fetch: fetch as never, store, simVersion: wasm.sim_version(), configHash: wasm.config_hash(), getToken: () => token });
    const me = await api.me();
    expect(me.simVersion).toBe(wasm.sim_version());

    // 白天：走完晨报到经营页（命令真的发给服务器）
    const authed = (url: string, init?: RequestInit) =>
      fetch(`${BASE}${url}`, { ...init, headers: { ...((init?.headers as Record<string, string>) ?? {}), authorization: `Bearer ${token}` } });
    const session = new DaySession({ state: me.state, version: me.version, tables, sim: { apply_command_json: wasm.apply_command_json }, fetchImpl: authed as never });
    for (let i = 0; i < 20 && session.screen.k !== "manage"; i++) {
      const k = session.screen.k;
      const cmd: Command = k === "chapterIntro" ? { type: "ackChapter" } : k === "card" ? { type: "pickCard", choice: 0 } : k === "buff" ? { type: "pickBuff", i: 0 } : { type: "reviewAck" };
      expect(session.apply(cmd)).toEqual({ ok: true });
      await session.flush();
    }
    expect(session.screen.k).toBe("manage");
    expect(session.lastError).toBeNull();
    const dayBefore = session.state.day;
    const versionBefore = session.version;

    // 夜晚：服务器给种子和快照，本地跑完，含点名调人和拍板
    let ended = 0;
    const run = new NightRun({
      api,
      driver: new WasmDriver(wasm),
      hashOf: (r) => wasm.state_hash_json(JSON.stringify(r.state)),
      onSnapshot: () => {},
      onEnd: () => (ended += 1),
    });
    await run.begin(false);
    expect(run.day).toBe(dayBefore);
    const city = JSON.parse(wasm.city_json()) as { venues: number[] };
    run.controller.stepOnce();
    expect(run.callZone(city.venues[0]!, 0)).toBeNull();
    let decided = 0;
    for (let guard = 0; ended === 0 && guard < 4000; guard++) {
      run.controller.stepOnce();
      if (run.snap.dec) {
        expect(run.decide(0)).toBe(true);
        decided += 1;
      }
    }
    expect(ended).toBe(1);

    const fin = await run.finish();
    expect(fin.hashMatch, "服务器重放的哈希应与客户端本地跑出来的一致").toBe(true);
    expect(fin.result.state.day).toBe(dayBefore + 1);
    expect(fin.version).toBeGreaterThan(versionBefore);

    // 服务器上的存档确实前进了
    session.adopt(fin.result.state, fin.version);
    const again = await api.me();
    expect(again.version).toBe(fin.version);
    expect(again.state.day).toBe(dayBefore + 1);
    expect(again.runningNight).toBeNull();
    console.log(`[e2e] 第 ${dayBefore} 晚：拍板 ${decided} 次，输入 ${run.controller.inputs.length} 条，净收入 ${fin.result.net}，存档 v${versionBefore}→v${fin.version}，hashMatch=${fin.hashMatch}`);
  }, 120_000);

  it("夜晚储备用完（no_charges）→ 看 30 秒小知识补一晚：太早领被拒，满 30 秒领到 1 晚，之后能开夜", async () => {
    const token = await anon();
    const api = new GameApi({ baseUrl: BASE, fetch: fetch as never, store: memStore(), simVersion: wasm.sim_version(), configHash: wasm.config_hash(), getToken: () => token });
    const me = await api.me();
    // 新账号储备是满的（games/daijia.jsonc 的 refill.charge_cap）：连开到用完（每晚本地一口气跑完再提交）
    for (let i = 0; i < me.nightCharges; i++) {
      const run = new NightRun({ api, driver: new WasmDriver(wasm), hashOf: (r) => wasm.state_hash_json(JSON.stringify(r.state)), onSnapshot: () => {}, onEnd: () => {} });
      await run.begin(false);
      run.skipToEnd();
      const fin = await run.finish();
      expect(fin.hashMatch).toBe(true);
    }
    // 再开一晚：没储备了
    const err = await api.startNight().then(() => null, (e) => e);
    expect(err).toBeInstanceOf(ApiError);
    expect((err as ApiError).code).toBe("no_charges");
    // 看小知识：开始计时后太早领被拒
    await api.adStart();
    const early = await api.adClaim().then(() => null, (e) => e);
    expect(early).toBeInstanceOf(ApiError);
    // 满 30 秒才领到
    await new Promise((r) => setTimeout(r, 31_000));
    const got = await api.adClaim();
    expect(got.nightCharges).toBe(1);
    const started = await api.startNight();
    expect(started.nightId).toBeGreaterThan(0);
  }, 180_000);
});
