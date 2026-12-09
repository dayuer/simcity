// 平台接口：core 只依赖这个接口，不直接碰 fetch / localStorage / WebSocket / requestAnimationFrame。
// 浏览器实现在 src/platform/web.ts；小游戏实现（M2）在 src/platform/wx.ts。入口先注册再启动。


/** 平台的 WebSocket（浏览器 WebSocket / wx.connectSocket 包装成同一个形状）。 */
export interface SocketLike {
  readonly readyState: number;
  send(data: string): void;
  close(code?: number, reason?: string): void;
  onopen: ((ev: unknown) => void) | null;
  onmessage: ((ev: { data: unknown }) => void) | null;
  onclose: ((ev: unknown) => void) | null;
  onerror: ((ev: unknown) => void) | null;
}

export interface KeyValueStore {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

export interface Platform {
  readonly name: "web" | "wx";
  fetch(url: string, init?: RequestInit): Promise<Response>;
  /** 同步键值存储（存档、设置）。 */
  storage: KeyValueStore;
  createSocket(url: string, headers?: Record<string, string>): SocketLike;
  /** 新建一张离屏画布（烘焙像素画用）；尺寸由调用方设置。 */
  createCanvas(): HTMLCanvasElement;
  requestFrame(cb: (now: number) => void): number;
  cancelFrame(id: number): void;
  /** 单调递增的毫秒时钟（测量时间间隔用），与墙上时钟无关。 */
  now(): number;
  /** 生成一个随机 UUID（白天命令的 cmdId 用）。 */
  randomUUID(): string;
  /** 订阅“网络恢复上线”事件；返回取消订阅的函数。 */
  onOnline(handler: () => void): () => void;
  /** 平台登录凭据：小游戏是 wx.login 的一次性 code；网页没有这个概念，不提供。 */
  login?(): Promise<string>;
}

let current: Platform | null = null;

export function setPlatform(p: Platform): void {
  current = p;
}

export function getPlatform(): Platform {
  if (!current) throw new Error("平台层还没注册：入口要先 import platform/register-web（小游戏是 register-wx）");
  return current;
}

/** 形状和全局 fetch 一致，实际走当前平台；给默认参数用，调用时才取平台。 */
export const platformFetch: typeof fetch = (input, init) => {
  const url = typeof input === "string" ? input : "href" in input ? input.href : input.url;
  return getPlatform().fetch(url, init);
};
