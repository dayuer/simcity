import { describe, expect, it, vi } from "vitest";
import { ApiError, FetchLike, GameApi, KeyValueStore, NetworkError } from "../../../games/daijia/web/core/api";

/** 内存里的 KeyValueStore，模拟 localStorage。 */
function memoryStore(): KeyValueStore & { map: Map<string, string> } {
  const map = new Map<string, string>();
  return {
    map,
    getItem: (k) => map.get(k) ?? null,
    setItem: (k, v) => void map.set(k, v),
    removeItem: (k) => void map.delete(k),
  };
}

function json(status: number, body: unknown): Response {
  return new Response(body === undefined ? null : JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

type Step = Response | Error | ((url: string, init?: RequestInit) => Response);

/** 按顺序返回预设的结果，并记录每次调用。 */
function scripted(steps: Step[]) {
  const calls: { url: string; init?: RequestInit }[] = [];
  let i = 0;
  const fetch: FetchLike = async (url, init) => {
    calls.push({ url, init });
    const step = steps[i++];
    if (step === undefined) throw new Error("没有预设的响应了：" + url);
    if (step instanceof Error) throw step;
    if (typeof step === "function") return step(url, init);
    return step;
  };
  return { fetch, calls };
}

const bodyOf = (init?: RequestInit) => JSON.parse(String(init?.body ?? "null"));

function api(opts: Partial<ConstructorParameters<typeof GameApi>[0]> & { fetch: FetchLike }) {
  return new GameApi({ store: memoryStore(), simVersion: 3, newCmdId: () => "cmd-fixed", ...opts });
}

describe("cmd", () => {
  it("sends the same cmdId on every network retry, then succeeds", async () => {
    const net = new TypeError("fetch failed");
    const { fetch, calls } = scripted([net, net, json(200, { version: 2, state: { cash: 90 } })]);
    const g = api({ fetch, newCmdId: () => "c-1" });
    const out = await g.cmd({ type: "hire", senior: false, deposit: false, training: false }, 1);
    expect(out).toEqual({ version: 2, state: { cash: 90 } });
    expect(calls).toHaveLength(3);
    expect(calls.map((c) => bodyOf(c.init).cmdId)).toEqual(["c-1", "c-1", "c-1"]);
    expect(g.localSave).toEqual({ version: 2, state: { cash: 90 } });
  });

  it("gives up after 3 network retries", async () => {
    const net = new TypeError("fetch failed");
    const { fetch, calls } = scripted([net, net, net, net]);
    const g = api({ fetch });
    await expect(g.cmd({ type: "hire", senior: false, deposit: false, training: false }, 1)).rejects.toBeInstanceOf(NetworkError);
    expect(calls).toHaveLength(4);
  });

  it("409 version_conflict overwrites the local save with the server's", async () => {
    const onVersionConflict = vi.fn();
    const { fetch } = scripted([json(409, { error: "version_conflict", version: 5, state: { cash: 7 } })]);
    const g = api({ fetch, hooks: { onVersionConflict } });
    await expect(g.cmd({ type: "hire", senior: false, deposit: false, training: false }, 1)).rejects.toMatchObject({ status: 409, code: "version_conflict" });
    expect(onVersionConflict).toHaveBeenCalledWith({ cash: 7 }, 5);
    expect(g.localSave).toEqual({ version: 5, state: { cash: 7 } });
  });

  it("does not retry a server answer (only network failures are retried)", async () => {
    const { fetch, calls } = scripted([json(400, { error: "cmd_rejected", reason: "not_enough_cash" })]);
    const g = api({ fetch });
    const err = await g.cmd({ type: "hire", senior: false, deposit: false, training: false }, 1).catch((e: unknown) => e);
    expect(err).toBeInstanceOf(ApiError);
    expect((err as ApiError).body).toEqual({ error: "cmd_rejected", reason: "not_enough_cash" });
    expect(calls).toHaveLength(1);
  });
});

describe("server status handling", () => {
  it("426 asks the page to reload with the server's sim version", async () => {
    const onReload = vi.fn();
    const { fetch } = scripted([json(426, { error: "reload", simVersion: 9 })]);
    const g = api({ fetch, hooks: { onReload } });
    await expect(g.startNight()).rejects.toMatchObject({ status: 426, code: "reload" });
    expect(onReload).toHaveBeenCalledWith(9);
  });
});

describe("401 and cities", () => {
  it("401 is thrown as ApiError without any retry", async () => {
    const { fetch, calls } = scripted([json(401, { error: "unauthorized" })]);
    const g = api({ fetch });
    await expect(g.me()).rejects.toMatchObject({ status: 401, code: "unauthorized" });
    expect(calls).toHaveLength(1);
  });

  it("cities() calls GET /api/cities and returns the list", async () => {
    const list = [{ code: "jiangcheng", name: "江城" }];
    const { fetch, calls } = scripted([json(200, list)]);
    const g = api({ fetch });
    expect(await g.cities()).toEqual(list);
    expect(calls.map((c) => [c.url, c.init?.method])).toEqual([["/api/cities", "GET"]]);
  });

  it("anon() sends city code from the list", async () => {
    const { fetch, calls } = scripted([json(201, { recoveryCode: "ABCD-EFGH-JKLM-NPQR" })]);
    const g = api({ fetch });
    const out = await g.anon("jiangcheng");
    expect(out.recoveryCode).toBe("ABCD-EFGH-JKLM-NPQR");
    expect(calls.map((c) => [c.url, c.init?.method, bodyOf(c.init)])).toEqual([
      ["/api/auth/anon", "POST", { city: "jiangcheng" }],
    ]);
  });

  it("me() exposes cityCode and cityName", async () => {
    const me = { playerId: 1, companyName: null, cityCode: "jiangcheng", cityName: "江城", simVersion: 1, version: 1, state: {} };
    const { fetch } = scripted([json(200, me)]);
    const out = await api({ fetch }).me();
    expect(out.cityName).toBe("江城");
    expect(out.cityCode).toBe("jiangcheng");
  });
});

describe("night: local record survives a reload and resumes", () => {
  it("keeps seed, snapshot and input locally, and finishes after a reload", async () => {
    const store = memoryStore();
    const start = json(200, { nightId: 42, seed: 777, start: { cash: 10 }, ctx: { ownedSlots: [] }, startedAt: 1 });
    const { fetch: f1 } = scripted([start]);
    const first = api({ fetch: f1, store });
    await first.startNight();
    first.recordInput({ tick: 3, type: "callZone", lot: 12 });

    // 「刷新页面」：新的实例，同一份本地存储；这时断网，提交失败，记录必须保留。
    const net = new TypeError("offline");
    const afterReload = api({ fetch: scripted([net]).fetch, store });
    const pending = afterReload.pendingNight();
    expect(pending).toMatchObject({ nightId: 42, seed: 777, inputLog: [{ tick: 3, type: "callZone", lot: 12 }] });
    await expect(afterReload.finishNight("h1")).rejects.toBeInstanceOf(NetworkError);
    expect(afterReload.pendingNight()).not.toBeNull();

    // 恢复网络后续交：成功，记录清掉。
    const { fetch: f3, calls } = scripted([json(200, { result: { net: 5 }, version: 4, hashMatch: true, versionChanged: true })]);
    const later = api({ fetch: f3, store });
    const out = await later.finishNight("h1");
    expect(out.hashMatch).toBe(true);
    expect(bodyOf(calls[0].init)).toEqual({
      nightId: 42,
      inputLog: [{ tick: 3, type: "callZone", lot: 12 }],
      clientHash: "h1",
      checkpoints: [],
    });
    expect(later.pendingNight()).toBeNull();
  });

  it("startNight: 服务器说已经有一晚在跑（409 night_running），错误里带着那一晚的数据", async () => {
    const running = { nightId: 42, seed: 777, start: { cash: 10 }, ctx: { ownedSlots: [] }, startedAt: 1 };
    const g = api({ fetch: scripted([json(409, { error: "night_running", ...running })]).fetch });
    await expect(g.startNight()).rejects.toMatchObject({ status: 409, code: "night_running", body: { nightId: 42 } });
    expect(g.pendingNight()).toBeNull(); // 没有当成一次新开夜记下来
  });

  it("refuses to record input without a running night", () => {
    const g = api({ fetch: scripted([]).fetch });
    expect(() => g.recordInput({ tick: 0, type: "callZone", lot: 12 })).toThrow("没有进行中的夜晚");
  });
});

describe("settleRunningNight: 卡住的一晚按本地记录补结算", () => {
  // 响应体只能读一次，每个用例各取一个新的
  const finished = () => json(200, { result: { state: { cash: 99 }, summary: {} }, version: 8, hashMatch: null, versionChanged: true });

  it("本地有这一晚的记录：把记录的操作交上去结算，之后清掉本地记录", async () => {
    const store = memoryStore();
    const first = api({ fetch: scripted([json(200, { nightId: 42, seed: 7, start: {}, ctx: {}, startedAt: 1 })]).fetch, store });
    await first.startNight();
    first.recordInput({ tick: 3, type: "callZone", lot: 12 });

    // 「刷新页面」后点开始今晚，被告知有一晚在跑
    const { fetch, calls } = scripted([finished()]);
    const g = api({ fetch, store });
    const out = await g.settleRunningNight({ nightId: 42 });
    expect(out.version).toBe(8);
    expect(calls[0]!.url).toContain("/api/daijia/run/finish");
    expect(bodyOf(calls[0]!.init)).toEqual({
      nightId: 42,
      inputLog: [{ tick: 3, type: "callZone", lot: 12 }],
      clientHash: null,
      checkpoints: [],
    });
    expect(g.pendingNight()).toBeNull();
    expect(g.localSave).toBeNull();
  });

  it("本地没有记录（换了设备或清了缓存）：按没有任何操作结算，和 2 小时自动结算一样", async () => {
    const { fetch, calls } = scripted([finished()]);
    const g = api({ fetch });
    await g.settleRunningNight({ nightId: 42 });
    expect(bodyOf(calls[0]!.init)).toEqual({ nightId: 42, inputLog: [], clientHash: null, checkpoints: [] });
  });

  it("本地记录是另一晚的：不拿它的操作去交这一晚，也不清掉它", async () => {
    const store = memoryStore();
    const old = api({ fetch: scripted([json(200, { nightId: 41, seed: 7, start: {}, ctx: {}, startedAt: 1 })]).fetch, store });
    await old.startNight();
    old.recordInput({ tick: 1, type: "callZone", lot: 3 });

    const { fetch, calls } = scripted([finished()]);
    const g = api({ fetch, store });
    await g.settleRunningNight({ nightId: 42 });
    expect(bodyOf(calls[0]!.init).inputLog).toEqual([]);
    expect(g.pendingNight()).toMatchObject({ nightId: 41 });
  });

  it("服务器没有给出夜晚编号：不发请求，直接报错", async () => {
    const { fetch, calls } = scripted([]);
    const g = api({ fetch });
    await expect(g.settleRunningNight({})).rejects.toThrow("没有给出未结算的夜晚");
    await expect(g.settleRunningNight({ nightId: "x" })).rejects.toThrow("没有给出未结算的夜晚");
    expect(calls).toHaveLength(0);
  });

  it("补结算时网络失败：本地记录保留，之后还能再试", async () => {
    const store = memoryStore();
    const first = api({ fetch: scripted([json(200, { nightId: 42, seed: 7, start: {}, ctx: {}, startedAt: 1 })]).fetch, store });
    await first.startNight();
    first.recordInput({ tick: 3, type: "callZone", lot: 12 });
    const g = api({ fetch: scripted([new TypeError("offline")]).fetch, store });
    await expect(g.settleRunningNight({ nightId: 42 })).rejects.toBeInstanceOf(NetworkError);
    expect(g.pendingNight()).toMatchObject({ nightId: 42 });
  });
});
