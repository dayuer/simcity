// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";
import { GameApi, type FetchLike, type KeyValueStore, type MeResp } from "../../../games/daijia/web/core/api";
import { renderSettingsSheet, startSessionOrLogin } from "../../../games/daijia/web/api/login";

function memoryStore(): KeyValueStore {
  const map = new Map<string, string>();
  return {
    getItem: (k) => map.get(k) ?? null,
    setItem: (k, v) => void map.set(k, v),
    removeItem: (k) => void map.delete(k),
  };
}

function jsonResp(status: number, body: unknown): Response {
  return new Response(body === undefined ? null : JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

const sampleMe = {
  playerId: 101,
  companyName: "江城夜鹰",
  cityCode: "jiangcheng",
  cityName: "江城",
  districtId: 1,
  simVersion: 7,
  version: 3,
  state: {} as MeResp["state"],
  nightCharges: 8,
  nextChargeAt: null,
  tokens: 2,
  nextTokenAt: null,
  runningNight: null,
  reports: [],
  maintenance: null,
  notice: null,
} satisfies MeResp;

const flush = () => new Promise((r) => setTimeout(r, 0));

describe("login 独立 H5 登录模块", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
  });

  it("无会话（/api/me 401）时显示登录页，只有一个城市时自动选中江城", async () => {
    const fetchMock: FetchLike = vi.fn(async (url) => {
      if (url === "/api/me") return jsonResp(401, { error: "unauthorized" });
      if (url === "/api/cities") return jsonResp(200, [{ code: "jiangcheng", name: "江城" }]);
      throw new Error(`unexpected url: ${url}`);
    });
    const api = new GameApi({ fetch: fetchMock, store: memoryStore(), simVersion: 7 });
    const root = document.createElement("div");
    const onAuth = vi.fn();

    const mode = await startSessionOrLogin(root, api, { onAuthenticated: onAuth });

    expect(mode).toBe("login");
    expect(onAuth).not.toHaveBeenCalled();
    expect(root.textContent).toContain("开一家新公司");
    expect(root.textContent).toContain("江城");
    expect(root.querySelector(".login-create")).not.toBeNull();
    expect(root.querySelector(".login-recover")).not.toBeNull();
  });

  it("建号后全屏展示恢复码，确认后拉取 /api/me 进入游戏", async () => {
    let authed = false;
    const fetchMock: FetchLike = vi.fn(async (url, init) => {
      if (url === "/api/me") {
        return authed ? jsonResp(200, sampleMe) : jsonResp(401, { error: "unauthorized" });
      }
      if (url === "/api/cities") return jsonResp(200, [{ code: "jiangcheng", name: "江城" }]);
      if (url === "/api/auth/anon") {
        expect(JSON.parse(String(init?.body))).toEqual({ city: "jiangcheng" });
        authed = true;
        return jsonResp(201, { recoveryCode: "ABCD-EFGH-1234" });
      }
      throw new Error(`unexpected url: ${url}`);
    });
    const api = new GameApi({ fetch: fetchMock, store: memoryStore(), simVersion: 7 });
    const root = document.createElement("div");
    const onAuth = vi.fn();
    const copyText = vi.fn().mockResolvedValue(undefined);

    await startSessionOrLogin(root, api, { onAuthenticated: onAuth }, { document, copyText });

    (root.querySelector(".login-create") as HTMLButtonElement).click();
    await flush();

    const full = document.querySelector(".recovery-fullscreen");
    expect(full).not.toBeNull();
    expect(full!.querySelector(".recovery-code-text")?.textContent).toBe("ABCD-EFGH-1234");

    (full!.querySelector(".recovery-copy") as HTMLButtonElement).click();
    await flush();
    expect(copyText).toHaveBeenCalledWith("ABCD-EFGH-1234");

    (full!.querySelector(".recovery-confirm") as HTMLButtonElement).click();
    await flush();

    expect(onAuth).toHaveBeenCalledTimes(1);
    expect(onAuth).toHaveBeenCalledWith(sampleMe);
    expect(document.querySelector(".recovery-fullscreen")).toBeNull();
  });

  it("恢复码登录：失败时在登录页提示错误，成功后进入游戏", async () => {
    let authed = false;
    const fetchMock: FetchLike = vi.fn(async (url, init) => {
      if (url === "/api/me") {
        return authed ? jsonResp(200, sampleMe) : jsonResp(401, { error: "unauthorized" });
      }
      if (url === "/api/cities") return jsonResp(200, [{ code: "jiangcheng", name: "江城" }]);
      if (url === "/api/auth/recover") {
        const body = JSON.parse(String(init?.body)) as { code: string };
        if (body.code === "BAD-CODE") return jsonResp(401, { error: "unauthorized" });
        authed = true;
        return jsonResp(204, undefined);
      }
      throw new Error(`unexpected url: ${url}`);
    });
    const api = new GameApi({ fetch: fetchMock, store: memoryStore(), simVersion: 7 });
    const root = document.createElement("div");
    const onAuth = vi.fn();

    await startSessionOrLogin(root, api, { onAuthenticated: onAuth });

    const input = root.querySelector(".login-code-input") as HTMLInputElement;
    const btn = root.querySelector(".login-recover") as HTMLButtonElement;

    // 失败路径
    input.value = "BAD-CODE";
    btn.click();
    await flush();
    expect(onAuth).not.toHaveBeenCalled();
    expect(root.querySelector(".login-error")?.textContent).toContain("恢复码无效");

    // 成功路径
    input.value = "GOOD-CODE-99";
    btn.click();
    await flush();
    expect(onAuth).toHaveBeenCalledTimes(1);
    expect(onAuth).toHaveBeenCalledWith(sampleMe);
  });

  it("业务接口返回 401 时触发 onUnauthorized 回到登录页，且设置支持重置恢复码和登出", async () => {
    const onUnauthorized = vi.fn();
    const fetchMock: FetchLike = vi.fn(async (url) => {
      if (url === "/api/daijia/cmd") return jsonResp(401, { error: "unauthorized" });
      if (url === "/api/auth/reset-code") return jsonResp(200, { recoveryCode: "NEW-CODE-7788" });
      if (url === "/api/auth/logout") return jsonResp(204, undefined);
      throw new Error(`unexpected url: ${url}`);
    });
    const api = new GameApi({
      fetch: fetchMock,
      store: memoryStore(),
      simVersion: 7,
      hooks: { onUnauthorized },
    });

    await expect(api.cmd({ type: "hire", senior: false, deposit: false, training: false }, 1)).rejects.toMatchObject({ status: 401 });
    expect(onUnauthorized).toHaveBeenCalledTimes(1);

    const root = document.createElement("div");
    const onClose = vi.fn();
    const onLoggedOut = vi.fn();
    renderSettingsSheet(root, api, { onClose, onLoggedOut });

    (root.querySelector(".settings-reset") as HTMLButtonElement).click();
    await flush();
    expect(document.querySelector(".recovery-code-text")?.textContent).toBe("NEW-CODE-7788");
    (document.querySelector(".recovery-confirm") as HTMLButtonElement).click();
    await flush();

    (root.querySelector(".settings-logout") as HTMLButtonElement).click();
    await flush();
    expect(onLoggedOut).toHaveBeenCalledTimes(1);
  });
});
