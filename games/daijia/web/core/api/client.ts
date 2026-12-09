// 前端 API 层（roadmap B9，规格 4.4）。页面只调这一层：
// - cmd 自动生成 cmdId，网络失败用同一个 cmdId 重试 3 次（服务器按 cmdId 幂等）；
// - 409 版本冲突：用服务器返回的存档覆盖本地；
// - 426 版本不对：通知界面提示刷新；
// - 401：没有会话，抛出 ApiError，由调用方决定是否显示开场；
// - 当晚的种子、快照和操作日志存本地，断网可玩完再提交。

import { clearPending, KeyValueStore, loadPending, PendingNight, savePending } from "./night-store";
import { getPlatform } from "../../../../../platform/web/src/platform";
import type {
  AnonResp,
  City,
  CmdResp,
  Command,
  Input,
  MeResp,
  NightFinishResp,
  NightStartResp,
  State,
} from "./gen";

export type FetchLike = (url: string, init?: RequestInit) => Promise<Response>;

export interface ApiErrorBody {
  error?: string;
  code?: string;
  message?: string;
  reason?: string;
  version?: number;
  state?: State;
  simVersion?: number;
  /** 409 night_running：服务器上还没结算的那一晚（和 NightStartResp 同样的字段）。 */
  nightId?: number;
  /** 503 maintenance：维护文案和预计恢复时间。 */
  text?: string;
  until?: number | null;
}

/** 网络层失败（fetch 抛出）。 */
export class NetworkError extends Error {
  constructor(cause: unknown) {
    super("网络失败");
    this.name = "NetworkError";
    this.cause = cause;
  }
}

/** 服务器返回的错误（非 2xx）。 */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    readonly body: ApiErrorBody,
  ) {
    super(`${status} ${code}`);
    this.name = "ApiError";
  }
}

export interface Hooks {
  /** 409 version_conflict：state 和 version 是服务器的最新存档。 */
  onVersionConflict?: (state: State, version: number) => void;
  /** 426 reload：页面版本和服务器不同，要求刷新。 */
  onReload?: (simVersion: number) => void;
  /** 401 unauthorized：会话失效，回到登录页。 */
  onUnauthorized?: () => void;
  /** 503 maintenance：服务器维护中，切到维护页。 */
  onMaintenance?: (info: { text: string; until: number | null }) => void;
}

export interface GameApiOptions {
  baseUrl?: string;
  fetch: FetchLike;
  store: KeyValueStore;
  hooks?: Hooks;
  newCmdId?: () => string;
  /** 剧本 id，拼进 /api/{game}/cmd 和 /api/{game}/run/{start,finish}；默认 daijia。 */
  game?: string;
  /** 页面自己的 SIM_VERSION，开新夜时带上。 */
  simVersion: number;
  /** 页面当前装的玩法配置哈希，开新夜时带上，服务器核对不上返回 426。 */
  configHash?: string;
  /** 网络失败后最多重试的次数，默认 3。 */
  maxNetworkRetries?: number;
  /** 有会话 token 时每个请求带 Authorization: Bearer（小游戏用；网页靠 Cookie 不需要）。 */
  getToken?: () => string | null;
}

export class GameApi {
  private readonly base: string;
  private readonly fetchImpl: FetchLike;
  private readonly store: KeyValueStore;
  private readonly hooks: Hooks;
  private readonly newCmdId: () => string;
  private readonly game: string;
  private readonly simVersion: number;
  private readonly configHash: string | undefined;
  private readonly networkRetries: number;
  private readonly getToken: () => string | null;

  /** 本地存档：来自最近一次 me、cmd 或版本冲突的服务器结果。 */
  localSave: { version: number; state: State } | null = null;

  constructor(opts: GameApiOptions) {
    this.base = opts.baseUrl ?? "";
    this.fetchImpl = opts.fetch;
    this.store = opts.store;
    this.hooks = opts.hooks ?? {};
    this.newCmdId = opts.newCmdId ?? (() => getPlatform().randomUUID());
    this.game = opts.game ?? "daijia";
    this.simVersion = opts.simVersion;
    this.configHash = opts.configHash;
    this.networkRetries = opts.maxNetworkRetries ?? 3;
    this.getToken = opts.getToken ?? (() => null);
  }

  /** 发出一次请求，不做重试。网络失败抛 NetworkError。 */
  private async send(method: string, path: string, body?: unknown): Promise<Response> {
    const headers: Record<string, string> = {};
    const token = this.getToken();
    if (token) headers.authorization = `Bearer ${token}`;
    const init: RequestInit = { method, headers, redirect: "manual" };
    if (body !== undefined) {
      headers["content-type"] = "application/json";
      init.body = JSON.stringify(body);
    }
    try {
      return await this.fetchImpl(this.base + path, init);
    } catch (e) {
      throw new NetworkError(e);
    }
  }

  private async parse(resp: Response): Promise<unknown> {
    if (resp.status === 204) return null;
    const text = await resp.text();
    return text ? (JSON.parse(text) as unknown) : null;
  }

  /** 普通请求：409、426 通知界面；401 等其他错误抛 ApiError。 */
  async request<T = unknown>(method: string, path: string, body?: unknown): Promise<T> {
    const resp = await this.send(method, path, body);
    const data = await this.parse(resp);
    if (resp.ok) return data as T;

    const payload = (data && typeof data === "object" ? data : {}) as ApiErrorBody;
    const code = typeof payload.error === "string" ? payload.error : `http_${resp.status}`;
    if (resp.status === 409 && code === "version_conflict") {
      const state = payload.state as State;
      const version = Number(payload.version);
      this.localSave = { version, state };
      this.hooks.onVersionConflict?.(state, version);
    } else if (resp.status === 426) {
      this.hooks.onReload?.(Number(payload.simVersion ?? this.simVersion));
    } else if (resp.status === 401 && path !== "/api/me" && !path.startsWith("/api/auth/")) {
      this.hooks.onUnauthorized?.();
    } else if (resp.status === 503 && code === "maintenance") {
      this.hooks.onMaintenance?.({
        text: typeof payload.text === "string" ? payload.text : "",
        until: typeof payload.until === "number" ? payload.until : null,
      });
    }
    throw new ApiError(resp.status, code, payload);
  }

  /** 白天命令：cmdId 在整个重试过程中不变，服务器据此只执行一次。网络失败最多重试 3 次。 */
  async cmd(cmd: Command, baseVersion: number): Promise<CmdResp> {
    const cmdId = this.newCmdId();
    for (let attempt = 0; ; attempt += 1) {
      try {
        const out = await this.request<CmdResp>("POST", `/api/${this.game}/cmd`, { cmdId, baseVersion, cmd });
        this.localSave = { version: out.version, state: out.state };
        return out;
      } catch (e) {
        if (e instanceof NetworkError && attempt < this.networkRetries) continue;
        throw e;
      }
    }
  }

  async me(): Promise<MeResp> {
    const me = await this.request<MeResp>("GET", "/api/me");
    this.localSave = { version: me.version, state: me.state };
    return me;
  }

  /** 破产或被收购终局后重开一局：重置存档到第 1 天，保留账号、公司名与当前夜晚储备。 */
  async reset(): Promise<{ version: number; state: State }> {
    const out = await this.request<{ version: number; state: State }>("POST", "/api/reset", {});
    this.localSave = { version: out.version, state: out.state };
    return out;
  }

  /** 开放城市列表，不需要登录。 */
  async cities(): Promise<City[]> {
    return this.request<City[]>("GET", "/api/cities");
  }

  async anon(city: string): Promise<AnonResp> {
    return this.request<AnonResp>("POST", "/api/auth/anon", { city });
  }

  /** 小游戏登录：用 wx.login 的 code 换会话 token（不设 Cookie，之后由 getToken 带 Bearer）。 */
  async wxLogin(code: string): Promise<string> {
    const out = await this.request<{ token: string }>("POST", "/api/auth/wx", { code });
    return out.token;
  }

  async recover(code: string): Promise<void> {
    await this.request<null>("POST", "/api/auth/recover", { code });
  }

  async resetCode(): Promise<AnonResp> {
    return this.request<AnonResp>("POST", "/api/auth/reset-code");
  }

  async logout(): Promise<void> {
    await this.request<null>("POST", "/api/auth/logout");
    this.localSave = null;
  }

  /** 开新夜，并把种子和快照存到本地，之后断网也能续交。 */
  async startNight(): Promise<PendingNight> {
    const start = await this.request<NightStartResp>("POST", `/api/${this.game}/run/start`, {
      simVersion: this.simVersion,
      configHash: this.configHash,
    });
    const pending: PendingNight = { ...start, inputLog: [], checkpoints: [] };
    savePending(this.store, pending);
    return pending;
  }

  /**
   * 开新夜时服务器说已经有一晚在跑（409 night_running，比如夜里刷新了页面、收工提交时碰上服务器重启）：
   * 把那一晚按本地记录的操作交上去结算。本地没有这一晚的记录（换了设备、清了缓存）就按没有任何操作结算，
   * 和服务器 2 小时后的自动结算一样。网络失败时本地记录保留，可以再试。
   */
  async settleRunningNight(running: { nightId?: unknown }): Promise<NightFinishResp> {
    const nightId = running.nightId;
    if (typeof nightId !== "number" || !Number.isFinite(nightId)) throw new Error("服务器没有给出未结算的夜晚");
    const local = loadPending(this.store);
    const mine = local !== null && local.nightId === nightId;
    const out = await this.request<NightFinishResp>("POST", `/api/${this.game}/run/finish`, {
      nightId,
      inputLog: mine ? local.inputLog : [],
      clientHash: null,
      checkpoints: mine ? (local.checkpoints ?? []) : [],
    });
    if (mine) clearPending(this.store);
    this.localSave = null;
    return out;
  }

  /** 改公司名（2–8 个字；微信玩家还要过内容安全检查）。失败抛 ApiError：bad_name / wx_unavailable。 */
  async setName(name: string): Promise<void> {
    await this.request<null>("POST", "/api/name", { name });
  }

  /** 开始看广告（服务器记下开始时间）。 */
  async adStart(): Promise<{ startedAt: number; adMs: number; readyAt: number }> {
    return this.request("POST", "/api/ad/start", {});
  }

  /** 看满 30 秒后领一晚储备（服务器计时，早了会被拒）。 */
  async adClaim(): Promise<{ nightCharges: number; nextChargeAt: number | null }> {
    return this.request("POST", "/api/ad/claim", {});
  }

  /** 在本地记下一条操作（不发送）。 */
  recordInput(entry: Input): void {
    const pending = loadPending(this.store);
    if (!pending) throw new Error("没有进行中的夜晚");
    pending.inputLog.push(entry);
    savePending(this.store, pending);
  }

  /** 把当前已采样的检查点哈希序列落盘，切后台或刷新后恢复提交时一并带上。 */
  recordCheckpoints(checkpoints: string[]): void {
    const pending = loadPending(this.store);
    if (!pending) throw new Error("没有进行中的夜晚");
    pending.checkpoints = [...checkpoints];
    savePending(this.store, pending);
  }

  /** 本地记录的未提交的夜晚；刷新页面后用它续交。 */
  pendingNight(): PendingNight | null {
    return loadPending(this.store);
  }

  /** 提交一晚。成功后清掉本地记录；网络失败时保留，之后可以再交。 */
  async finishNight(clientHash?: string): Promise<NightFinishResp> {
    const pending = loadPending(this.store);
    if (!pending) throw new Error("没有进行中的夜晚");
    const out = await this.request<NightFinishResp>("POST", `/api/${this.game}/run/finish`, {
      nightId: pending.nightId,
      inputLog: pending.inputLog,
      clientHash: clientHash ?? null,
      checkpoints: pending.checkpoints ?? [],
    });
    clearPending(this.store);
    this.localSave = null;
    return out;
  }
}
