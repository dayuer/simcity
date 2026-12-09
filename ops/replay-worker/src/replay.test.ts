import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import vm from "node:vm";
import pg from "pg";
import { afterEach, describe, expect, it } from "vitest";
import {
  claimNextJob,
  markJobDone,
  resolveArtifactAndConfig,
} from "./db.js";
import { processClaimedJob } from "./main.js";
import { ReplayExecutor } from "./runner.js";
import type { NightRecord, ResolvedVersion } from "./types.js";

// daijia-sim 与 sim-ops 同在 simcity 仓库根下
const DAIJIA_SIM = fileURLToPath(new URL("../../../daijia-sim/", import.meta.url));
const REAL_WASM_JS = `${DAIJIA_SIM}apps/web/src/games/daijia/wasm/node/daijia.js`;
const REAL_CITY = `${DAIJIA_SIM}config/city.jsonc`;
const REAL_CONFIG = `${DAIJIA_SIM}config/games/daijia.jsonc`;

function loadRealSim(): Record<string, (...args: unknown[]) => unknown> {
  const code = readFileSync(REAL_WASM_JS, "utf8");
  const mod = { exports: {} as Record<string, (...args: unknown[]) => unknown> };
  const fn = vm.compileFunction(
    code,
    ["exports", "require", "module", "__filename", "__dirname"],
    { filename: REAL_WASM_JS },
  );
  fn(mod.exports, createRequire(REAL_WASM_JS), mod, REAL_WASM_JS, dirname(REAL_WASM_JS));
  return mod.exports;
}

const tempDirs: string[] = [];
const executors: ReplayExecutor[] = [];

function makeTempDir(prefix: string): string {
  const d = mkdtempSync(join(tmpdir(), prefix));
  tempDirs.push(d);
  return d;
}

/** 假 sim 用的城市配置文件（假 sim 不读它，install_config 只是要一个能读的文件）。 */
function mockCity(): string {
  const p = join(makeTempDir("replay-city-"), "city.jsonc");
  writeFileSync(p, "{}", "utf8");
  return p;
}

function makeExecutor(timeoutMs?: number): ReplayExecutor {
  const ex = new ReplayExecutor({ timeoutMs });
  executors.push(ex);
  return ex;
}

afterEach(async () => {
  while (executors.length > 0) {
    await executors.pop()!.close();
  }
  while (tempDirs.length > 0) {
    rmSync(tempDirs.pop()!, { recursive: true, force: true });
  }
});

describe("replay-worker", () => {
  it("single 任务使用真实 daijia-sim node wasm 复现并与 run_night_json 哈希一致", async () => {
    expect(existsSync(REAL_WASM_JS)).toBe(true);
    expect(existsSync(REAL_CITY)).toBe(true);
    expect(existsSync(REAL_CONFIG)).toBe(true);

    const sim = loadRealSim();
    const cfgText = readFileSync(REAL_CONFIG, "utf8");
    sim.install_config(readFileSync(REAL_CITY, "utf8"), cfgText);

    const startState = JSON.parse(String(sim.new_state_json()));
    const ctx = { ownedSlots: [0, 3], fareBonusPct: 10 };
    const seed = 20261129;
    // 包含正常序操作与一条乱序操作，验证口径与 run_night_json 完全对齐
    const inputLog = [
      { type: "rest", tick: 12, driver: 1 },
      { type: "rest", tick: 5, driver: 2 },
      { type: "decide", tick: 150, choice: 0 },
    ];

    const expectedResultJson = String(
      sim.run_night_json(JSON.stringify(startState), JSON.stringify(ctx), seed, JSON.stringify(inputLog)),
    );
    const expectedHash = String(sim.night_hash_json(expectedResultJson));
    const expectedParsed = JSON.parse(expectedResultJson) as { net: number };

    const night: NightRecord = {
      id: 101,
      playerId: 7,
      seed,
      startSnapshot: { state: startState, ctx },
      inputLog,
      serverHash: expectedHash,
    };

    const replaysDir = makeTempDir("replay-single-");
    const executor = makeExecutor();
    const version: ResolvedVersion = {
      buildSha: "real-daijia-node",
      simJsPath: REAL_WASM_JS,
      cityConfigPath: REAL_CITY,
      configPath: REAL_CONFIG,
      configHash: "real",
      configInferred: false,
      hasInstallConfig: true,
      hasStateHashNow: false,
    };

    const { resultPath, summary } = await executor.runSingleJob({
      jobId: 1,
      replaysDir,
      version,
      night,
    });

    expect(summary.hash).toBe(expectedHash);
    expect(summary.matchesServer).toBe(true);
    expect(summary.net).toBe(expectedParsed.net);
    expect(summary.ticks).toBe(2880);

    const lines = readFileSync(resultPath, "utf8")
      .trim()
      .split("\n")
      .map((l) => JSON.parse(l) as { tick: number; inputs: unknown[]; summary: Record<string, number>; snapshot?: unknown });

    expect(lines).toHaveLength(2880);
    expect(lines[0].tick).toBe(0);
    expect(typeof lines[0].summary.cash).toBe("number");
    expect(lines[0].snapshot).toBeDefined();
    expect(lines[12].inputs).toHaveLength(1);
    // 非 60 倍数 tick 不存完整快照，60 倍数 tick 存完整快照
    expect(lines[1].snapshot).toBeUndefined();
    expect(lines[59].snapshot).toBeDefined();
  });

  it("locate 在人为篡改一个 clientCheckpoint 后能定位到准确下标和逐 tick 快照区间", async () => {
    const dir = makeTempDir("replay-locate-");
    const mockSimPath = join(dir, "sim.js");
    const cfgPath = join(dir, "gameplay.jsonc");
    writeFileSync(cfgPath, '{"stepBonus":2}', "utf8");
    writeFileSync(
      mockSimPath,
      `
let bonus = 1;
let session = null;
exports.install_config = (_city, txt) => {
  const obj = JSON.parse(txt);
  bonus = Number(obj.stepBonus || 1);
  return "cfg-mock-1";
};
exports.config_hash = () => "cfg-mock-1";
exports.new_night = (stateJson, _ctxJson, seed) => {
  const s = JSON.parse(stateJson);
  session = { tick: 0, cash: Number(s.cash || 0), seed: Number(seed || 0) };
};
exports.tick = () => {
  session.tick += 1;
  session.cash += bonus;
  return session.tick >= 12;
};
exports.input_json = (inpJson) => {
  const inp = JSON.parse(inpJson);
  if (inp.type === "tip") {
    session.cash += 5;
    return true;
  }
  return false;
};
exports.snapshot_json = () => JSON.stringify({ tick: session.tick, cash: session.cash });
exports.state_hash_now = () => "h-" + session.tick + "-" + session.cash;
exports.finish_json = () => JSON.stringify({ net: session.cash, state: { bankrupt: false } });
exports.night_hash_json = (resJson) => "nh-" + JSON.parse(resJson).net;
`,
      "utf8",
    );

    // checkpointTicks = 3，共 12 tick -> 4 个检查点 (tickDone = 3, 6, 9, 12)
    // 每个 tick cash += 2, tick 4 (第 5 tick) input tip +5 =>
    // tickDone=3: cash=6 -> h-3-6
    // tickDone=6: cash=17 -> h-6-17
    // tickDone=9: cash=23 -> h-9-23 (我们将下标 2 篡改为错误哈希!)
    // tickDone=12: cash=29 -> h-12-29
    const night: NightRecord = {
      id: 202,
      playerId: 9,
      seed: 1,
      startSnapshot: { save: { cash: 0 }, ctx: {} },
      inputLog: [{ type: "tip", tick: 4 }],
      checkpointTicks: [3],
      clientCheckpoints: ["h-3-6", "h-6-17", "TAMPERED-HASH", "h-12-29"],
      serverHash: "nh-29",
    };

    const replaysDir = makeTempDir("replay-locate-out-");
    const executor = makeExecutor();
    const { resultPath, summary } = await executor.runLocateJob({
      jobId: 2,
      replaysDir,
      version: {
        buildSha: "mock-v1",
        simJsPath: mockSimPath,
        cityConfigPath: mockCity(),
        configPath: cfgPath,
        configHash: "cfg-mock-1",
        configInferred: false,
        hasInstallConfig: true,
        hasStateHashNow: true,
      },
      night,
    });

    expect(summary.firstMismatchIndex).toBe(2);
    expect(summary.tickRange).toEqual([6, 9]);
    expect(summary.clientCheckpointHash).toBe("TAMPERED-HASH");
    expect(summary.replayCheckpointHash).toBe("h-9-23");
    expect(summary.matchesServer).toBe(true);

    const lines = readFileSync(resultPath, "utf8")
      .trim()
      .split("\n")
      .map((l) => JSON.parse(l) as { tick: number; tickDone: number; snapshot: { cash: number } });
    // 第 2 段检查点对应 tickDone 7, 8, 9 (loop tick = 6, 7, 8)
    expect(lines).toHaveLength(3);
    expect(lines.map((l) => l.tickDone)).toEqual([7, 8, 9]);
    expect(lines.every((l) => l.snapshot !== null && typeof l.snapshot.cash === "number")).toBe(true);
  });

  it("compare 输出完整 summary（含分位数、哈希差异和破产统计）", async () => {
    const dir = makeTempDir("replay-compare-");
    const simAPath = join(dir, "simA.js");
    const simBPath = join(dir, "simB.js");
    const cfgAPath = join(dir, "a.jsonc");
    const cfgBPath = join(dir, "b.jsonc");
    writeFileSync(cfgAPath, '{"mult":1}', "utf8");
    writeFileSync(cfgBPath, '{"mult":2}', "utf8");

    const makeMock = `
let mult = 1;
exports.install_config = (_city, t) => { mult = JSON.parse(t).mult; return "h-" + mult; };
exports.run_night_json = (stateJson, _ctx, seed) => {
  const s = JSON.parse(stateJson);
  const net = Number(seed) * mult;
  const bankrupt = Boolean(s.forceBankrupt) || net < 0;
  return JSON.stringify({ net, end: bankrupt ? "Bankrupt" : "Normal", state: { bankrupt } });
};
exports.night_hash_json = (res) => "h-" + JSON.parse(res).net;
`;
    writeFileSync(simAPath, makeMock, "utf8");
    writeFileSync(simBPath, makeMock, "utf8");

    const nights: NightRecord[] = [
      { id: 1, playerId: 1, seed: 100, startSnapshot: { save: { forceBankrupt: false }, ctx: {} } },
      { id: 2, playerId: 2, seed: 200, startSnapshot: { save: { forceBankrupt: false }, ctx: {} } },
      { id: 3, playerId: 3, seed: 300, startSnapshot: { save: { forceBankrupt: true }, ctx: {} } },
    ];

    const replaysDir = makeTempDir("replay-compare-out-");
    const executor = makeExecutor();
    const { resultPath, summary } = await executor.runCompareJob({
      jobId: 3,
      replaysDir,
      a: {
        buildSha: "sha-a",
        simJsPath: simAPath,
        cityConfigPath: mockCity(),
        configPath: cfgAPath,
        configHash: "cfg-a",
        configInferred: false,
        hasInstallConfig: true,
        hasStateHashNow: false,
      },
      b: {
        buildSha: "sha-b",
        simJsPath: simBPath,
        cityConfigPath: mockCity(),
        configPath: cfgBPath,
        configHash: "cfg-b",
        configInferred: false,
        hasInstallConfig: true,
        hasStateHashNow: false,
      },
      nights,
    });

    expect(summary).toEqual({
      count: 3,
      failedCount: 0,
      hashDiffers: 3,
      netA: { p10: 120, p50: 200, p90: 280 },
      netB: { p10: 240, p50: 400, p90: 560 },
      bankruptA: 1,
      bankruptB: 1,
    });
    const rows = readFileSync(resultPath, "utf8").trim().split("\n");
    expect(rows).toHaveLength(3);
  });

  it("compare 任务支持通过 params.b.configText 直接安装配置原文", async () => {
    const dir = makeTempDir("replay-compare-text-");
    const simPath = join(dir, "sim.js");
    const cfgAPath = join(dir, "a.jsonc");
    writeFileSync(cfgAPath, '{"mult":1}', "utf8");
    writeFileSync(
      simPath,
      `
let mult = 1;
exports.install_config = (_city, t) => {
  // 简易剥除 // 行注释后再解析 JSON
  const cleaned = t.split("\\n").filter((l) => !l.trim().startsWith("//")).join("\\n");
  mult = JSON.parse(cleaned).mult;
  return "h-" + mult;
};
exports.run_night_json = (_stateJson, _ctx, seed) => {
  const net = Number(seed) * mult;
  return JSON.stringify({ net, end: "Normal", state: { bankrupt: false } });
};
exports.night_hash_json = (res) => "h-" + JSON.parse(res).net;
`,
      "utf8",
    );

    const replaysDir = makeTempDir("replay-compare-text-out-");
    const executor = makeExecutor();
    const nights: NightRecord[] = [
      { id: 10, playerId: 1, seed: 50, startSnapshot: { state: {}, ctx: {} } },
      { id: 11, playerId: 2, seed: 100, startSnapshot: { state: {}, ctx: {} } },
    ];

    const { summary } = await processClaimedJob({
      job: {
        id: 77,
        game: "daijia",
        kind: "compare",
        params: {
          nights,
          a: { buildSha: "sha-1", configHash: "cfg-a" },
          b: {
            buildSha: "sha-1",
            configHash: "cfg-a",
            configText: '// inline JSONC\n{"mult": 3}',
          },
        },
      },
      artifactsDir: dir,
      replaysDir,
      executor,
      resolveVersion: async (_game, _sha, cfgHash, _inferred, cfgText) => ({
        buildSha: "sha-1",
        simJsPath: simPath,
        cityConfigPath: mockCity(),
        configPath: cfgText ? null : cfgAPath,
        configText: cfgText ?? null,
        configHash: cfgText ? "inline" : (cfgHash ?? "cfg-a"),
        configInferred: false,
        hasInstallConfig: true,
        hasStateHashNow: false,
      }),
    });

    const cmp = summary as {
      count: number;
      hashDiffers: number;
      netA: { p50: number };
      netB: { p50: number };
    };
    expect(cmp.count).toBe(2);
    expect(cmp.hashDiffers).toBe(2);
    expect(cmp.netA.p50).toBe(75);
    expect(cmp.netB.p50).toBe(225);

    // 不支持 install_config 时传入 configText 应报错
    await expect(
      executor.runCompareJob({
        jobId: 78,
        replaysDir,
        a: {
          buildSha: "sha-1",
          simJsPath: simPath,
          cityConfigPath: mockCity(),
          configPath: cfgAPath,
          configHash: "cfg-a",
          configInferred: false,
          hasInstallConfig: true,
          hasStateHashNow: false,
        },
        b: {
          buildSha: "sha-old",
          simJsPath: simPath,
          cityConfigPath: mockCity(),
          configPath: null,
          configText: '{"mult": 3}',
          configHash: "inline",
          configInferred: false,
          hasInstallConfig: false,
          hasStateHashNow: false,
        },
        nights,
      }),
    ).resolves.toMatchObject({
      summary: { failedCount: 2 },
    });
  });

  it("超时死循环夜晚会被强杀并记失败，后续任务在重建工作线程后照常执行", async () => {
    const dir = makeTempDir("replay-timeout-");
    const hangSimPath = join(dir, "hang.js");
    const okSimPath = join(dir, "ok.js");

    writeFileSync(
      hangSimPath,
      `
exports.new_night = () => {};
exports.tick = () => { while (true) {} };
exports.input_json = () => false;
exports.snapshot_json = () => "{}";
exports.finish_json = () => "{}";
exports.night_hash_json = () => "0";
`,
      "utf8",
    );
    writeFileSync(
      okSimPath,
      `
exports.new_night = () => {};
exports.tick = () => true;
exports.input_json = () => false;
exports.snapshot_json = () => JSON.stringify({ cash: 555 });
exports.finish_json = () => JSON.stringify({ net: 55 });
exports.night_hash_json = () => "ok-hash-55";
`,
      "utf8",
    );

    const replaysDir = makeTempDir("replay-timeout-out-");
    const executor = makeExecutor(250);
    const night: NightRecord = {
      id: 404,
      playerId: 1,
      seed: 1,
      startSnapshot: { state: {}, ctx: {} },
      serverHash: "ok-hash-55",
    };

    await expect(
      executor.runSingleJob({
        jobId: 4,
        replaysDir,
        version: {
          buildSha: "hang",
          simJsPath: hangSimPath,
          cityConfigPath: mockCity(),
          configPath: null,
          configHash: "embedded",
          configInferred: false,
          hasInstallConfig: false,
          hasStateHashNow: false,
        },
        night,
      }),
    ).rejects.toThrow("单晚回放超时");

    const next = await executor.runSingleJob({
      jobId: 5,
      replaysDir,
      version: {
        buildSha: "ok",
        simJsPath: okSimPath,
        cityConfigPath: mockCity(),
        configPath: null,
        configHash: "embedded",
        configInferred: false,
        hasInstallConfig: false,
        hasStateHashNow: false,
      },
      night,
    });

    expect(next.summary.hash).toBe("ok-hash-55");
    expect(next.summary.matchesServer).toBe(true);
  });

  it("缺少 state_hash_now 的版本执行 locate 时直接失败并说明原因", async () => {
    const replaysDir = makeTempDir("replay-no-cp-");
    const executor = makeExecutor();
    await expect(
      executor.runLocateJob({
        jobId: 6,
        replaysDir,
        version: {
          buildSha: "real-old",
          simJsPath: REAL_WASM_JS,
          cityConfigPath: REAL_CITY,
          configPath: REAL_CONFIG,
          configHash: "real",
          configInferred: false,
          hasInstallConfig: true,
          hasStateHashNow: false,
        },
        night: {
          id: 505,
          seed: 1,
          startSnapshot: { state: {}, ctx: {} },
          clientCheckpoints: ["abc"],
          checkpointTicks: [60],
        },
      }),
    ).rejects.toThrow("该版本不支持检查点");
  });

  it("Postgres 队列可认领 queued 任务并解析 artifacts/configs（设置 DATABASE_URL 时执行）", async () => {
    const dbUrl = process.env.DATABASE_URL?.trim();
    if (!dbUrl) {
      return;
    }

    const dir = makeTempDir("replay-pg-");
    const simDir = join(dir, "daijia", "sha-pg");
    const cfgDir = join(dir, "daijia", "configs");
    mkdirSync(simDir, { recursive: true });
    mkdirSync(cfgDir, { recursive: true });
    writeFileSync(join(simDir, "daijia.js"), "exports.run_night_json=()=>'{}';", "utf8");
    writeFileSync(join(simDir, "city.jsonc"), "{}", "utf8");
    writeFileSync(join(simDir, "daijia.jsonc"), '{"v":1}', "utf8");
    writeFileSync(join(cfgDir, "cfg-pg.jsonc"), '{"v":1}', "utf8");

    const schema = `test_rw_${Date.now()}_${Math.floor(Math.random() * 10000)}`;
    const adminPool = new pg.Pool({ connectionString: dbUrl });
    await adminPool.query(`CREATE SCHEMA ${schema}`);
    const pool = new pg.Pool({
      connectionString: dbUrl,
      options: `-c search_path=${schema}`,
    });

    try {
      await pool.query(`
        CREATE TABLE artifacts (
          game TEXT NOT NULL,
          build_sha TEXT NOT NULL,
          sim_version INTEGER NOT NULL,
          config_hash TEXT NOT NULL,
          dir TEXT NOT NULL,
          has_install_config BOOLEAN NOT NULL,
          has_state_hash_now BOOLEAN NOT NULL,
          created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
          PRIMARY KEY (game, build_sha)
        );
        CREATE TABLE configs (
          game TEXT NOT NULL,
          config_hash TEXT NOT NULL,
          path TEXT NOT NULL,
          PRIMARY KEY (game, config_hash)
        );
        CREATE TABLE replay_jobs (
          id BIGSERIAL PRIMARY KEY,
          game TEXT NOT NULL,
          kind TEXT NOT NULL,
          params JSONB NOT NULL,
          status TEXT NOT NULL DEFAULT 'queued',
          result_path TEXT,
          summary JSONB,
          error TEXT,
          created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
          started_at TIMESTAMPTZ,
          finished_at TIMESTAMPTZ
        );
      `);

      await pool.query(
        `INSERT INTO artifacts (game, build_sha, sim_version, config_hash, dir, has_install_config, has_state_hash_now)
         VALUES ('daijia', 'sha-pg', 58, 'cfg-pg', $1, true, false)`,
        [simDir],
      );
      await pool.query(
        `INSERT INTO configs (game, config_hash, path) VALUES ('daijia', 'cfg-pg', $1)`,
        [join(cfgDir, "cfg-pg.jsonc")],
      );
      await pool.query(
        `INSERT INTO replay_jobs (game, kind, params) VALUES ('daijia', 'single', $1::jsonb)`,
        [JSON.stringify({ buildSha: "sha-pg", configHash: "cfg-pg", night: { seed: 1, startSnapshot: {} } })],
      );

      const claimed = await claimNextJob(pool);
      expect(claimed?.id).toBe(1);
      expect(claimed?.kind).toBe("single");

      // 已被认领，再次认领返回 null
      expect(await claimNextJob(pool)).toBeNull();

      const resolved = await resolveArtifactAndConfig(pool, dir, "daijia", "sha-pg", "cfg-pg");
      expect(resolved.simJsPath).toBe(join(simDir, "daijia.js"));
      expect(resolved.cityConfigPath).toBe(join(simDir, "city.jsonc"));
      expect(resolved.configPath).toBe(join(cfgDir, "cfg-pg.jsonc"));
      expect(resolved.configInferred).toBe(false);

      // 未知 configHash 回退到归档自带 daijia.jsonc 并标记 configInferred
      const inferred = await resolveArtifactAndConfig(pool, dir, "daijia", "sha-pg", "missing-hash");
      expect(inferred.configPath).toBe(join(simDir, "daijia.jsonc"));
      expect(inferred.configInferred).toBe(true);

      // 传入 configText 时优先使用内联文本而非本地文件
      const inlineResolved = await resolveArtifactAndConfig(
        pool,
        dir,
        "daijia",
        "sha-pg",
        null,
        false,
        '{"v": 9}',
      );
      expect(inlineResolved.configPath).toBeNull();
      expect(inlineResolved.configText).toBe('{"v": 9}');
      expect(inlineResolved.configInferred).toBe(false);

      await markJobDone(pool, 1, "/data/replays/1.jsonl", { hash: "abc" });
      const checkRow = await pool.query<{ status: string; result_path: string }>(
        `SELECT status, result_path FROM replay_jobs WHERE id = 1`,
      );
      expect(checkRow.rows[0].status).toBe("done");
      expect(checkRow.rows[0].result_path).toBe("/data/replays/1.jsonl");
    } finally {
      await pool.end();
      await adminPool.query(`DROP SCHEMA IF EXISTS ${schema} CASCADE`);
      await adminPool.end();
    }
  });
});
