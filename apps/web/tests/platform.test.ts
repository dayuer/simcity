import { afterEach, describe, expect, it, vi } from "vitest";

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.resetModules();
});

describe("core/platform", () => {
  it("没注册时 getPlatform 报明确的错", async () => {
    vi.resetModules();
    const { getPlatform } = await import("../../../platform/web/src/platform");
    expect(() => getPlatform()).toThrow(/平台层还没注册/);
  });

  it("注册后 getPlatform 返回注册的实现", async () => {
    vi.resetModules();
    const { getPlatform, setPlatform } = await import("../../../platform/web/src/platform");
    const fake = { name: "web" } as never;
    setPlatform(fake);
    expect(getPlatform()).toBe(fake);
  });

  it("platformFetch 把字符串、URL、Request 都转成字符串地址交给平台", async () => {
    vi.resetModules();
    const { platformFetch, setPlatform } = await import("../../../platform/web/src/platform");
    const calls: string[] = [];
    setPlatform({ fetch: async (u: string) => (calls.push(u), new Response("{}")) } as never);
    await platformFetch("/a");
    await platformFetch(new URL("http://x.test/b"));
    await platformFetch(new Request("http://x.test/c"));
    expect(calls).toEqual(["/a", "http://x.test/b", "http://x.test/c"]);
  });
});

describe("platform/web", () => {
  it("storage 读写走 globalThis.localStorage（每次调用时才取，方便测试替换）", async () => {
    const mem = new Map<string, string>();
    vi.stubGlobal("localStorage", {
      getItem: (k: string) => mem.get(k) ?? null,
      setItem: (k: string, v: string) => void mem.set(k, v),
      removeItem: (k: string) => void mem.delete(k),
    });
    const { webPlatform } = await import("../../../platform/web/src/platform/web");
    webPlatform.storage.setItem("k", "v");
    expect(webPlatform.storage.getItem("k")).toBe("v");
    webPlatform.storage.removeItem("k");
    expect(webPlatform.storage.getItem("k")).toBeNull();
  });

  it("没有 requestAnimationFrame 时退回 16ms 定时器", async () => {
    vi.useFakeTimers();
    vi.stubGlobal("requestAnimationFrame", undefined);
    const { webPlatform } = await import("../../../platform/web/src/platform/web");
    const cb = vi.fn();
    webPlatform.requestFrame(cb);
    expect(cb).not.toHaveBeenCalled();
    vi.advanceTimersByTime(16);
    expect(cb).toHaveBeenCalledTimes(1);
  });

  it("cancelFrame 能取消定时器退路", async () => {
    vi.useFakeTimers();
    vi.stubGlobal("requestAnimationFrame", undefined);
    vi.stubGlobal("cancelAnimationFrame", undefined);
    const { webPlatform } = await import("../../../platform/web/src/platform/web");
    const cb = vi.fn();
    const id = webPlatform.requestFrame(cb);
    webPlatform.cancelFrame(id);
    vi.advanceTimersByTime(100);
    expect(cb).not.toHaveBeenCalled();
  });
});
