import { pathToFileURL } from "node:url";
import {
  claimNextJob,
  createPool,
  markJobDone,
  markJobFailed,
  resolveArtifactAndConfig,
} from "./db.js";
import { DEFAULT_NIGHT_TIMEOUT_MS, ReplayExecutor } from "./runner.js";
import type {
  CompareJobParams,
  LocateJobParams,
  ReplayJobRow,
  SingleJobParams,
} from "./types.js";

/// 生成启动横幅文本。
export function banner(): string {
  return "replay-worker ready";
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

export async function processClaimedJob(opts: {
  job: ReplayJobRow;
  artifactsDir: string;
  replaysDir: string;
  executor: ReplayExecutor;
  resolveVersion: (
    game: string,
    buildSha: string,
    configHash?: string | null,
    inferred?: boolean,
    configText?: string | null,
  ) => ReturnType<typeof resolveArtifactAndConfig>;
  timeoutMs?: number;
}): Promise<{ resultPath: string; summary: unknown }> {
  const { job, replaysDir, executor, resolveVersion, timeoutMs } = opts;

  if (job.kind === "single") {
    const p = job.params as SingleJobParams;
    const version = await resolveVersion(job.game, p.buildSha, p.configHash, Boolean(p.configInferred));
    return executor.runSingleJob({
      jobId: job.id,
      replaysDir,
      version,
      night: p.night,
      timeoutMs,
    });
  }

  if (job.kind === "locate") {
    const p = job.params as LocateJobParams;
    const version = await resolveVersion(job.game, p.buildSha, p.configHash, Boolean(p.configInferred));
    return executor.runLocateJob({
      jobId: job.id,
      replaysDir,
      version,
      night: p.night,
      timeoutMs,
    });
  }

  if (job.kind === "compare") {
    const p = job.params as CompareJobParams;
    const [a, b] = await Promise.all([
      resolveVersion(job.game, p.a.buildSha, p.a.configHash, false, p.a.configText),
      resolveVersion(job.game, p.b.buildSha, p.b.configHash, false, p.b.configText),
    ]);
    return executor.runCompareJob({
      jobId: job.id,
      replaysDir,
      a,
      b,
      nights: Array.isArray(p.nights) ? p.nights : [],
      timeoutMs,
    });
  }

  throw new Error(`不支持的回放任务类型: ${String(job.kind)}`);
}

export async function runWorkerLoop(): Promise<void> {
  const databaseUrl = process.env.DATABASE_URL?.trim();
  if (!databaseUrl) {
    throw new Error("缺少必填环境变量 DATABASE_URL");
  }
  const artifactsDir = process.env.ARTIFACTS_DIR?.trim() || "/data/artifacts";
  const replaysDir = process.env.REPLAYS_DIR?.trim() || "/data/replays";
  const pollIntervalMs = Number(process.env.POLL_INTERVAL_MS ?? 1000) || 1000;
  const timeoutMs = Number(process.env.NIGHT_TIMEOUT_MS ?? DEFAULT_NIGHT_TIMEOUT_MS) || DEFAULT_NIGHT_TIMEOUT_MS;

  const pool = createPool(databaseUrl);
  const executor = new ReplayExecutor({ timeoutMs });
  let stopping = false;

  const stop = () => {
    stopping = true;
  };
  process.on("SIGINT", stop);
  process.on("SIGTERM", stop);

  console.log(`${banner()} (artifacts=${artifactsDir}, replays=${replaysDir})`);

  try {
    while (!stopping) {
      let job: ReplayJobRow | null = null;
      try {
        job = await claimNextJob(pool);
      } catch (err) {
        console.error("[replay-worker] 领取任务失败:", err);
        await sleep(pollIntervalMs);
        continue;
      }

      if (!job) {
        await sleep(pollIntervalMs);
        continue;
      }

      console.log(`[replay-worker] 开始执行任务 #${job.id} (${job.game}/${job.kind})`);
      try {
        const { resultPath, summary } = await processClaimedJob({
          job,
          artifactsDir,
          replaysDir,
          executor,
          timeoutMs,
          resolveVersion: (game, buildSha, configHash, inferred, configText) =>
            resolveArtifactAndConfig(
              pool,
              artifactsDir,
              game,
              buildSha,
              configHash,
              inferred,
              configText,
            ),
        });
        await markJobDone(pool, job.id, resultPath, summary);
        console.log(`[replay-worker] 任务 #${job.id} 完成 -> ${resultPath}`);
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        console.error(`[replay-worker] 任务 #${job.id} 失败: ${msg}`);
        await markJobFailed(pool, job.id, msg).catch((dbErr) => {
          console.error(`[replay-worker] 写入任务 #${job.id} 失败状态出错:`, dbErr);
        });
      }
    }
  } finally {
    await executor.close();
    await pool.end();
  }
}

if (
  process.argv[1] &&
  import.meta.url === pathToFileURL(process.argv[1]).href
) {
  runWorkerLoop().catch((err) => {
    console.error("[replay-worker] 致命错误:", err);
    process.exit(1);
  });
}
