import type { Platform, SocketLike } from "./index";

// 所有全局都在调用时才取，这样测试里 vi.stubGlobal 能生效，Node 环境下也不会在加载时就报错。
export const webPlatform: Platform = {
  name: "web",
  fetch: (url, init) => globalThis.fetch(url, init),
  storage: {
    getItem: (k) => globalThis.localStorage.getItem(k),
    setItem: (k, v) => globalThis.localStorage.setItem(k, v),
    removeItem: (k) => globalThis.localStorage.removeItem(k),
  },
  createSocket: (url) => new WebSocket(url) as unknown as SocketLike,
  createCanvas: () => document.createElement("canvas"),
  requestFrame: (cb) =>
    typeof globalThis.requestAnimationFrame === "function"
      ? globalThis.requestAnimationFrame(cb)
      : (setTimeout(() => cb(Date.now()), 16) as unknown as number),
  cancelFrame: (id) =>
    typeof globalThis.cancelAnimationFrame === "function"
      ? globalThis.cancelAnimationFrame(id)
      : clearTimeout(id as unknown as ReturnType<typeof setTimeout>),
  now: () => performance.now(),
  // 原先 day/api.ts 的 newCmdId 里的回退逻辑搬到这里：没有 randomUUID 时用时间戳 + 随机串。
  randomUUID: () =>
    typeof globalThis.crypto?.randomUUID === "function"
      ? globalThis.crypto.randomUUID()
      : `cmd-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`,
  onOnline: (handler) => {
    if (typeof globalThis.addEventListener !== "function") return () => {};
    globalThis.addEventListener("online", handler);
    return () => globalThis.removeEventListener("online", handler);
  },
};
