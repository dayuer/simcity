// 微信小游戏的平台实现。wx 全局在调用时才取（也可以注入假的），所以 Node 里能单测。
// 注意：小游戏里第一次 wx.createCanvas() 得到的是屏幕主画布，之后的才是离屏画布；
// 入口要先自己建好主画布，再让 core / art 通过 platform.createCanvas() 要离屏画布。

import type { Platform, SocketLike } from "./index";

/** 用到的那一小部分 wx API（测试里按这个形状造假的）。 */
export interface WxApi {
  request(opt: WxRequestOption): WxRequestTask | void;
  getStorageSync(key: string): unknown;
  setStorageSync(key: string, value: string): void;
  removeStorageSync(key: string): void;
  connectSocket(opt: { url: string; header?: Record<string, string> }): WxSocketTask;
  createCanvas(): unknown;
  login(opt: { success(res: { code: string }): void; fail(err: { errMsg?: string }): void }): void;
  onNetworkStatusChange(cb: (res: { isConnected: boolean }) => void): void;
  offNetworkStatusChange?(cb: (res: { isConnected: boolean }) => void): void;
}

export interface WxRequestOption {
  url: string;
  method?: string;
  header?: Record<string, string>;
  data?: string | ArrayBuffer;
  dataType?: string;
  responseType?: string;
  timeout?: number;
  success(res: { statusCode: number; data: unknown; header?: Record<string, string> }): void;
  fail(err: { errMsg?: string }): void;
}

export interface WxRequestTask {
  abort?(): void;
}

export interface WxSocketTask {
  send(opt: { data: string; fail?: (e: unknown) => void }): void;
  close(opt: { code?: number; reason?: string }): void;
  onOpen(cb: (res: unknown) => void): void;
  onMessage(cb: (res: { data: unknown }) => void): void;
  onClose(cb: (res: unknown) => void): void;
  onError(cb: (res: unknown) => void): void;
}

export interface WxPlatformOptions {
  /** 服务器根地址（例如 https://sim.yaodriver.com）。wx.request 只认绝对地址，相对路径会拼在它后面。 */
  baseUrl?: string;
}

const STATUS_TEXT: Record<number, string> = {
  200: "OK", 201: "Created", 204: "No Content", 400: "Bad Request", 401: "Unauthorized", 403: "Forbidden",
  404: "Not Found", 409: "Conflict", 426: "Upgrade Required", 429: "Too Many Requests",
  500: "Internal Server Error", 502: "Bad Gateway", 503: "Service Unavailable",
};

/** 够用的 Headers：大小写不敏感的 get / has / forEach。 */
class WxHeaders {
  private map = new Map<string, string>();
  constructor(src?: Record<string, unknown>) {
    if (src) for (const k of Object.keys(src)) this.map.set(k.toLowerCase(), String(src[k]));
  }
  get(name: string): string | null {
    return this.map.get(name.toLowerCase()) ?? null;
  }
  has(name: string): boolean {
    return this.map.has(name.toLowerCase());
  }
  forEach(cb: (value: string, key: string) => void): void {
    this.map.forEach((v, k) => cb(v, k));
  }
}

/**
 * 小游戏里没有 Response。这里造一个够 core 用的：ok / status / statusText / headers / url / json / text / arrayBuffer / clone。
 * body 是 wx.request 拿到的字符串（dataType 设成「其他」，不让微信自己 JSON.parse）。
 */
export class WxResponse {
  readonly ok: boolean;
  readonly statusText: string;
  readonly headers: WxHeaders;
  readonly redirected = false;
  readonly type = "basic";
  bodyUsed = false;
  constructor(
    private body: string,
    readonly status: number,
    headers: Record<string, unknown> | undefined,
    readonly url: string,
  ) {
    this.ok = status >= 200 && status < 300;
    this.statusText = STATUS_TEXT[status] ?? "";
    this.headers = new WxHeaders(headers);
  }
  async text(): Promise<string> {
    this.bodyUsed = true;
    return this.body;
  }
  async json(): Promise<unknown> {
    this.bodyUsed = true;
    return JSON.parse(this.body);
  }
  async arrayBuffer(): Promise<ArrayBuffer> {
    this.bodyUsed = true;
    const bytes = utf8Bytes(this.body);
    return bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer;
  }
  clone(): WxResponse {
    const h: Record<string, unknown> = {};
    this.headers.forEach((v, k) => (h[k] = v));
    return new WxResponse(this.body, this.status, h, this.url);
  }
}

/** UTF-8 编码（不依赖 TextEncoder：小游戏里可能没有）。 */
function utf8Bytes(str: string): Uint8Array {
  const out: number[] = [];
  for (let i = 0; i < str.length; i++) {
    let c = str.charCodeAt(i);
    if (c >= 0xd800 && c <= 0xdbff && i + 1 < str.length && str.charCodeAt(i + 1) >= 0xdc00 && str.charCodeAt(i + 1) <= 0xdfff) {
      c = 0x10000 + ((c - 0xd800) << 10) + (str.charCodeAt(i + 1) - 0xdc00);
      i++;
    } else if (c >= 0xd800 && c <= 0xdfff) c = 0xfffd;
    if (c < 0x80) out.push(c);
    else if (c < 0x800) out.push(0xc0 | (c >> 6), 0x80 | (c & 63));
    else if (c < 0x10000) out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
    else out.push(0xf0 | (c >> 18), 0x80 | ((c >> 12) & 63), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
  }
  return new Uint8Array(out);
}

/** 把 fetch 的 headers 参数摊平成普通对象。 */
function flattenHeaders(h: RequestInit["headers"] | undefined): Record<string, string> {
  const out: Record<string, string> = {};
  if (!h) return out;
  if (Array.isArray(h)) {
    for (const [k, v] of h) out[k] = v;
  } else if (typeof (h as Headers).forEach === "function") {
    (h as Headers).forEach((v, k) => (out[k] = v));
  } else {
    for (const k of Object.keys(h)) out[k] = String((h as Record<string, string>)[k]);
  }
  return out;
}

/** 相对路径拼上服务器根地址；已经是绝对地址的原样返回。 */
export function resolveUrl(url: string, baseUrl: string | undefined): string {
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(url)) return url;
  if (!baseUrl) throw new Error(`wx.request 需要绝对地址，但收到 ${url}，且没有配置 baseUrl`);
  return baseUrl.replace(/\/+$/, "") + (url.startsWith("/") ? url : `/${url}`);
}

/** WebSocket 地址解析：绝对 ws/wss 原样返回；相对路径按 baseUrl 将 http(s) 转为 ws(s)。 */
export function resolveWsUrl(url: string, baseUrl: string | undefined): string {
  if (/^wss?:\/\//i.test(url)) return url;
  if (/^https?:\/\//i.test(url)) return url.replace(/^http/i, "ws");
  if (!baseUrl) throw new Error(`wx.connectSocket 需要绝对地址，但收到 ${url}，且没有配置 baseUrl`);
  const wsBase = baseUrl.replace(/\/+$/, "").replace(/^http/i, "ws");
  return wsBase + (url.startsWith("/") ? url : `/${url}`);
}

/** fetch → wx.request。网络失败 reject（和 fetch 一样），HTTP 错误状态照常 resolve，由调用方看 ok。 */
export function wxFetch(api: Pick<WxApi, "request">, baseUrl: string | undefined, url: string, init?: RequestInit): Promise<Response> {
  const full = resolveUrl(url, baseUrl);
  return new Promise<Response>((resolve, reject) => {
    const signal = init?.signal ?? undefined;
    if (signal?.aborted) {
      reject(abortError());
      return;
    }
    let settled = false;
    let task: WxRequestTask | void;
    const onAbort = () => {
      if (settled) return;
      settled = true;
      try {
        task?.abort?.();
      } catch {
        /* 取消失败无所谓 */
      }
      reject(abortError());
    };
    signal?.addEventListener?.("abort", onAbort);
    const body = init?.body;
    task = api.request({
      url: full,
      method: (init?.method ?? "GET").toUpperCase(),
      header: flattenHeaders(init?.headers),
      data: typeof body === "string" ? body : body instanceof ArrayBuffer ? body : undefined,
      dataType: "其他",
      responseType: "text",
      success: (res) => {
        if (settled) return;
        settled = true;
        signal?.removeEventListener?.("abort", onAbort);
        const data = res.data;
        // 微信偶尔会已经把 JSON 解析成对象（旧基础库忽略 dataType）：转回字符串，保持 Response 语义
        const text = typeof data === "string" ? data : data === undefined || data === null ? "" : JSON.stringify(data);
        resolve(new WxResponse(text, res.statusCode, res.header, full) as unknown as Response);
      },
      fail: (err) => {
        if (settled) return;
        settled = true;
        signal?.removeEventListener?.("abort", onAbort);
        reject(new TypeError(`网络请求失败：${err?.errMsg ?? "未知错误"}`));
      },
    });
  });
}

function abortError(): Error {
  const e = new Error("请求已取消");
  e.name = "AbortError";
  return e;
}

/** wx.connectSocket → SocketLike（readyState 数值和 WebSocket 一致：0 连接中 1 打开 2 关闭中 3 已关闭）。 */
export function wxSocket(
  api: Pick<WxApi, "connectSocket">,
  baseUrl: string | undefined,
  url: string,
  headers?: Record<string, string>,
): SocketLike {
  const full = resolveWsUrl(url, baseUrl);
  const hasHeaders = headers && Object.keys(headers).length > 0;
  const task = api.connectSocket(hasHeaders ? { url: full, header: headers } : { url: full });
  const sock: SocketLike & { readyState: number } = {
    readyState: 0,
    send(data: string) {
      task.send({ data });
    },
    close(code?: number, reason?: string) {
      if (sock.readyState >= 2) return;
      sock.readyState = 2;
      task.close({ code, reason });
    },
    onopen: null,
    onmessage: null,
    onclose: null,
    onerror: null,
  };
  task.onOpen((ev) => {
    sock.readyState = 1;
    sock.onopen?.(ev);
  });
  task.onMessage((ev) => sock.onmessage?.({ data: ev.data }));
  task.onClose((ev) => {
    sock.readyState = 3;
    sock.onclose?.(ev);
  });
  task.onError((ev) => {
    sock.onerror?.(ev);
  });
  return sock;
}

/** 随机 UUID v4（小游戏没有 crypto）。 */
export function randomUUIDv4(rand: () => number = Math.random): string {
  const hex = "0123456789abcdef";
  let s = "";
  for (let i = 0; i < 36; i++) {
    if (i === 8 || i === 13 || i === 18 || i === 23) s += "-";
    else if (i === 14) s += "4";
    else if (i === 19) s += hex[8 + Math.floor(rand() * 4)];
    else s += hex[Math.floor(rand() * 16)];
  }
  return s;
}

export function createWxPlatform(api: WxApi, opts: WxPlatformOptions = {}): Platform {
  // 单调毫秒时钟。注意：不能用 wx.getPerformance().now()——它的单位是微秒（真机上统计字显示「最慢 16165ms」其实是 16.2 毫秒，
  // 夜晚控制器的 dt 也会因为单位混用而算崩），所以统一用 Date.now()（毫秒），并保证不回退。
  let lastNow = 0;
  const now = () => {
    const t = Date.now();
    if (t > lastNow) lastNow = t;
    return lastNow;
  };
  // requestAnimationFrame 的回调参数在小游戏里单位不明确，一律忽略，改传上面的毫秒时钟，让所有人在同一条时间线上。
  const raf = (cb: (now: number) => void): number => {
    const g = globalThis as { requestAnimationFrame?: (cb: (t: number) => void) => number };
    return typeof g.requestAnimationFrame === "function" ? g.requestAnimationFrame(() => cb(now())) : (setTimeout(() => cb(now()), 16) as unknown as number);
  };
  const caf = (id: number): void => {
    const g = globalThis as { cancelAnimationFrame?: (id: number) => void };
    if (typeof g.cancelAnimationFrame === "function") g.cancelAnimationFrame(id);
    else clearTimeout(id as unknown as ReturnType<typeof setTimeout>);
  };
  return {
    name: "wx",
    fetch: (url, init) => wxFetch(api, opts.baseUrl, url, init),
    storage: {
      // wx.getStorageSync 找不到时返回空串：空串一律当作「没有」
      getItem: (k) => {
        const v = api.getStorageSync(k);
        return typeof v === "string" && v !== "" ? v : null;
      },
      setItem: (k, v) => api.setStorageSync(k, v),
      removeItem: (k) => api.removeStorageSync(k),
    },
    createSocket: (url, headers) => wxSocket(api, opts.baseUrl, url, headers),
    createCanvas: () => api.createCanvas() as HTMLCanvasElement,
    requestFrame: raf,
    cancelFrame: caf,
    now,
    randomUUID: () => randomUUIDv4(),
    login: () =>
      new Promise<string>((resolve, reject) => {
        api.login({
          success: (res) => (res.code ? resolve(res.code) : reject(new Error("wx.login 没有返回 code"))),
          fail: (e) => reject(new Error(e.errMsg || "wx.login 失败")),
        });
      }),
    onOnline: (handler) => {
      // 只在「从断网变成有网」时触发，和浏览器的 online 事件一致
      const cb = (res: { isConnected: boolean }) => {
        if (res.isConnected) handler();
      };
      api.onNetworkStatusChange(cb);
      return () => api.offNetworkStatusChange?.(cb);
    },
  };
}
