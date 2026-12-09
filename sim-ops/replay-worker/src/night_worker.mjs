// 工作线程：按路径缓存 wasm-bindgen nodejs 模块，并在单晚超时保护下执行回放。
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname } from "node:path";
import vm from "node:vm";
import { isMainThread, parentPort } from "node:worker_threads";

const MAX_TICKS = 100_000;
const FULL_SNAPSHOT_INTERVAL = 60;

/** 按胶水 `<game>.js` 绝对路径缓存已加载的 wasm 模块导出。 */
const moduleCache = new Map();

function loadSimModule(simJsPath) {
  let cached = moduleCache.get(simJsPath);
  if (cached) {
    return cached;
  }
  const code = readFileSync(simJsPath, "utf8");
  const mod = { exports: {} };
  const localRequire = createRequire(simJsPath);
  // 使用 CJS 函数包装执行，避免外层目录存在 "type": "module" 的 package.json 时 require() 报错
  const fn = vm.compileFunction(
    code,
    ["exports", "require", "module", "__filename", "__dirname"],
    { filename: simJsPath },
  );
  fn(mod.exports, localRequire, mod, simJsPath, dirname(simJsPath));
  cached = mod.exports;
  moduleCache.set(simJsPath, cached);
  return cached;
}

/// 装配置：install_config(城市配置, 剧本数值配置)。城市配置跟归档走；数值配置优先用传入原文（数值对比），
/// 其次用 configs 表 / 归档自带的文件，都没有就装 wasm 内置默认值。
function applyConfig(sim, cityConfigPath, configPath, hasInstallConfig, configText = null) {
  const inline = typeof configText === "string" && configText.trim().length > 0 ? configText : null;
  if (!hasInstallConfig || typeof sim.install_config !== "function") {
    if (inline) throw new Error("该版本不支持 install_config，无法应用 configText");
    sim.install_default_config?.();
    return;
  }
  const gameText = inline ?? (configPath ? readFileSync(configPath, "utf8") : "");
  if (gameText.trim().length === 0) {
    sim.install_default_config?.();
    return;
  }
  sim.install_config(readFileSync(cityConfigPath, "utf8"), gameText);
}

function extractSnapshotParts(night) {
  const raw = night?.startSnapshot ?? {};
  const stateVal =
    raw && typeof raw === "object"
      ? (raw.state ?? raw.save ?? raw)
      : raw;
  const ctxVal =
    raw && typeof raw === "object" && raw.ctx !== undefined
      ? raw.ctx
      : { ownedSlots: [], fareBonusPct: 0 };

  const stateJson = typeof stateVal === "string" ? stateVal : JSON.stringify(stateVal);
  const ctxJson = typeof ctxVal === "string" ? ctxVal : JSON.stringify(ctxVal);
  const seed = (Number(night?.seed ?? 0) >>> 0);
  const inputLog = Array.isArray(night?.inputLog) ? night.inputLog : [];
  return { stateJson, ctxJson, seed, inputLog };
}

function splitInputs(rawInputs) {
  const accepted = [];
  const rejected = [];
  let lastTick = 0;
  for (const inp of rawInputs) {
    if (
      !inp ||
      typeof inp !== "object" ||
      typeof inp.tick !== "number" ||
      !Number.isInteger(inp.tick) ||
      inp.tick < lastTick ||
      inp.tick >= MAX_TICKS
    ) {
      rejected.push(inp);
    } else {
      lastTick = inp.tick;
      accepted.push(inp);
    }
  }
  return { accepted, rejected };
}

function extractNumericSummary(snapshotObj) {
  const out = {};
  if (!snapshotObj || typeof snapshotObj !== "object" || Array.isArray(snapshotObj)) {
    return out;
  }
  for (const [k, v] of Object.entries(snapshotObj)) {
    if (typeof v === "number" && Number.isFinite(v)) {
      out[k] = v;
    }
  }
  return out;
}

function safeSnapshot(sim) {
  if (typeof sim.snapshot_json !== "function") {
    return null;
  }
  try {
    return JSON.parse(sim.snapshot_json());
  } catch {
    return null;
  }
}

function makeCheckpointMatcher(night) {
  const clientCps = Array.isArray(night?.clientCheckpoints) ? night.clientCheckpoints : [];
  const rawTicks = night?.checkpointTicks;

  if (typeof rawTicks === "number" && Number.isInteger(rawTicks) && rawTicks > 0) {
    return {
      total: clientCps.length,
      clientCps,
      shouldCheck(tickDone, cpIdx) {
        return cpIdx < clientCps.length && tickDone % rawTicks === 0;
      },
    };
  }

  if (Array.isArray(rawTicks) && rawTicks.length > 0) {
    if (rawTicks.length === 1 && clientCps.length > 1) {
      const interval = Number(rawTicks[0]);
      if (!Number.isInteger(interval) || interval <= 0) {
        throw new Error(`非法的 checkpointTicks 间隔: ${rawTicks[0]}`);
      }
      return {
        total: clientCps.length,
        clientCps,
        shouldCheck(tickDone, cpIdx) {
          return cpIdx < clientCps.length && tickDone % interval === 0;
        },
      };
    }
    return {
      total: Math.min(clientCps.length, rawTicks.length),
      clientCps,
      shouldCheck(tickDone, cpIdx) {
        return cpIdx < clientCps.length && cpIdx < rawTicks.length && tickDone === Number(rawTicks[cpIdx]);
      },
    };
  }

  // 若旧记录未传 checkpointTicks 但长度为 48（默认 2880/60），按 60 推断
  if (clientCps.length === 48) {
    return {
      total: clientCps.length,
      clientCps,
      shouldCheck(tickDone, cpIdx) {
        return cpIdx < clientCps.length && tickDone % 60 === 0;
      },
    };
  }

  throw new Error("夜晚记录缺少 checkpointTicks，无法比对检查点");
}

function runSingleOrLocate(payload) {
  const { mode, simJsPath, cityConfigPath, configPath, hasInstallConfig, hasStateHashNow, configInferred, night } =
    payload;
  const sim = loadSimModule(simJsPath);

  if (mode === "locate") {
    if (!hasStateHashNow || typeof sim.state_hash_now !== "function") {
      throw new Error("该版本不支持检查点（缺少 state_hash_now 导出）");
    }
    if (!Array.isArray(night?.clientCheckpoints) || night.clientCheckpoints.length === 0) {
      throw new Error("夜晚记录缺少 clientCheckpoints，无法执行分歧定位");
    }
  }

  applyConfig(sim, cityConfigPath, configPath, hasInstallConfig);

  const cpMatcher = mode === "locate" ? makeCheckpointMatcher(night) : null;
  const { stateJson, ctxJson, seed, inputLog } = extractSnapshotParts(night);
  const { accepted, rejected } = splitInputs(inputLog);

  sim.new_night(stateJson, ctxJson, seed);

  let cursor = 0;
  let ticks = 0;
  const singleLines = [];

  // locate 模式下仅保留当前检查点区间内的逐 tick 完整快照，避免无谓占用内存
  let prevCpTick = 0;
  let cpIdx = 0;
  let segmentBuffer = [];
  let mismatch = null;

  for (let t = 0; t < MAX_TICKS; t++) {
    const done = Boolean(sim.tick());
    const tickDone = t + 1;
    ticks = tickDone;

    const tickInputs = [];
    while (cursor < accepted.length && accepted[cursor].tick === t) {
      const inp = accepted[cursor];
      const applied = Boolean(sim.input_json(JSON.stringify(inp)));
      tickInputs.push({ ...inp, applied });
      cursor++;
    }

    const needFullSnapshot =
      (mode === "locate" && mismatch === null) ||
      (mode === "single" && (t === 0 || tickDone % FULL_SNAPSHOT_INTERVAL === 0 || done));

    let snapObj = null;
    if (needFullSnapshot || mode === "single") {
      snapObj = safeSnapshot(sim);
    }

    if (mode === "single") {
      const line = {
        tick: t,
        tickDone,
        inputs: tickInputs,
        summary: extractNumericSummary(snapObj),
      };
      if (needFullSnapshot && snapObj !== null) {
        line.snapshot = snapObj;
      }
      singleLines.push(line);
    } else if (mode === "locate" && mismatch === null) {
      segmentBuffer.push({
        tick: t,
        tickDone,
        inputs: tickInputs,
        summary: extractNumericSummary(snapObj),
        snapshot: snapObj,
      });

      if (cpMatcher.shouldCheck(tickDone, cpIdx)) {
        const replayHash = String(sim.state_hash_now());
        const clientHash = String(cpMatcher.clientCps[cpIdx]);
        if (replayHash !== clientHash) {
          mismatch = {
            firstMismatchIndex: cpIdx,
            tickRange: [prevCpTick, tickDone],
            clientCheckpointHash: clientHash,
            replayCheckpointHash: replayHash,
            lines: segmentBuffer.slice(),
          };
        }
        prevCpTick = tickDone;
        segmentBuffer = [];
        cpIdx++;
      }
    }

    if (done) {
      break;
    }
  }

  if (ticks >= MAX_TICKS) {
    throw new Error(`模拟超过最大 tick 上限 (${MAX_TICKS})`);
  }

  while (cursor < accepted.length) {
    sim.input_json(JSON.stringify(accepted[cursor]));
    cursor++;
  }
  for (const r of rejected) {
    if (r !== undefined && r !== null) {
      sim.input_json(JSON.stringify(r));
    }
  }

  const resultJson = String(sim.finish_json());
  const parsedResult = JSON.parse(resultJson);
  const hash = String(sim.night_hash_json(resultJson));
  const serverHash = night?.serverHash ?? null;
  const matchesServer = serverHash === null ? null : hash === serverHash;

  if (mode === "single") {
    return {
      lines: singleLines,
      summary: {
        hash,
        serverHash,
        matchesServer,
        net: typeof parsedResult.net === "number" ? parsedResult.net : null,
        ticks,
        configInferred: Boolean(configInferred),
      },
    };
  }

  return {
    lines: mismatch ? mismatch.lines : [],
    summary: {
      firstMismatchIndex: mismatch ? mismatch.firstMismatchIndex : null,
      tickRange: mismatch ? mismatch.tickRange : null,
      clientCheckpointHash: mismatch ? mismatch.clientCheckpointHash : null,
      replayCheckpointHash: mismatch ? mismatch.replayCheckpointHash : null,
      hash,
      serverHash,
      matchesServer,
      checkpointsChecked: mismatch ? mismatch.firstMismatchIndex + 1 : cpIdx,
      configInferred: Boolean(configInferred),
    },
  };
}

function runCompareSide(spec, stateJson, ctxJson, seed, inputsJson) {
  const sim = loadSimModule(spec.simJsPath);
  applyConfig(sim, spec.cityConfigPath, spec.configPath, spec.hasInstallConfig, spec.configText ?? null);
  const resultJson = String(sim.run_night_json(stateJson, ctxJson, seed, inputsJson));
  const hash = String(sim.night_hash_json(resultJson));
  const parsed = JSON.parse(resultJson);
  const net = typeof parsed.net === "number" ? parsed.net : 0;
  const endStr = String(parsed.end ?? "").toLowerCase();
  const bankrupt = Boolean(parsed.state?.bankrupt || endStr === "bankrupt");
  return { hash, net, bankrupt };
}

function runCompareOne(payload) {
  const { a, b, night } = payload;
  const { stateJson, ctxJson, seed, inputLog } = extractSnapshotParts(night);
  const inputsJson = JSON.stringify(inputLog);

  const resA = runCompareSide(a, stateJson, ctxJson, seed, inputsJson);
  const resB = runCompareSide(b, stateJson, ctxJson, seed, inputsJson);

  return {
    nightId: night?.id ?? null,
    playerId: night?.playerId ?? null,
    hashA: resA.hash,
    hashB: resB.hash,
    hashDiff: resA.hash !== resB.hash,
    netA: resA.net,
    netB: resB.net,
    netDiff: resB.net - resA.net,
    bankruptA: resA.bankrupt,
    bankruptB: resB.bankrupt,
  };
}

if (!isMainThread && parentPort) {
  parentPort.on("message", (msg) => {
    const { reqId, op, payload } = msg;
    try {
      let result;
      if (op === "single" || op === "locate") {
        result = runSingleOrLocate({ ...payload, mode: op });
      } else if (op === "compareOne") {
        result = runCompareOne(payload);
      } else {
        throw new Error(`未知回放操作: ${op}`);
      }
      parentPort.postMessage({ reqId, ok: true, result });
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : String(err);
      parentPort.postMessage({ reqId, ok: false, error: errorMsg });
    }
  });
}
