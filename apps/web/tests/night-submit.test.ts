import { describe, expect, it } from "vitest";
import { ApiError } from "../../../games/daijia/web/core/api/client";
import type { Command, NightFinishResp, State } from "../../../games/daijia/web/core/api/gen";
import { DaySession, type DaySim } from "../../../games/daijia/web/core/day/session";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import { SUBMIT_RETRY_MS, submitNight } from "../../../games/daijia/web/core/night/submit";

const st = (day: number) => ({ day, morningQ: [], chDone: false, won: false, buffOffer: null, chSeen: 1, ch: 0 }) as unknown as State;
const fin = (day: number, version: number, hashMatch: boolean | null = true): NightFinishResp =>
  ({ result: { state: st(day), summary: {} }, version, hashMatch, versionChanged: true }) as unknown as NightFinishResp;
const noSleep = async () => {};

describe("submitNight（收工后台提交）", () => {
  it("断网和 5xx 按退避重试，交上去就停", async () => {
    const waits: number[] = [];
    let n = 0;
    const out = await submitNight(
      async () => {
        n += 1;
        if (n === 1) throw new TypeError("Failed to fetch");
        if (n === 2) throw new ApiError(502, "http_502", {});
        return fin(2, 9);
      },
      async (ms) => void waits.push(ms),
    );
    expect(out.ok).toBe(true);
    expect(n).toBe(3);
    expect(waits).toEqual(SUBMIT_RETRY_MS.slice(0, 2));
  });

  it("维护中和 4xx 不重试", async () => {
    for (const e of [new ApiError(503, "maintenance", {}), new ApiError(404, "not_found", {})]) {
      let n = 0;
      const out = await submitNight(async () => {
        n += 1;
        throw e;
      }, noSleep);
      expect(out).toEqual({ ok: false, error: e });
      expect(n).toBe(1);
    }
  });

  it("重试次数用完就放弃（本地夜晚记录留着，下次开工补交）", async () => {
    let n = 0;
    const out = await submitNight(async () => {
      n += 1;
      throw new TypeError("offline");
    }, noSleep);
    expect(out.ok).toBe(false);
    expect(n).toBe(SUBMIT_RETRY_MS.length + 1);
  });
});

describe("DaySession.settleNight", () => {
  const sim: DaySim = {
    apply_command_json: (state) => {
      const s = JSON.parse(state) as { day: number };
      return JSON.stringify({ state: { ...s, day: s.day + 1 } });
    },
  };
  const tables = {} as Tables;

  it("立刻换成本地结算的存档；收工后发的命令等提交完成，从收工后的版本接着发", async () => {
    const sent: { cmd: Command; v: number }[] = [];
    const s = new DaySession({
      state: st(1),
      version: 5,
      tables,
      sim,
      send: async (cmd, v) => (sent.push({ cmd, v }), { ok: true, version: v + 1, state: st(40) }),
    });
    let release!: () => void;
    const gate = new Promise<void>((r) => (release = r));
    const done = s.settleNight(st(2), async () => (await gate, fin(2, 8)), noSleep);
    expect(s.state.day).toBe(2); // 本地结算，不等服务器
    expect(s.busy).toBe(true);
    s.apply({ type: "ackChapter" });
    await Promise.resolve();
    expect(sent).toEqual([]); // 提交还没回来，命令在排队
    release();
    const out = await done;
    expect(out.ok).toBe(true);
    await s.flush();
    expect(sent).toEqual([{ cmd: { type: "ackChapter" }, v: 8 }]);
    expect(s.version).toBe(9);
    expect(s.busy).toBe(false);
  });

  it("服务器重跑和本地对不上：以服务器为准，并留下提示", async () => {
    const s = new DaySession({ state: st(1), version: 5, tables, sim, send: async () => ({ ok: false, conflict: false, error: "x" }) });
    await s.settleNight(st(2), async () => fin(3, 8, false), noSleep);
    expect(s.state.day).toBe(3);
    expect(s.version).toBe(8);
    expect(s.lastError).toBe("昨晚的账已按服务器核对结果更正");
  });

  it("维护中：通知维护；其他失败：保留本地结算并提示稍后补交", async () => {
    const seen: string[] = [];
    const s = new DaySession({
      state: st(1),
      version: 5,
      tables,
      sim,
      send: async () => ({ ok: false, conflict: false, error: "x" }),
      onMaintenance: (i) => void seen.push(i.text),
    });
    await s.settleNight(st(2), async () => {
      throw new ApiError(503, "maintenance", { text: "升级中", until: null });
    }, noSleep);
    expect(seen).toEqual(["升级中"]);
    await s.settleNight(st(3), async () => {
      throw new ApiError(404, "not_found", {});
    }, noSleep);
    expect(s.state.day).toBe(3);
    expect(s.version).toBe(5);
    expect(s.lastError).toBe("昨晚的结算还没交上去，下次开工时会自动补交");
  });
});
