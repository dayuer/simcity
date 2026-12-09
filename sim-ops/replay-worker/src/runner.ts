import { mkdirSync, renameSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { Worker } from "node:worker_threads";
import type {
  CompareSummary,
  LocateSummary,
  NetPercentiles,
  NightRecord,
  ResolvedVersion,
  SingleSummary,
} from "./types.js";

export const DEFAULT_NIGHT_TIMEOUT_MS = 10_000;

interface WorkerReply {
  reqId: number;
  ok: boolean;
  result?: unknown;
  error?: string;
}

interface PendingRequest {
  resolve: (val: unknown) => void;
  reject: (err: Error) => void;
  timer: NodeJS.Timeout;
}

export interface CompareNightLine {
  nightId: number | null;
  playerId: number | null;
  hashA: string;
  hashB: string;
  hashDiff: boolean;
  netA: number;
  netB: number;
  netDiff: number;
  bankruptA: boolean;
  bankruptB: boolean;
  error?: string;
}

/// 计算已升序排列数值数组的分位数（线性插值）。
export function percentile(sorted: number[], p: number): number {
  if (sorted.length === 0) return 0;
  if (sorted.length === 1) return sorted[0];
  const idx = (p / 100) * (sorted.length - 1);
  const lo = Math.floor(idx);
  const hi = Math.ceil(idx);
  const raw = sorted[lo] + (sorted[hi] - sorted[lo]) * (idx - lo);
  return Math.round(raw * 100) / 100;
}

export function computePercentiles(values: number[]): NetPercentiles {
  const sorted = [...values].sort((a, b) => a - b);
  return {
    p10: percentile(sorted, 10),
    p50: percentile(sorted, 50),
    p90: percentile(sorted, 90),
  };
}

/// 将 JSONL 行原子写入指定文件。
export function writeJsonlFile(filePath: string, lines: unknown[]): void {
  const dir = dirname(filePath);
  mkdirSync(dir, { recursive: true });
  const content = lines.map((line) => JSON.stringify(line)).join("\n") + (lines.length > 0 ? "\n" : "");
  const tmpPath = `${filePath}.${process.pid}.${Date.now()}.tmp`;
  writeFileSync(tmpPath, content, "utf8");
  renameSync(tmpPath, filePath);
}

/// 持有长驻工作线程（单线程串行执行），带单晚 CPU 超时终止与自动重建能力。
export class ReplayExecutor {
  private worker: Worker | null = null;
  private nextReqId = 1;
  private pending: { reqId: number; item: PendingRequest } | null = null;
  private readonly timeoutMs: number;
  private readonly workerUrl: URL;

  constructor(options?: { timeoutMs?: number }) {
    this.timeoutMs = options?.timeoutMs ?? DEFAULT_NIGHT_TIMEOUT_MS;
    this.workerUrl = new URL("./night_worker.mjs", import.meta.url);
  }

  private ensureWorker(): Worker {
    if (this.worker) {
      return this.worker;
    }
    const w = new Worker(this.workerUrl);
    w.on("message", (msg: WorkerReply) => {
      const cur = this.pending;
      if (!cur || cur.reqId !== msg.reqId) return;
      this.pending = null;
      clearTimeout(cur.item.timer);
      if (msg.ok) {
        cur.item.resolve(msg.result);
      } else {
        cur.item.reject(new Error(msg.error || "回放执行失败"));
      }
    });
    w.on("error", (err) => {
      const cur = this.pending;
      this.pending = null;
      this.worker = null;
      if (cur) {
        clearTimeout(cur.item.timer);
        cur.item.reject(err instanceof Error ? err : new Error(String(err)));
      }
    });
    w.on("exit", (code) => {
      const cur = this.pending;
      this.pending = null;
      if (this.worker === w) {
        this.worker = null;
      }
      if (cur) {
        clearTimeout(cur.item.timer);
        cur.item.reject(new Error(`回放工作线程意外退出 (code=${code})`));
      }
    });
    this.worker = w;
    return w;
  }

  private execInWorker<T>(op: string, payload: unknown, timeoutMs = this.timeoutMs): Promise<T> {
    if (this.pending) {
      return Promise.reject(new Error("工作线程正忙（仅支持串行执行）"));
    }
    const w = this.ensureWorker();
    const reqId = this.nextReqId++;

    return new Promise<T>((resolve, reject) => {
      const timer = setTimeout(() => {
        const cur = this.pending;
        if (!cur || cur.reqId !== reqId) return;
        this.pending = null;
        this.worker = null;
        w.terminate().finally(() => {
          reject(new Error(`单晚回放超时（超过 ${timeoutMs}ms）`));
        });
      }, timeoutMs);

      this.pending = {
        reqId,
        item: {
          resolve: resolve as (val: unknown) => void,
          reject,
          timer,
        },
      };

      w.postMessage({ reqId, op, payload });
    });
  }

  async close(): Promise<void> {
    const cur = this.pending;
    this.pending = null;
    if (cur) {
      clearTimeout(cur.item.timer);
      cur.item.reject(new Error("执行器已关闭"));
    }
    const w = this.worker;
    this.worker = null;
    if (w) {
      await w.terminate();
    }
  }

  async runSingleJob(opts: {
    jobId: number;
    replaysDir: string;
    version: ResolvedVersion;
    night: NightRecord;
    timeoutMs?: number;
  }): Promise<{ resultPath: string; summary: SingleSummary }> {
    const res = await this.execInWorker<{ lines: unknown[]; summary: SingleSummary }>(
      "single",
      {
        simJsPath: opts.version.simJsPath,
        cityConfigPath: opts.version.cityConfigPath,
        configPath: opts.version.configPath,
        hasInstallConfig: opts.version.hasInstallConfig,
        hasStateHashNow: opts.version.hasStateHashNow,
        configInferred: opts.version.configInferred,
        night: opts.night,
      },
      opts.timeoutMs,
    );
    const resultPath = join(opts.replaysDir, `${opts.jobId}.jsonl`);
    writeJsonlFile(resultPath, res.lines);
    return { resultPath, summary: res.summary };
  }

  async runLocateJob(opts: {
    jobId: number;
    replaysDir: string;
    version: ResolvedVersion;
    night: NightRecord;
    timeoutMs?: number;
  }): Promise<{ resultPath: string; summary: LocateSummary }> {
    if (!opts.version.hasStateHashNow) {
      throw new Error("该版本不支持检查点（缺少 state_hash_now 导出）");
    }
    const res = await this.execInWorker<{ lines: unknown[]; summary: LocateSummary }>(
      "locate",
      {
        simJsPath: opts.version.simJsPath,
        cityConfigPath: opts.version.cityConfigPath,
        configPath: opts.version.configPath,
        hasInstallConfig: opts.version.hasInstallConfig,
        hasStateHashNow: opts.version.hasStateHashNow,
        configInferred: opts.version.configInferred,
        night: opts.night,
      },
      opts.timeoutMs,
    );
    const resultPath = join(opts.replaysDir, `${opts.jobId}.jsonl`);
    writeJsonlFile(resultPath, res.lines);
    return { resultPath, summary: res.summary };
  }

  async runCompareJob(opts: {
    jobId: number;
    replaysDir: string;
    a: ResolvedVersion;
    b: ResolvedVersion;
    nights: NightRecord[];
    timeoutMs?: number;
  }): Promise<{ resultPath: string; summary: CompareSummary }> {
    const lines: CompareNightLine[] = [];
    const netsA: number[] = [];
    const netsB: number[] = [];
    let hashDiffers = 0;
    let bankruptA = 0;
    let bankruptB = 0;
    let failedCount = 0;

    for (const night of opts.nights) {
      try {
        const line = await this.execInWorker<CompareNightLine>(
          "compareOne",
          {
            a: {
              simJsPath: opts.a.simJsPath,
              cityConfigPath: opts.a.cityConfigPath,
              configPath: opts.a.configPath,
              configText: opts.a.configText ?? null,
              hasInstallConfig: opts.a.hasInstallConfig,
            },
            b: {
              simJsPath: opts.b.simJsPath,
              cityConfigPath: opts.b.cityConfigPath,
              configPath: opts.b.configPath,
              configText: opts.b.configText ?? null,
              hasInstallConfig: opts.b.hasInstallConfig,
            },
            night,
          },
          opts.timeoutMs,
        );
        lines.push(line);
        netsA.push(line.netA);
        netsB.push(line.netB);
        if (line.hashDiff) hashDiffers++;
        if (line.bankruptA) bankruptA++;
        if (line.bankruptB) bankruptB++;
      } catch (err) {
        failedCount++;
        lines.push({
          nightId: night.id ?? null,
          playerId: night.playerId ?? null,
          hashA: "",
          hashB: "",
          hashDiff: false,
          netA: 0,
          netB: 0,
          netDiff: 0,
          bankruptA: false,
          bankruptB: false,
          error: err instanceof Error ? err.message : String(err),
        });
      }
    }

    const resultPath = join(opts.replaysDir, `${opts.jobId}.jsonl`);
    writeJsonlFile(resultPath, lines);

    const summary: CompareSummary = {
      count: opts.nights.length,
      failedCount,
      hashDiffers,
      netA: computePercentiles(netsA),
      netB: computePercentiles(netsB),
      bankruptA,
      bankruptB,
    };
    return { resultPath, summary };
  }
}
