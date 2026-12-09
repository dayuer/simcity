// 小游戏登录流程：本地有 token 先试 /api/me，失效或没有就 wx.login → /api/auth/wx → /api/me。
// 纯逻辑，不碰 UI；界面通过 onPhase 看进度、通过抛出的 LoginError.message 看要给玩家显示什么。

import { ApiError, NetworkError, type GameApi } from "./api/client";
import type { MeResp } from "./api/gen";
import type { KeyValueStore } from "../../../../platform/web/src/platform";

export const TOKEN_KEY = "daijia-session-token";

/** 内存里的 token，GameApi 的 getToken 读它；同时落到本地存储，下次启动免登录。 */
export class TokenStore {
  private value: string | null;
  constructor(private store: KeyValueStore) {
    this.value = store.getItem(TOKEN_KEY) || null;
  }
  get = (): string | null => this.value;
  set(t: string): void {
    this.value = t;
    this.store.setItem(TOKEN_KEY, t);
  }
  clear(): void {
    this.value = null;
    this.store.removeItem(TOKEN_KEY);
  }
}

export type LoginPhase = "checking" | "wx-login" | "exchanging" | "loading";

/** 登录失败。message 可直接显示给玩家；retry 表示再点一次可能成功。 */
export class LoginError extends Error {
  constructor(message: string, readonly kind: "network" | "unavailable" | "banned" | "update" | "other") {
    super(message);
    this.name = "LoginError";
  }
}

export interface LoginDeps {
  api: Pick<GameApi, "me" | "wxLogin">;
  tokens: TokenStore;
  /** wx.login：拿一次性 code。 */
  wxCode: () => Promise<string>;
  onPhase?: (p: LoginPhase) => void;
}

function explain(e: unknown): LoginError {
  if (e instanceof LoginError) return e;
  if (e instanceof NetworkError) return new LoginError("网络不通，检查网络后重试", "network");
  if (e instanceof ApiError) {
    if (e.status === 503 && e.code === "maintenance") {
      return new LoginError(e.body.text || "服务器维护中，请稍后再试", "unavailable");
    }
    if (e.status === 503) return new LoginError("微信登录暂时不可用，请稍后再试", "unavailable");
    if (e.status === 426) return new LoginError("游戏需要更新，请重新打开小游戏", "update");
    if (e.status === 401) return new LoginError("登录没有通过，账号可能被限制", "banned");
    if (e.status === 429) return new LoginError("操作太频繁，稍等一会再试", "unavailable");
    return new LoginError(`服务器出错了（${e.code}），请稍后再试`, "other");
  }
  return new LoginError(e instanceof Error && e.message ? `登录失败：${e.message}` : "登录失败，请重试", "other");
}

/** 跑一遍登录，成功返回 /api/me 的结果。失败一律抛 LoginError。 */
export async function runLogin(d: LoginDeps): Promise<MeResp> {
  try {
    if (d.tokens.get()) {
      d.onPhase?.("checking");
      try {
        return await d.api.me();
      } catch (e) {
        // 只有「会话失效」才重新登录；断网、服务器出错不丢 token
        if (!(e instanceof ApiError && e.status === 401)) throw e;
        d.tokens.clear();
      }
    }
    d.onPhase?.("wx-login");
    const code = await d.wxCode();
    d.onPhase?.("exchanging");
    d.tokens.set(await d.api.wxLogin(code));
    d.onPhase?.("loading");
    return await d.api.me();
  } catch (e) {
    throw explain(e);
  }
}
