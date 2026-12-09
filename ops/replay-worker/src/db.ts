import { existsSync } from "node:fs";
import { join } from "node:path";
import pg from "pg";
import type { ArtifactRow, ReplayJobRow, ResolvedVersion } from "./types.js";

const { Pool } = pg;

export function createPool(databaseUrl: string): pg.Pool {
  return new Pool({ connectionString: databaseUrl, max: 5 });
}

/// 原子认领一条 queued 状态的回放任务（SELECT ... FOR UPDATE SKIP LOCKED）。
export async function claimNextJob(pool: pg.Pool): Promise<ReplayJobRow | null> {
  const client = await pool.connect();
  try {
    await client.query("BEGIN");
    const sel = await client.query<ReplayJobRow>(
      `SELECT id, game, kind, params
       FROM replay_jobs
       WHERE status = 'queued'
       ORDER BY created_at ASC, id ASC
       FOR UPDATE SKIP LOCKED
       LIMIT 1`,
    );
    if (sel.rows.length === 0) {
      await client.query("COMMIT");
      return null;
    }
    const raw = sel.rows[0];
    const row: ReplayJobRow = {
      ...raw,
      id: Number(raw.id),
    };
    await client.query(
      `UPDATE replay_jobs
       SET status = 'running', started_at = now(), error = NULL
       WHERE id = $1`,
      [row.id],
    );
    await client.query("COMMIT");
    return row;
  } catch (err) {
    await client.query("ROLLBACK").catch(() => undefined);
    throw err;
  } finally {
    client.release();
  }
}

export async function markJobDone(
  pool: pg.Pool,
  jobId: number,
  resultPath: string,
  summary: unknown,
): Promise<void> {
  await pool.query(
    `UPDATE replay_jobs
     SET status = 'done', result_path = $2, summary = $3::jsonb, error = NULL, finished_at = now()
     WHERE id = $1`,
    [jobId, resultPath, JSON.stringify(summary)],
  );
}

export async function markJobFailed(
  pool: pg.Pool,
  jobId: number,
  error: string,
): Promise<void> {
  await pool.query(
    `UPDATE replay_jobs
     SET status = 'failed', error = $2, finished_at = now()
     WHERE id = $1`,
    [jobId, error],
  );
}

/// 根据 artifacts / configs 表解析归档胶水 `<game>.js`、城市配置 `city.jsonc` 与剧本数值配置路径；
/// 找不到指定的数值配置时回退到归档自带的 `<game>.jsonc`。
export async function resolveArtifactAndConfig(
  pool: pg.Pool,
  artifactsDir: string,
  game: string,
  buildSha: string,
  requestedConfigHash?: string | null,
  alreadyInferred = false,
  configText?: string | null,
): Promise<ResolvedVersion> {
  const artRes = await pool.query<ArtifactRow>(
    `SELECT game, build_sha, sim_version, config_hash, dir, has_install_config, has_state_hash_now
     FROM artifacts
     WHERE game = $1 AND build_sha = $2`,
    [game, buildSha],
  );
  if (artRes.rows.length === 0) {
    throw new Error(`未找到游戏 ${game} 的归档版本: ${buildSha}`);
  }
  const art = artRes.rows[0];
  const simDir = existsSync(art.dir) ? art.dir : join(artifactsDir, game, buildSha);
  const simJsPath = join(simDir, `${game}.js`);
  if (!existsSync(simJsPath)) {
    throw new Error(`归档目录缺少 ${game}.js: ${simJsPath}`);
  }
  const cityConfigPath = join(simDir, "city.jsonc");
  if (!existsSync(cityConfigPath)) {
    throw new Error(`归档目录缺少 city.jsonc: ${cityConfigPath}`);
  }

  if (typeof configText === "string" && configText.trim().length > 0) {
    if (!art.has_install_config) {
      throw new Error("该归档版本不支持 install_config，无法注入自定义配置原文");
    }
    const requested = (requestedConfigHash ?? "").trim();
    return {
      buildSha: art.build_sha,
      simJsPath,
      cityConfigPath,
      configPath: null,
      configText,
      configHash: requested || "inline",
      configInferred: false,
      hasInstallConfig: art.has_install_config,
      hasStateHashNow: art.has_state_hash_now,
    };
  }

  let configInferred = alreadyInferred;
  let configHash = (requestedConfigHash ?? "").trim();
  let configPath: string | null = null;

  if (configHash && configHash !== "embedded") {
    const cfgRes = await pool.query<{ path: string }>(
      `SELECT path FROM configs WHERE game = $1 AND config_hash = $2`,
      [game, configHash],
    );
    if (cfgRes.rows.length > 0) {
      const candidate = cfgRes.rows[0].path;
      configPath = existsSync(candidate)
        ? candidate
        : join(artifactsDir, game, "configs", `${configHash}.jsonc`);
    }
  }

  if (!configPath && configHash !== "embedded") {
    const fallback = join(simDir, `${game}.jsonc`);
    if (existsSync(fallback)) {
      configPath = fallback;
      if (configHash && configHash !== art.config_hash) {
        configInferred = true;
      } else if (!configHash) {
        configHash = art.config_hash;
        configInferred = true;
      }
    }
  }

  return {
    buildSha: art.build_sha,
    simJsPath,
    cityConfigPath,
    configPath,
    configText: null,
    configHash: configHash || art.config_hash,
    configInferred,
    hasInstallConfig: art.has_install_config,
    hasStateHashNow: art.has_state_hash_now,
  };
}
