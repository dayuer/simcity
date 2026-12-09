import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  DistrictWsClient,
  nextReconnectDelay,
  WS_BASE_DELAY_MS,
  WS_MAX_DELAY_MS,
} from "../../../games/daijia/web/core/api/ws";
import type { SocketLike } from "../../../platform/web/src/platform";
import type { WsServerEvent } from "../../../games/daijia/web/core/district/types";

class FakeSocket implements SocketLike {
  readyState = 0;
  sent: string[] = [];
  onopen: ((ev: unknown) => void) | null = null;
  onmessage: ((ev: { data: unknown }) => void) | null = null;
  onclose: ((ev: unknown) => void) | null = null;
  onerror: ((ev: unknown) => void) | null = null;

  send(data: string): void {
    this.sent.push(data);
  }

  close(): void {
    this.readyState = 3;
    this.onclose?.({});
  }

  open(): void {
    this.readyState = 1;
    this.onopen?.({});
  }

  receive(payload: unknown): void {
    this.onmessage?.({ data: JSON.stringify(payload) });
  }

  drop(): void {
    this.readyState = 3;
    this.onclose?.({});
  }
}

describe("ws reconnect backoff", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("指数退避从 1 秒起，最长不超过 30 秒，且包含抖动", () => {
    expect(nextReconnectDelay(0, () => 0)).toBe(750);
    expect(nextReconnectDelay(0, () => 1)).toBe(WS_BASE_DELAY_MS);
    expect(nextReconnectDelay(1, () => 1)).toBe(2000);
    expect(nextReconnectDelay(2, () => 1)).toBe(4000);
    expect(nextReconnectDelay(4, () => 1)).toBe(16000);
    expect(nextReconnectDelay(5, () => 1)).toBe(WS_MAX_DELAY_MS);
    expect(nextReconnectDelay(10, () => 0)).toBe(22500);
    expect(nextReconnectDelay(10, () => 1)).toBe(WS_MAX_DELAY_MS);
  });

  it("断网 1 分钟后恢复在线，3 秒内立即重连并拉取片区状态", () => {
    const sockets: FakeSocket[] = [];
    let onlineCb: (() => void) | null = null;
    const onSync = vi.fn();
    const events: WsServerEvent[] = [];

    const client = new DistrictWsClient({
      url: "ws://localhost/ws",
      onSync,
      onEvent: (ev) => events.push(ev),
      createSocket: () => {
        const s = new FakeSocket();
        sockets.push(s);
        return s;
      },
      rng: () => 0.999,
      subscribeOnline: (cb) => {
        onlineCb = cb;
        return () => {
          onlineCb = null;
        };
      },
    });

    client.connect();
    expect(sockets).toHaveLength(1);
    sockets[0]!.open();
    expect(onSync).toHaveBeenCalledTimes(1);

    // 心跳按间隔发送 ping
    vi.advanceTimersByTime(15_000);
    expect(sockets[0]!.sent).toContain(JSON.stringify({ t: "ping" }));

    // 断网并连续失败 1 分钟（超过 60s）
    sockets[0]!.drop();
    expect(client.getState()).toBe("reconnecting");
    vi.advanceTimersByTime(1000);
    expect(sockets).toHaveLength(2);
    sockets[1]!.drop(); // 2s
    vi.advanceTimersByTime(2000);
    expect(sockets).toHaveLength(3);
    sockets[2]!.drop(); // 4s
    vi.advanceTimersByTime(4000);
    expect(sockets).toHaveLength(4);
    sockets[3]!.drop(); // 8s -> 此时正在等待 8s 退避

    // 模拟 1 分钟后网络恢复触发 online 事件：应在 3 秒内（实际立即）重连并同步
    vi.advanceTimersByTime(1000);
    expect(onlineCb).not.toBeNull();
    onlineCb!();
    expect(sockets).toHaveLength(5);
    sockets[4]!.open();
    expect(client.getState()).toBe("open");
    expect(onSync).toHaveBeenCalledTimes(2);

    // 收到 resync 也应触发同步；收到 turf.changed 应转发给 onEvent
    sockets[4]!.receive({ t: "resync" });
    expect(onSync).toHaveBeenCalledTimes(3);
    sockets[4]!.receive({ t: "turf.changed", slot: 0, owner: "新霸主", ownerId: 9 });
    expect(events).toHaveLength(1);
    expect(events[0]!.t).toBe("turf.changed");

    client.close();
    expect(client.getState()).toBe("closed");
  });

  it("配置 getToken 时建连与重连均携带最新 Bearer 请求头", () => {
    let token: string | null = "tok-initial";
    const calls: { url: string; headers?: Record<string, string> }[] = [];
    const sockets: FakeSocket[] = [];
    const client = new DistrictWsClient({
      url: "/ws",
      getToken: () => token,
      onSync: () => {},
      onEvent: () => {},
      createSocket: (url, headers) => {
        calls.push({ url, headers });
        const s = new FakeSocket();
        sockets.push(s);
        return s;
      },
      subscribeOnline: () => () => {},
    });

    client.connect();
    expect(calls[0]).toEqual({ url: "/ws", headers: { authorization: "Bearer tok-initial" } });

    token = "tok-refreshed";
    sockets[0]!.drop();
    client.reconnectNow();
    expect(calls[1]).toEqual({ url: "/ws", headers: { authorization: "Bearer tok-refreshed" } });

    token = null;
    sockets[1]!.drop();
    client.reconnectNow();
    expect(calls[2]).toEqual({ url: "/ws", headers: undefined });

    client.close();
  });
});
