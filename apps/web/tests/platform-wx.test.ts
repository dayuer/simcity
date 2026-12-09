import { afterEach, describe, expect, it, vi } from "vitest";
import { createWxPlatform, randomUUIDv4, resolveUrl, resolveWsUrl, wxFetch, type WxApi, type WxRequestOption } from "../../../platform/web/src/platform/wx";
import { installTextCodec } from "../../minigame/textcodec.js";

/** 假的 wx：request 把调用记下来，由测试决定回调。 */
function fakeWx(over: Partial<WxApi> = {}) {
  const calls: WxRequestOption[] = [];
  const store = new Map<string, string>();
  const aborted: number[] = [];
  const netCbs: ((r: { isConnected: boolean }) => void)[] = [];
  const api: WxApi = {
    request: (o) => {
      calls.push(o);
      return { abort: () => void aborted.push(calls.length) };
    },
    getStorageSync: (k) => store.get(k) ?? "",
    setStorageSync: (k, v) => void store.set(k, v),
    removeStorageSync: (k) => void store.delete(k),
    connectSocket: () => {
      throw new Error("not used");
    },
    createCanvas: () => ({ fake: "canvas" }),
    login: (o) => o.success({ code: "CODE1" }),
    onNetworkStatusChange: (cb) => void netCbs.push(cb),
    offNetworkStatusChange: (cb) => void netCbs.splice(netCbs.indexOf(cb), 1),
    ...over,
  };
  return { api, calls, store, aborted, netCbs };
}

afterEach(() => vi.unstubAllGlobals());

describe("wxFetch：wx.request → Response", () => {
  it("2xx：ok、status、headers 大小写不敏感、json()/text()", async () => {
    const { api, calls } = fakeWx();
    const p = wxFetch(api, "https://sim.example.com", "/api/me", { method: "post", headers: { "X-A": "1" }, body: '{"a":1}' });
    expect(calls[0]).toMatchObject({ url: "https://sim.example.com/api/me", method: "POST", header: { "X-A": "1" }, data: '{"a":1}', dataType: "其他", responseType: "text" });
    calls[0].success({ statusCode: 200, data: '{"ok":true,"n":3}', header: { "Content-Type": "application/json" } });
    const r = await p;
    expect(r.ok).toBe(true);
    expect(r.status).toBe(200);
    expect(r.statusText).toBe("OK");
    expect(r.headers.get("content-type")).toBe("application/json");
    expect(r.headers.has("CONTENT-TYPE")).toBe(true);
    expect(r.headers.get("x-none")).toBeNull();
    expect(await r.clone().text()).toBe('{"ok":true,"n":3}');
    expect(await r.json()).toEqual({ ok: true, n: 3 });
  });

  it("HTTP 错误状态照常 resolve，ok 为 false", async () => {
    const { api, calls } = fakeWx();
    const p = wxFetch(api, undefined, "https://x.test/a");
    calls[0].success({ statusCode: 409, data: '{"error":"night_running"}' });
    const r = await p;
    expect(r.ok).toBe(false);
    expect(r.status).toBe(409);
    expect(await r.json()).toEqual({ error: "night_running" });
  });

  it("微信已经把 JSON 解析成对象时转回字符串；空 body 是空串", async () => {
    const { api, calls } = fakeWx();
    const p1 = wxFetch(api, undefined, "https://x.test/a");
    calls[0].success({ statusCode: 200, data: { a: 1 } });
    expect(await (await p1).json()).toEqual({ a: 1 });
    const p2 = wxFetch(api, undefined, "https://x.test/b");
    calls[1].success({ statusCode: 204, data: undefined });
    expect(await (await p2).text()).toBe("");
  });

  it("网络失败 reject TypeError（和 fetch 一样）", async () => {
    const { api, calls } = fakeWx();
    const p = wxFetch(api, undefined, "https://x.test/a");
    calls[0].fail({ errMsg: "request:fail timeout" });
    await expect(p).rejects.toThrow(/request:fail timeout/);
    await expect(p).rejects.toBeInstanceOf(TypeError);
  });

  it("AbortSignal：已取消直接 reject；请求中取消会 abort 任务；之后的回调被忽略", async () => {
    const { api, calls, aborted } = fakeWx();
    const done = new AbortController();
    done.abort();
    await expect(wxFetch(api, undefined, "https://x.test/a", { signal: done.signal })).rejects.toMatchObject({ name: "AbortError" });
    expect(calls).toHaveLength(0);

    const ac = new AbortController();
    const p = wxFetch(api, undefined, "https://x.test/a", { signal: ac.signal });
    ac.abort();
    await expect(p).rejects.toMatchObject({ name: "AbortError" });
    expect(aborted).toEqual([1]);
    calls[0].success({ statusCode: 200, data: "late" }); // 不应抛错
  });

  it("相对地址必须有 baseUrl；baseUrl 末尾斜杠和路径前导斜杠都能处理", () => {
    expect(resolveUrl("https://a.test/x", undefined)).toBe("https://a.test/x");
    expect(resolveUrl("/api/x", "https://a.test/")).toBe("https://a.test/api/x");
    expect(resolveUrl("api/x", "https://a.test")).toBe("https://a.test/api/x");
    expect(() => resolveUrl("/api/x", undefined)).toThrow(/baseUrl/);
  });

  it("arrayBuffer() 给出 UTF-8 字节", async () => {
    const { api, calls } = fakeWx();
    const p = wxFetch(api, undefined, "https://x.test/a");
    calls[0].success({ statusCode: 200, data: "代驾😀" });
    const buf = await (await p).arrayBuffer();
    expect(Array.from(new Uint8Array(buf))).toEqual(Array.from(new TextEncoder().encode("代驾😀")));
  });
});

describe("createWxPlatform", () => {
  it("storage：空串当作没有；set / get / remove", () => {
    const p = createWxPlatform(fakeWx().api);
    expect(p.name).toBe("wx");
    expect(p.storage.getItem("k")).toBeNull();
    p.storage.setItem("k", "v");
    expect(p.storage.getItem("k")).toBe("v");
    p.storage.removeItem("k");
    expect(p.storage.getItem("k")).toBeNull();
  });

  it("onOnline：只在连上网时触发，取消订阅后不再触发", () => {
    const { api, netCbs } = fakeWx();
    const p = createWxPlatform(api);
    const h = vi.fn();
    const off = p.onOnline(h);
    netCbs[0]({ isConnected: false });
    expect(h).not.toHaveBeenCalled();
    netCbs[0]({ isConnected: true });
    expect(h).toHaveBeenCalledTimes(1);
    off();
    expect(netCbs).toHaveLength(0);
  });

  it("now() 是毫秒、单调不回退，不用 wx.getPerformance（它是微秒）", () => {
    let t = 1000;
    vi.spyOn(Date, "now").mockImplementation(() => t);
    const p = createWxPlatform({ ...fakeWx().api, getPerformance: () => ({ now: () => 5e9 }) } as never);
    expect(p.now()).toBe(1000);
    t = 900;
    expect(p.now()).toBe(1000);
    t = 1016;
    expect(p.now()).toBe(1016);
    vi.restoreAllMocks();
  });

  it("requestFrame：回调收到的是毫秒时钟（忽略 rAF 自己的参数）；cancelFrame 走全局 cancelAnimationFrame", () => {
    let fire: ((t: number) => void) | null = null;
    const raf = vi.fn((cb: (t: number) => void) => {
      fire = cb;
      return 7;
    });
    const caf = vi.fn();
    vi.stubGlobal("requestAnimationFrame", raf);
    vi.stubGlobal("cancelAnimationFrame", caf);
    vi.spyOn(Date, "now").mockReturnValue(4242);
    const p = createWxPlatform(fakeWx().api);
    const got: number[] = [];
    expect(p.requestFrame((t) => got.push(t))).toBe(7);
    fire!(123456789); // 假装是微秒时间戳
    expect(got).toEqual([4242]);
    p.cancelFrame(7);
    expect(caf).toHaveBeenCalledWith(7);
    vi.restoreAllMocks();
  });

  it("createCanvas 直接转给 wx.createCanvas；randomUUID 是 v4 格式", () => {
    const p = createWxPlatform(fakeWx().api);
    expect(p.createCanvas()).toEqual({ fake: "canvas" });
    expect(p.randomUUID()).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
    expect(randomUUIDv4(() => 0)).toBe("00000000-0000-4000-8000-000000000000");
  });

  it("createSocket：readyState 与回调", () => {
    const h: Record<string, (e: any) => void> = {};
    const sent: unknown[] = [];
    let closed: unknown = null;
    const { api } = fakeWx({
      connectSocket: () => ({
        send: (o) => void sent.push(o.data),
        close: (o) => void (closed = o),
        onOpen: (cb) => void (h.open = cb),
        onMessage: (cb) => void (h.message = cb),
        onClose: (cb) => void (h.close = cb),
        onError: (cb) => void (h.error = cb),
      }),
    });
    const s = createWxPlatform(api).createSocket("wss://x.test/ws");
    const got: string[] = [];
    s.onopen = () => got.push("open");
    s.onmessage = (e) => got.push(String(e.data));
    s.onclose = () => got.push("close");
    expect(s.readyState).toBe(0);
    h.open({});
    expect(s.readyState).toBe(1);
    s.send("hi");
    h.message({ data: "m1" });
    s.close(1000, "bye");
    expect(s.readyState).toBe(2);
    h.close({});
    expect(s.readyState).toBe(3);
    expect(sent).toEqual(["hi"]);
    expect(closed).toEqual({ code: 1000, reason: "bye" });
    expect(got).toEqual(["open", "m1", "close"]);
  });

  it("createSocket：相对路径按 baseUrl 转 ws/wss 并透传鉴权请求头", () => {
    const sockOpts: { url: string; header?: Record<string, string> }[] = [];
    const { api } = fakeWx({
      connectSocket: (o) => {
        sockOpts.push(o);
        return {
          send: () => {},
          close: () => {},
          onOpen: () => {},
          onMessage: () => {},
          onClose: () => {},
          onError: () => {},
        };
      },
    });
    expect(resolveWsUrl("/ws", "https://sim.example.com/")).toBe("wss://sim.example.com/ws");
    expect(resolveWsUrl("ws", "http://127.0.0.1:8080")).toBe("ws://127.0.0.1:8080/ws");
    expect(resolveWsUrl("wss://direct.test/ws", undefined)).toBe("wss://direct.test/ws");
    expect(() => resolveWsUrl("/ws", undefined)).toThrow(/baseUrl/);

    const p = createWxPlatform(api, { baseUrl: "https://sim.example.com" });
    p.createSocket("/ws", { authorization: "Bearer tok-1" });
    p.createSocket("/ws");
    expect(sockOpts).toEqual([
      { url: "wss://sim.example.com/ws", header: { authorization: "Bearer tok-1" } },
      { url: "wss://sim.example.com/ws" },
    ]);
  });
});

describe("TextCodec 补丁", () => {
  it("编码解码和原生一致（含 emoji 与落单代理项）", () => {
    const g: Record<string, unknown> = {};
    expect(installTextCodec(g, true)).toBe("polyfill");
    const Enc = g.TextEncoder as new () => { encode(s: string): Uint8Array };
    const Dec = g.TextDecoder as new () => { decode(b: Uint8Array): string };
    for (const s of ["", "abc", "代驾模拟器 ¥1,234", "😀 emoji", "a\ud800b"]) {
      expect(Array.from(new Enc().encode(s))).toEqual(Array.from(new TextEncoder().encode(s)));
      expect(new Dec().decode(new Enc().encode(s))).toBe(new TextDecoder().decode(new TextEncoder().encode(s)));
    }
  });

  it("有原生实现时不覆盖", () => {
    const g = { TextEncoder: class {}, TextDecoder: class {} };
    expect(installTextCodec(g, false)).toBe("native");
  });
});

describe("login：wx.login → code", () => {
  it("成功返回 code；失败和空 code 都 reject", async () => {
    await expect(createWxPlatform(fakeWx().api).login!()).resolves.toBe("CODE1");
    await expect(createWxPlatform(fakeWx({ login: (o) => o.fail({ errMsg: "login:fail" }) }).api).login!()).rejects.toThrow("login:fail");
    await expect(createWxPlatform(fakeWx({ login: (o) => o.success({ code: "" }) }).api).login!()).rejects.toThrow("code");
  });
});
