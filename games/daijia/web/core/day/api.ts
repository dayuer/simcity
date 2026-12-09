// 白天命令的联网接口：发 /api/daijia/cmd，网络失败用同一 cmdId 重试，409 版本冲突时用服务器存档覆盖本地。

import type { Command, State } from "../api/gen";
import { getPlatform, platformFetch } from "../../../../../platform/web/src/platform";

export type DayCmdResult =
  | { ok: true; version: number; state: State }
  | { ok: false; conflict: true; version: number; state: State; error: string }
  | { ok: false; conflict: false; maintenance: true; text: string; until: number | null; error: string }
  | { ok: false; conflict: false; maintenance?: false; error: string };

export function newCmdId(): string {
  return getPlatform().randomUUID();
}

/** 发送白天命令到 /api/daijia/cmd；网络异常时用同一 cmdId 最多重试 3 次，409 时返回服务器最新存档。 */
export async function postDayCommand(opts: {
  cmd: Command;
  baseVersion: number;
  cmdId?: string;
  fetchImpl?: typeof fetch;
}): Promise<DayCmdResult> {
  const fetchFn = opts.fetchImpl ?? platformFetch;
  const cmdId = opts.cmdId ?? newCmdId();

  let lastErr: unknown = null;
  for (let attempt = 0; attempt < 3; attempt++) {
    try {
      const res = await fetchFn("/api/daijia/cmd", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        credentials: "same-origin",
        body: JSON.stringify({ cmdId, baseVersion: opts.baseVersion, cmd: opts.cmd }),
      });
      const body = (await res.json().catch(() => ({}))) as {
        version?: number;
        state?: State;
        code?: string;
        message?: string;
        error?: string;
        text?: string;
        until?: number | null;
      };
      if (res.ok && body.state && typeof body.version === "number") {
        return { ok: true, version: body.version, state: body.state };
      }
      if (res.status === 409 && body.state && typeof body.version === "number") {
        return {
          ok: false,
          conflict: true,
          version: body.version,
          state: body.state,
          error: body.message ?? body.code ?? "version_conflict",
        };
      }
      if (res.status === 503 && (body.code === "maintenance" || body.error === "maintenance")) {
        return {
          ok: false,
          conflict: false,
          maintenance: true,
          text: typeof body.text === "string" ? body.text : "",
          until: typeof body.until === "number" ? body.until : null,
          error: "maintenance",
        };
      }
      return {
        ok: false,
        conflict: false,
        error: body.message ?? body.error ?? body.code ?? `HTTP ${res.status}`,
      };
    } catch (err) {
      lastErr = err;
    }
  }
  return { ok: false, conflict: false, error: lastErr instanceof Error ? lastErr.message : String(lastErr) };
}

/** 启动时拉取服务器端存档（无服务端或未登录时返回 null，走离线本地存档）。 */
export async function fetchServerSave(
  fetchImpl: typeof fetch = platformFetch,
): Promise<{
  version: number;
  state: State;
  playerId?: number;
  companyName?: string | null;
  tokens?: number;
  nextTokenAt?: number | null;
  reports?: import("../district/types").ReportView[];
} | null> {
  try {
    const res = await fetchImpl("/api/me", { credentials: "same-origin" });
    if (!res.ok) return null;
    const body = (await res.json()) as {
      version?: number;
      state?: State;
      playerId?: number;
      companyName?: string | null;
      tokens?: number;
      nextTokenAt?: number | null;
      reports?: import("../district/types").ReportView[];
    };
    if (body?.state && typeof body.version === "number") {
      return {
        version: body.version,
        state: body.state,
        playerId: body.playerId,
        companyName: body.companyName,
        tokens: body.tokens,
        nextTokenAt: body.nextTokenAt,
        reports: body.reports,
      };
    }
  } catch {
    // 离线或无后端时回退本地
  }
  return null;
}

export type DayCmdSender = (cmd: Command, baseVersion: number) => Promise<DayCmdResult>;

/**
 * 白天命令串行队列：
 * - 一次只发一条，成功后用服务器返回的 version/state 更新本地，再发下一条；
 * - 409 版本冲突时用服务器存档覆盖本地并通知界面；
 * - 网络失败在 postDayCommand 内部用同一 cmdId 重试。
 */
export class DayCmdQueue {
  private tail: Promise<void> = Promise.resolve();
  private version: number;
  private readonly send: DayCmdSender;
  private readonly onSync: (version: number, state: State) => void;
  private readonly onConflict?: (version: number, state: State, error: string) => void;
  private readonly onMaintenance?: (info: { text: string; until: number | null }) => void;
  private readonly onError?: (error: string) => void;

  constructor(opts: {
    version: number;
    send?: DayCmdSender;
    onSync: (version: number, state: State) => void;
    onConflict?: (version: number, state: State, error: string) => void;
    onMaintenance?: (info: { text: string; until: number | null }) => void;
    onError?: (error: string) => void;
  }) {
    this.version = opts.version;
    this.send = opts.send ?? ((cmd, baseVersion) => postDayCommand({ cmd, baseVersion }));
    this.onSync = opts.onSync;
    this.onConflict = opts.onConflict;
    this.onMaintenance = opts.onMaintenance;
    this.onError = opts.onError;
  }

  setVersion(version: number): void {
    this.version = version;
  }

  enqueue(cmd: Command): Promise<DayCmdResult> {
    const run = this.tail.then(async () => {
      const res = await this.send(cmd, this.version);
      if (res.ok) {
        this.version = res.version;
        this.onSync(res.version, res.state);
      } else if (res.conflict) {
        this.version = res.version;
        this.onConflict?.(res.version, res.state, res.error);
      } else if (res.maintenance) {
        this.onMaintenance?.({ text: res.text, until: res.until });
      } else {
        this.onError?.(res.error);
      }
      return res;
    });
    this.tail = run.then(
      () => undefined,
      () => undefined,
    );
    return run;
  }

  /**
   * 在队列里插一步（收工后台提交用）：它之后入队的命令要等它做完才发，
   * 这样它在里面 `setVersion` 换成收工后的版本，后面的命令就从新版本接着发。
   */
  after(task: () => Promise<void>): Promise<void> {
    const run = this.tail.then(task);
    this.tail = run.then(
      () => undefined,
      () => undefined,
    );
    return run;
  }

  flush(): Promise<void> {
    return this.tail;
  }
}
