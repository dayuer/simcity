import { describe, expect, it } from "vitest";
import { ApiError, GameApi, NetworkError } from "../../../games/daijia/web/core/api/client";
import { LoginError, TokenStore, TOKEN_KEY, runLogin, type LoginPhase } from "../../../games/daijia/web/core/login";

const memStore = () => {
  const m = new Map<string, string>();
  return { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), removeItem: (k: string) => void m.delete(k), m };
};
const ME = { playerId: 1 } as never;

function deps(over: { me?: () => Promise<never>; wxLogin?: (c: string) => Promise<string>; code?: () => Promise<string> } = {}) {
  const store = memStore();
  const phases: LoginPhase[] = [];
  const calls: string[] = [];
  const tokens = new TokenStore(store);
  return {
    store, phases, calls, tokens,
    d: {
      api: {
        me: over.me ?? (async () => { calls.push("me"); return ME; }),
        wxLogin: over.wxLogin ?? (async (c: string) => { calls.push(`wx:${c}`); return "tok1"; }),
      },
      tokens,
      wxCode: over.code ?? (async () => "CODE"),
      onPhase: (p: LoginPhase) => phases.push(p),
    },
  };
}

describe("runLogin", () => {
  it("没有 token：wx.login → 换 token → me，并存下 token", async () => {
    const x = deps();
    await expect(runLogin(x.d)).resolves.toBe(ME);
    expect(x.calls).toEqual(["wx:CODE", "me"]);
    expect(x.phases).toEqual(["wx-login", "exchanging", "loading"]);
    expect(x.store.m.get(TOKEN_KEY)).toBe("tok1");
  });
  it("有 token 且有效：直接 me，不再 wx.login", async () => {
    const x = deps();
    x.tokens.set("old");
    await runLogin(x.d);
    expect(x.calls).toEqual(["me"]);
    expect(x.phases).toEqual(["checking"]);
  });
  it("token 失效（401）：清掉后重新登录；断网则保留 token 并报网络错误", async () => {
    let n = 0;
    const x = deps({
      me: async () => {
        n += 1;
        if (n === 1) throw new ApiError(401, "unauthorized", {});
        return ME;
      },
    });
    x.tokens.set("stale");
    await runLogin(x.d);
    expect(x.tokens.get()).toBe("tok1");

    const y = deps({ me: async () => { throw new NetworkError("x"); } });
    y.tokens.set("keep");
    await expect(runLogin(y.d)).rejects.toMatchObject({ kind: "network" });
    expect(y.tokens.get()).toBe("keep");
  });
  it("错误翻译成玩家能看懂的话", async () => {
    const run = (e: unknown) => runLogin(deps({ wxLogin: async () => { throw e; } }).d).catch((x: LoginError) => x);
    expect(await run(new ApiError(503, "wx_unavailable", {}))).toMatchObject({ kind: "unavailable" });
    expect(await run(new ApiError(426, "reload", {}))).toMatchObject({ kind: "update" });
    expect(await run(new ApiError(401, "wx_login_failed", {}))).toMatchObject({ kind: "banned" });
    expect(await run(new Error("wx.login 失败"))).toMatchObject({ kind: "other", message: "登录失败：wx.login 失败" });
  });
});

describe("GameApi Bearer", () => {
  it("有 token 带 Authorization，没有就不带；wxLogin 取回 token", async () => {
    const seen: (Record<string, string> | undefined)[] = [];
    let token: string | null = null;
    const api = new GameApi({
      fetch: async (_u, init) => {
        seen.push(init?.headers as Record<string, string>);
        return new Response(JSON.stringify({ token: "T" }), { status: 200 });
      },
      store: memStore(),
      simVersion: 1,
      getToken: () => token,
    });
    expect(await api.wxLogin("c")).toBe("T");
    token = "T";
    await api.request("GET", "/api/me");
    expect(seen[0]?.authorization).toBeUndefined();
    expect(seen[1]?.authorization).toBe("Bearer T");
  });
});
