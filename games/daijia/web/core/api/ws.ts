// WebSocket 客户端：指数退避 + 抖动（1 秒起最长 30 秒），断网恢复或重连后拉 /api/district。

import type { WsServerEvent } from "../district/types";
import { getPlatform, type SocketLike } from "../../../../../platform/web/src/platform";

export const WS_BASE_DELAY_MS = 1000;
export const WS_MAX_DELAY_MS = 30_000;
export const WS_HEARTBEAT_MS = 15_000;

export type WsClientState = "idle" | "connecting" | "open" | "reconnecting" | "closed";


export interface DistrictWsOptions {
  url: string;
  /** 连接打开或收到 resync 时触发，用于拉取 /api/district。 */
  onSync: () => void;
  /** 收到片区推送事件时触发。 */
  onEvent: (ev: WsServerEvent) => void;
  /** 连接状态变化回调。 */
  onStateChange?: (state: WsClientState) => void;
  /** 可注入的会话凭据读取器（原生 app 无 Cookie，通过 Authorization: Bearer 鉴权）。 */
  getToken?: () => string | null;
  /** 可注入的 WebSocket 构造器（测试用）。 */
  createSocket?: (url: string, headers?: Record<string, string>) => SocketLike;
  /** 可注入的随机数生成器（测试用），返回 [0, 1)。 */
  rng?: () => number;
  /** 心跳间隔（毫秒），默认 15s。 */
  heartbeatMs?: number;
  /** 可注入的在线事件订阅器，默认监听 window.online。 */
  subscribeOnline?: (cb: () => void) => () => void;
}

/**
 * 计算下一次重连等待时间（毫秒）：
 * 1 秒起指数退避，上限 30 秒，并加入 [0.75, 1.0] 抖动以避免惊群。
 */
export function nextReconnectDelay(attempt: number, rng: () => number = Math.random): number {
  const safeAttempt = Math.max(0, Math.floor(attempt));
  const exp = Math.min(WS_MAX_DELAY_MS, WS_BASE_DELAY_MS * 2 ** safeAttempt);
  const jitter = 0.75 + 0.25 * Math.min(0.999999, Math.max(0, rng()));
  return Math.min(WS_MAX_DELAY_MS, Math.max(1, Math.round(exp * jitter)));
}

export function defaultWsUrl(loc: { protocol: string; host: string }): string {
  const proto = loc.protocol === "https:" ? "wss:" : "ws:";
  return `${proto}//${loc.host}/ws`;
}

export class DistrictWsClient {
  private readonly url: string;
  private readonly onSync: () => void;
  private readonly onEvent: (ev: WsServerEvent) => void;
  private readonly onStateChange?: (state: WsClientState) => void;
  private readonly getToken?: () => string | null;
  private readonly createSocket: (url: string, headers?: Record<string, string>) => SocketLike;
  private readonly rng: () => number;
  private readonly heartbeatMs: number;
  private readonly unsubOnline: () => void;

  private ws: SocketLike | null = null;
  private state: WsClientState = "idle";
  private attempt = 0;
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private heartbeatTimer: ReturnType<typeof setInterval> | null = null;
  private closedByUser = false;

  constructor(opts: DistrictWsOptions) {
    this.url = opts.url;
    this.onSync = opts.onSync;
    this.onEvent = opts.onEvent;
    this.onStateChange = opts.onStateChange;
    this.getToken = opts.getToken;
    this.createSocket = opts.createSocket ?? ((u, h) => getPlatform().createSocket(u, h));
    this.rng = opts.rng ?? Math.random;
    this.heartbeatMs = opts.heartbeatMs ?? WS_HEARTBEAT_MS;

    const sub =
      opts.subscribeOnline ??
      ((cb) => getPlatform().onOnline(cb));
    this.unsubOnline = sub(() => this.reconnectNow());
  }

  getState(): WsClientState {
    return this.state;
  }

  getAttempt(): number {
    return this.attempt;
  }

  connect(): void {
    if (this.closedByUser) return;
    if (this.state === "connecting" || this.state === "open") return;
    this.clearReconnectTimer();
    this.openSocket();
  }

  /** 断网恢复或手动触发时立即取消退避等待并重连。 */
  reconnectNow(): void {
    if (this.closedByUser) return;
    if (this.state === "open" || this.state === "connecting") return;
    this.clearReconnectTimer();
    this.attempt = 0;
    this.openSocket();
  }

  close(): void {
    this.closedByUser = true;
    this.clearReconnectTimer();
    this.clearHeartbeat();
    this.unsubOnline();
    if (this.ws) {
      const sock = this.ws;
      this.ws = null;
      sock.onopen = null;
      sock.onmessage = null;
      sock.onclose = null;
      sock.onerror = null;
      try {
        sock.close(1000, "client close");
      } catch {
        // 忽略关闭异常
      }
    }
    this.setState("closed");
  }

  private setState(next: WsClientState): void {
    if (this.state === next) return;
    this.state = next;
    this.onStateChange?.(next);
  }

  private clearReconnectTimer(): void {
    if (this.reconnectTimer !== null) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
  }

  private clearHeartbeat(): void {
    if (this.heartbeatTimer !== null) {
      clearInterval(this.heartbeatTimer);
      this.heartbeatTimer = null;
    }
  }

  private openSocket(): void {
    this.setState("connecting");
    let sock: SocketLike;
    try {
      const token = this.getToken?.();
      const headers = token ? { authorization: `Bearer ${token}` } : undefined;
      sock = this.createSocket(this.url, headers);
    } catch {
      this.scheduleReconnect();
      return;
    }
    this.ws = sock;

    sock.onopen = () => {
      if (this.ws !== sock || this.closedByUser) return;
      this.attempt = 0;
      this.setState("open");
      this.startHeartbeat(sock);
      // 每次建连/重连都拉一次 /api/district 对齐状态
      this.onSync();
    };

    sock.onmessage = (ev) => {
      if (this.ws !== sock || this.closedByUser) return;
      if (typeof ev.data !== "string") return;
      let parsed: WsServerEvent | null = null;
      try {
        parsed = JSON.parse(ev.data) as WsServerEvent;
      } catch {
        return;
      }
      if (!parsed || typeof parsed.t !== "string") return;
      if (parsed.t === "resync") {
        this.onSync();
        return;
      }
      this.onEvent(parsed);
    };

    sock.onclose = () => {
      if (this.ws !== sock) return;
      this.ws = null;
      this.clearHeartbeat();
      if (!this.closedByUser) {
        this.scheduleReconnect();
      }
    };

    sock.onerror = () => {
      // 浏览器通常紧接着触发 onclose；若未触发，这里不重复调度，由 onclose 处理
    };
  }

  private startHeartbeat(sock: SocketLike): void {
    this.clearHeartbeat();
    this.heartbeatTimer = setInterval(() => {
      if (this.ws !== sock || sock.readyState !== 1) return;
      try {
        sock.send(JSON.stringify({ t: "ping" }));
      } catch {
        // 发送失败等待 onclose 重连
      }
    }, this.heartbeatMs);
  }

  private scheduleReconnect(): void {
    if (this.closedByUser || this.reconnectTimer !== null) return;
    this.setState("reconnecting");
    const delay = nextReconnectDelay(this.attempt, this.rng);
    this.attempt += 1;
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null;
      if (!this.closedByUser) {
        this.openSocket();
      }
    }, delay);
  }
}
