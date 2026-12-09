import { describe, expect, it, vi } from "vitest";
import { DayCmdQueue, fetchServerSave, postDayCommand } from "../../../games/daijia/web/core/day/api";
import type { State } from "../../../games/daijia/web/core/api/gen";

const fakeState = (cash: number): State => ({ cash } as unknown as State);

describe("day/api", () => {
  it("200 成功时返回服务端新版本与存档", async () => {
    const fetchMock = vi.fn(async () =>
      new Response(JSON.stringify({ version: 5, state: fakeState(1800) }), { status: 200 }),
    );
    const res = await postDayCommand({
      cmd: { type: "hire", senior: false, deposit: false, training: false },
      baseVersion: 4,
      cmdId: "c-1",
      fetchImpl: fetchMock as unknown as typeof fetch,
    });
    expect(res).toEqual({ ok: true, version: 5, state: fakeState(1800) });
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });

  it("409 版本冲突时带回服务端存档以覆盖本地", async () => {
    const fetchMock = vi.fn(async () =>
      new Response(
        JSON.stringify({ code: "version_conflict", version: 9, state: fakeState(999) }),
        { status: 409 },
      ),
    );
    const res = await postDayCommand({
      cmd: { type: "buyUpgrade", key: "heat" },
      baseVersion: 3,
      cmdId: "c-2",
      fetchImpl: fetchMock as unknown as typeof fetch,
    });
    expect(res).toEqual({
      ok: false,
      conflict: true,
      version: 9,
      state: fakeState(999),
      error: "version_conflict",
    });
  });

  it("网络异常时用同一 cmdId 最多重试 3 次", async () => {
    const seenIds: string[] = [];
    let calls = 0;
    const fetchMock = vi.fn(async (_url: string, init?: RequestInit) => {
      seenIds.push(JSON.parse(String(init?.body)).cmdId);
      calls++;
      if (calls < 3) throw new Error("network down");
      return new Response(JSON.stringify({ version: 2, state: fakeState(1200) }), { status: 200 });
    });
    const res = await postDayCommand({
      cmd: { type: "ads" },
      baseVersion: 1,
      cmdId: "retry-same-id",
      fetchImpl: fetchMock as unknown as typeof fetch,
    });
    expect(res.ok).toBe(true);
    expect(seenIds).toEqual(["retry-same-id", "retry-same-id", "retry-same-id"]);
  });

  it("fetchServerSave 在离线/非 200 时返回 null", async () => {
    const off = vi.fn(async () => {
      throw new Error("offline");
    });
    expect(await fetchServerSave(off as unknown as typeof fetch)).toBeNull();
  });

  it("DayCmdQueue 连点三次购买串行发出三条请求，baseVersion 递增，且 409 覆盖本地", async () => {
    let inFlight = 0;
    let maxInFlight = 0;
    const seenBaseVersions: number[] = [];
    const resolvers: Array<() => void> = [];

    const q = new DayCmdQueue({
      version: 1,
      send: async (_cmd, baseVersion) => {
        inFlight++;
        maxInFlight = Math.max(maxInFlight, inFlight);
        seenBaseVersions.push(baseVersion);
        await new Promise<void>((r) => resolvers.push(r));
        inFlight--;
        return { ok: true, version: baseVersion + 1, state: fakeState(1000 - baseVersion * 100) };
      },
      onSync: vi.fn(),
    });

    const p1 = q.enqueue({ type: "buyUpgrade", key: "gps" });
    const p2 = q.enqueue({ type: "buyUpgrade", key: "ebike" });
    const p3 = q.enqueue({ type: "hire", senior: false, deposit: false, training: false });

    // 只有第一条发出，后两条在队列中等待
    await new Promise((r) => setTimeout(r, 0));
    expect(seenBaseVersions).toEqual([1]);
    resolvers.shift()!();
    await p1;

    await new Promise((r) => setTimeout(r, 0));
    expect(seenBaseVersions).toEqual([1, 2]);
    resolvers.shift()!();
    await p2;

    await new Promise((r) => setTimeout(r, 0));
    expect(seenBaseVersions).toEqual([1, 2, 3]);
    resolvers.shift()!();
    await p3;

    expect(maxInFlight).toBe(1);

    // 409 冲突时覆盖本地并同步后续版本
    const onConflict = vi.fn();
    const serverState = fakeState(555);
    const q2 = new DayCmdQueue({
      version: 2,
      send: async () => ({ ok: false, conflict: true, version: 7, state: serverState, error: "version_conflict" }),
      onSync: vi.fn(),
      onConflict,
    });
    await q2.enqueue({ type: "hire", senior: false, deposit: false, training: false });
    expect(onConflict).toHaveBeenCalledWith(7, serverState, "version_conflict");
  });
});
