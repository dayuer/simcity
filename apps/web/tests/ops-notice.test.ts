import { afterEach, describe, expect, it, vi } from "vitest";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import { ApiError, GameApi } from "../../../games/daijia/web/core/api/client";
import type { MeResp, State } from "../../../games/daijia/web/core/api/gen";
import type { KeyValueStore } from "../../../games/daijia/web/core/api/night-store";
import { DayCmdQueue, postDayCommand } from "../../../games/daijia/web/core/day/api";
import { DaySession } from "../../../games/daijia/web/core/day/session";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import {
  markNoticeSeen,
  startMaintenancePoll,
  unseenNotice,
} from "../../../games/daijia/web/core/opsNotice";
import { maintenanceScreen } from "../../../games/daijia/web/screens/login";

function memStore(): KeyValueStore {
  const m = new Map<string, string>();
  return {
    getItem: (k) => m.get(k) ?? null,
    setItem: (k, v) => void m.set(k, v),
    removeItem: (k) => void m.delete(k),
  };
}

function sampleMe(overrides: Partial<MeResp> = {}): MeResp {
  return {
    playerId: 1,
    companyName: "夜鹰代驾",
    cityCode: "jiangcheng",
    cityName: "江城",
    districtId: 1,
    simVersion: 58,
    version: 1,
    state: {} as MeResp["state"],
    nightCharges: 8,
    nextChargeAt: null,
    tokens: 5,
    nextTokenAt: null,
    runningNight: null,
    reports: [],
    maintenance: null,
    notice: null,
    ...overrides,
  };
}

afterEach(() => {
  vi.useRealTimers();
});

describe("维护页与公告客户端逻辑", () => {
  it("收到 503 maintenance 不重试网络层，触发 onMaintenance 回调", async () => {
    let calls = 0;
    const seen: Array<{ text: string; until: number | null }> = [];
    const fetchMock = async () => {
      calls += 1;
      return new Response(
        JSON.stringify({ error: "maintenance", text: "系统升级中", until: 1_700_003_600_000 }),
        { status: 503, headers: { "Content-Type": "application/json" } },
      );
    };

    const api = new GameApi({
      store: memStore(),
      simVersion: 58,
      fetch: fetchMock as typeof fetch,
      hooks: {
        onMaintenance: (info) => seen.push(info),
      },
    });

    await expect(
      api.cmd({ type: "hire", senior: false, deposit: false, training: false }, 1),
    ).rejects.toBeInstanceOf(ApiError);
    expect(calls).toBe(1);
    expect(seen).toEqual([{ text: "系统升级中", until: 1_700_003_600_000 }]);
  });

  it("维护轮询在 maintenance 变为 null 后自动恢复并停止定时器", async () => {
    vi.useFakeTimers();
    let step = 0;
    const recovered: MeResp[] = [];
    const api = {
      me: async () => {
        step += 1;
        if (step === 1) {
          return sampleMe({ maintenance: { text: "维护中", until: null } });
        }
        return sampleMe({ maintenance: null });
      },
    };

    const stop = startMaintenancePoll(api, (me) => recovered.push(me), 60_000);

    await vi.advanceTimersByTimeAsync(60_000);
    expect(step).toBe(1);
    expect(recovered).toHaveLength(0);

    await vi.advanceTimersByTimeAsync(60_000);
    expect(step).toBe(2);
    expect(recovered).toHaveLength(1);

    // 恢复后不再继续轮询
    await vi.advanceTimersByTimeAsync(120_000);
    expect(step).toBe(2);
    stop();
  });

  it("同一个公告 id 只返回一次，新 id 会再次弹出", () => {
    const store = memStore();
    const n1 = { id: "notice-1", text: "今晚双倍积分", until: null };
    expect(unseenNotice(store, n1)).toEqual(n1);
    markNoticeSeen(store, n1.id);
    expect(unseenNotice(store, n1)).toBeNull();

    const n2 = { id: "notice-2", text: "新版本上线", until: null };
    expect(unseenNotice(store, n2)).toEqual(n2);
    expect(unseenNotice(store, { id: "notice-3", text: "   ", until: null })).toBeNull();
  });

  it("maintenanceScreen 渲染维护标题和文案", () => {
    const node = maintenanceScreen({ text: "服务器例行保养", until: 1_700_003_600_000 });
    expect(node.id).toBe("maintenance");
    const texts = (node.children ?? []).map((c) => c.text).filter(Boolean);
    expect(texts).toContain("系统维护中");
    expect(texts).toContain("服务器例行保养");
  });

  it("postDayCommand 收到 503 maintenance 时不重试并透传 text 与 until", async () => {
    let calls = 0;
    const fetchMock = async () => {
      calls += 1;
      return new Response(
        JSON.stringify({ code: "maintenance", text: "白天维护中", until: 1_700_009_000_000 }),
        { status: 503, headers: { "Content-Type": "application/json" } },
      );
    };

    const res = await postDayCommand({
      cmd: { type: "hire", senior: false, deposit: false, training: false },
      baseVersion: 1,
      cmdId: "cmd-maint-1",
      fetchImpl: fetchMock as typeof fetch,
    });

    expect(calls).toBe(1);
    expect(res).toEqual({
      ok: false,
      conflict: false,
      maintenance: true,
      text: "白天维护中",
      until: 1_700_009_000_000,
      error: "maintenance",
    });
  });

  it("DayCmdQueue 收到 503 maintenance 时触发 onMaintenance 而不触发 onError", async () => {
    const maint: Array<{ text: string; until: number | null }> = [];
    const errors: string[] = [];
    const queue = new DayCmdQueue({
      version: 1,
      send: async () => ({
        ok: false,
        conflict: false,
        maintenance: true,
        text: "停机升级",
        until: null,
        error: "maintenance",
      }),
      onSync: () => {},
      onMaintenance: (info) => maint.push(info),
      onError: (e) => errors.push(e),
    });

    await queue.enqueue({ type: "hire", senior: false, deposit: false, training: false });
    expect(maint).toEqual([{ text: "停机升级", until: null }]);
    expect(errors).toEqual([]);
  });

  it("DaySession 收到 503 maintenance 时触发 onMaintenance 且不写 lastError", async () => {
    wasm.install_default_config();
    const state = JSON.parse(wasm.new_state_json()) as State;
    const tables = JSON.parse(wasm.tables_json()) as Tables;
    const maint: Array<{ text: string; until: number | null }> = [];

    const session = new DaySession({
      state,
      version: 1,
      tables,
      sim: wasm,
      fetchImpl: (async () =>
        new Response(
          JSON.stringify({ error: "maintenance", text: "小游戏维护", until: 1_700_012_000_000 }),
          { status: 503, headers: { "Content-Type": "application/json" } },
        )) as typeof fetch,
      onMaintenance: (info) => maint.push(info),
    });

    const applied = session.apply({ type: "hire", senior: false, deposit: false, training: false });
    expect(applied.ok).toBe(true);
    await session.flush();
    expect(maint).toEqual([{ text: "小游戏维护", until: 1_700_012_000_000 }]);
    expect(session.lastError).toBeNull();
  });
});
