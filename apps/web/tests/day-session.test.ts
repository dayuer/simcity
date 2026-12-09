import { describe, expect, it } from "vitest";
import { DaySession, type DaySim } from "../../../games/daijia/web/core/day/session";
import type { DayCmdResult } from "../../../games/daijia/web/core/day/api";
import type { Command, State } from "../../../games/daijia/web/core/api/gen";
import type { Tables } from "../../../games/daijia/web/core/day/tables";

// 假 sim：每条命令把 state.day 加 1；"bad" 命令返回错误。
const sim: DaySim = {
  apply_command_json: (state, cmd) => {
    const c = JSON.parse(cmd) as { type: string };
    if (c.type === "bad") return JSON.stringify({ error: "不行" });
    const s = JSON.parse(state) as { day: number };
    return JSON.stringify({ state: { ...s, day: s.day + 1 } });
  },
};
const st = (day: number) => ({ day, morningQ: [], chDone: false, won: false, buffOffer: null, chSeen: 1, ch: 0 }) as unknown as State;
const tables = {} as Tables;

function mk(send: (cmd: Command, v: number) => Promise<DayCmdResult>) {
  return new DaySession({ state: st(1), version: 5, tables, sim, send });
}

describe("DaySession", () => {
  it("第 5 章通关：先是大事记页，ackChronicle 之后才是跳年页（不发命令）", () => {
    let sent = 0;
    const jump5 = { ...st(1), ch: 5, jumpReport: { fromCh: 4, years: 2, bankrupt: false, text: "…", lines: [] } } as unknown as State;
    const s = new DaySession({ state: jump5, version: 5, tables, sim, send: async () => (sent++, { ok: true, version: 6, state: jump5 }) });
    let n = 0;
    s.onChange(() => n++);
    expect(s.screen.k).toBe("chronicle");
    s.ackChronicle();
    expect(s.screen.k).toBe("jump");
    expect(n).toBe(1);
    expect(sent).toBe(0);
  });
  it("本地先生效，同步成功后版本号前进，服务器存档覆盖本地", async () => {
    const s = mk(async (_c, v) => ({ ok: true, version: v + 1, state: st(100) }));
    expect(s.apply({ type: "ackChapter" })).toEqual({ ok: true });
    expect(s.state.day).toBe(2); // 乐观结果
    expect(s.busy).toBe(true);
    await s.flush();
    expect(s.busy).toBe(false);
    expect(s.version).toBe(6);
    expect(s.state.day).toBe(100); // 服务器的
  });
  it("sim 拒绝的命令不入队、不改本地", () => {
    let sent = 0;
    const s = mk(async (_c, v) => (sent++, { ok: true, version: v + 1, state: st(1) }));
    expect(s.apply({ type: "bad" } as unknown as Command)).toEqual({ ok: false, error: "不行" });
    expect(s.state.day).toBe(1);
    expect(sent).toBe(0);
  });
  it("连发两条：中间那次同步不覆盖更新的本地状态，只有最后一次才采纳服务器存档", async () => {
    const s = mk(async (_c, v) => ({ ok: true, version: v + 1, state: st(50 + v) }));
    s.apply({ type: "ackChapter" });
    s.apply({ type: "pickCard", choice: 0 });
    expect(s.state.day).toBe(3);
    await s.flush();
    expect(s.version).toBe(7);
    expect(s.state.day).toBe(56); // 第二次同步的 50 + 6
  });
  it("409 冲突：用服务器存档覆盖，并留下提示", async () => {
    const s = mk(async (_c, v) => ({ ok: false, conflict: true, version: v + 3, state: st(77), error: "version_conflict" }));
    s.apply({ type: "ackChapter" });
    await s.flush();
    expect(s.state.day).toBe(77);
    expect(s.version).toBe(8);
    expect(s.lastError).toBe("存档已与服务器同步");
  });
  it("网络错误：本地保持乐观结果，lastError 记下原因；订阅者每次变化都收到通知", async () => {
    const s = mk(async () => ({ ok: false, conflict: false, error: "断网" }));
    let n = 0;
    const off = s.onChange(() => (n += 1));
    s.apply({ type: "ackChapter" });
    await s.flush();
    await Promise.resolve();
    expect(s.state.day).toBe(2);
    expect(s.lastError).toBe("断网");
    expect(n).toBeGreaterThanOrEqual(2);
    off();
    const before = n;
    s.apply({ type: "ackChapter" });
    expect(n).toBe(before);
  });
  it("adopt：收工后换成服务器的新存档和版本，之后的命令从新版本接着发，并通知订阅者", async () => {
    const seen: number[] = [];
    const s = mk(async (_c, v) => (seen.push(v), { ok: true, version: v + 1, state: st(1) }));
    let n = 0;
    s.onChange(() => (n += 1));
    s.adopt(st(50), 40);
    expect(s.state.day).toBe(50);
    expect(s.version).toBe(40);
    expect(n).toBe(1);
    s.apply({ type: "ackChapter" });
    await s.flush();
    expect(seen).toEqual([40]); // 基于新版本，不是旧的 5
  });
});
