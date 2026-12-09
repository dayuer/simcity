// 白天会话：存档 + 版本号 + 本地 wasm 乐观应用 + 串行 /api/daijia/cmd 队列。
// 做法和网页版 main.ts 的 runCmd 一致：先本地算（立刻有反馈），再排队发服务器，服务器的存档为准。

import type { Command, NightFinishResp, State } from "../api/gen";
import type { FetchFn } from "../../../../../platform/web/src/base/bearerFetch";
import { DayCmdQueue, postDayCommand, type DayCmdSender } from "./api";
import { screenFor, type DayScreen } from "./flow";
import type { Tables } from "./tables";
import { isMaintenance, submitNight, type SubmitOutcome } from "../night/submit";

export interface DaySim {
  apply_command_json(state: string, cmd: string): string;
}

export type ApplyResult = { ok: true } | { ok: false; error: string };

export interface DaySessionOpts {
  state: State;
  version: number;
  tables: Tables;
  sim: DaySim;
  /** 发命令的实现；缺省走 postDayCommand（用 fetchImpl）。测试里直接给假的。 */
  send?: DayCmdSender;
  fetchImpl?: FetchFn;
  onMaintenance?: (info: { text: string; until: number | null }) => void;
}

export class DaySession {
  state: State;
  version: number;
  readonly tables: Tables;
  /** 第 5 章通关大事记页这一局看过没有（会话内标记，不进 State；点「继续」后才轮到跳年页）。 */
  chronicleSeen = false;
  /** 最近一次同步问题（断网、冲突）；下一条命令成功入队时清掉。 */
  lastError: string | null = null;
  private pending = 0;
  private readonly sim: DaySim;
  private readonly queue: DayCmdQueue;
  private readonly listeners = new Set<() => void>();
  private readonly onMaintenance?: (info: { text: string; until: number | null }) => void;

  constructor(o: DaySessionOpts) {
    this.state = o.state;
    this.version = o.version;
    this.tables = o.tables;
    this.sim = o.sim;
    this.onMaintenance = o.onMaintenance;
    const send: DayCmdSender =
      o.send ?? ((cmd, baseVersion) => postDayCommand({ cmd, baseVersion, fetchImpl: o.fetchImpl as typeof fetch | undefined }));
    this.queue = new DayCmdQueue({
      version: o.version,
      send,
      // pending 还包含正在回调的这一条：只有它是最后一条时才采纳服务器存档，否则会把更新的本地状态盖回旧的
      onSync: (v, s) => {
        this.version = v;
        if (this.pending <= 1) this.state = s;
        this.emit();
      },
      onConflict: (v, s) => {
        this.version = v;
        this.state = s;
        this.lastError = "存档已与服务器同步";
        this.emit();
      },
      onMaintenance: o.onMaintenance,
      onError: (e) => {
        this.lastError = e;
        this.emit();
      },
    });
  }

  /** 现在该显示哪一屏（复盘 / BUFF / 章节开场 / 晨间卡 / 经营页）。 */
  get screen(): DayScreen {
    return screenFor(this.state, this.chronicleSeen);
  }

  /** 大事记页点了「继续」：标记看过，下一屏是跳年页。 */
  ackChronicle(): void {
    this.chronicleSeen = true;
    this.emit();
  }

  /** 还有命令在路上。 */
  get busy(): boolean {
    return this.pending > 0;
  }

  onChange(f: () => void): () => void {
    this.listeners.add(f);
    return () => void this.listeners.delete(f);
  }

  /** 应用一条命令。sim 拒绝（钱不够等）返回错误，不改本地、不入队。 */
  apply(cmd: Command): ApplyResult {
    const out = JSON.parse(this.sim.apply_command_json(JSON.stringify(this.state), JSON.stringify(cmd))) as {
      state?: State;
      error?: string;
    };
    if (out.error || !out.state) return { ok: false, error: String(out.error ?? "命令失败") };
    this.state = out.state;
    this.lastError = null;
    this.pending += 1;
    void this.queue.enqueue(cmd).finally(() => {
      this.pending -= 1;
      this.emit();
    });
    this.emit();
    return { ok: true };
  }

  /** 收工后用服务器给的新存档和版本替换本地的，并让命令队列从新版本接着发。 */
  adopt(state: State, version: number): void {
    this.state = state;
    this.version = version;
    this.queue.setVersion(version);
    this.lastError = null;
    this.emit();
  }

  /**
   * 收工：先用本地算出的存档（玩家立刻看到结算），再在命令队列里排上后台提交。
   * 提交完成前入队的白天命令会等它，之后从收工后的版本接着发；服务器重跑和本地不一致时以服务器为准。
   */
  settleNight(local: State, submit: () => Promise<NightFinishResp>, sleep?: (ms: number) => Promise<void>): Promise<SubmitOutcome> {
    this.state = local;
    this.lastError = null;
    this.pending += 1;
    this.emit();
    let out: SubmitOutcome = { ok: false, error: new Error("没有提交") };
    return this.queue
      .after(async () => {
        out = await submitNight(submit, sleep);
        if (out.ok) {
          this.version = out.fin.version;
          this.queue.setVersion(out.fin.version);
          // 收工后玩家又发了命令时，本地存档比服务器这份新：等那些命令同步回来再采纳服务器的
          if (this.pending <= 1) this.state = out.fin.result.state;
          if (out.fin.hashMatch === false) this.lastError = "昨晚的账已按服务器核对结果更正";
        } else if (isMaintenance(out.error)) {
          this.onMaintenance?.({ text: out.error.body.text ?? "", until: out.error.body.until ?? null });
        } else {
          this.lastError = "昨晚的结算还没交上去，下次开工时会自动补交";
        }
      })
      .finally(() => {
        this.pending -= 1;
        this.emit();
      })
      .then(() => out);
  }

  /** 等所有排队的命令发完（测试和切到夜晚前用）。 */
  flush(): Promise<void> {
    return this.queue.flush();
  }

  private emit(): void {
    this.listeners.forEach((f) => f());
  }
}
