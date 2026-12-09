#!/usr/bin/env node
// 小游戏用的 mvp wasm 的确定性比对：和 scripts/check.sh 里「原生 sim_hash 与 WASM 逐条比对」同一套逻辑，
// 只是换成 apps/minigame/dist/ 里真正要发布的那份 wasm（.wasm.br 解压后）、改写过的 CommonJS 胶水，
// 并强制走 TextCodec 补丁（模拟没有 TextEncoder / TextDecoder 的小游戏运行时）。
// 先要 `npm run build（在 apps/minigame 下）`。用法：node scripts/check-minigame.mjs [用例数，默认 20]
// 退出码：0 全部一致；1 有不一致；2 环境问题。
import { execFileSync, spawnSync } from "node:child_process";
import { createRequire } from "node:module";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { brotliDecompressSync } from "node:zlib";
import { installTextCodec } from "../textcodec.js";

const MINI = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = resolve(MINI, "..", "..");
const SERVER = join(ROOT, "server");
const DIST = join(MINI, "dist");
const CASES = Number(process.argv[2] ?? 20);
// dist 在 "type": "module" 的包里，.js 会被当成 ES 模块；小游戏里它们是 CommonJS，这里按 CommonJS 手动加载。
const loadCjs = (rel) => {
  const m = { exports: {} };
  new Function("module", "exports", "require", readFileSync(join(DIST, rel), "utf8"))(m, m.exports, createRequire(join(DIST, rel)));
  return m.exports;
};

for (const f of ["daijia/daijia.js", "daijia/daijia_bg.wasm.br"]) {
  if (!existsSync(join(DIST, f))) {
    console.error(`缺少 apps/minigame/dist/${f}：先运行 npm run build（在 apps/minigame 下）`);
    process.exit(2);
  }
}

// ---- 用例（规则照抄 proto/minigame-sim/build.mjs，固定主种子，可复现）----
// 3. 用例：生成规则照抄 scripts/determinism.mjs（固定主种子，可复现）
let s = 20261121 >>> 0;
const rand = () => {
  s = (s + 0x6d2b79f5) >>> 0;
  let t = Math.imul(s ^ (s >>> 15), 1 | s);
  t = ((t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t) >>> 0;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const ri = (n) => Math.floor(rand() * n);
const pick = (xs) => xs[ri(xs.length)];
const makeState = () => {
  // 历史线 D10：新字段没有 serde default。这个 fixture 在 wasm 实例化之前就要喂给原生 sim_hash，
  // 所以这里把「无 default 的新字段」显式写全（date/reviews/jumpReport/negativeDays/chapterStart/restarts；
  // M2 加了 contracts/contractBanned/ownApp/forkDone 和司机的 screened；
  // M3 T18 加了保险六个字段 insPlan/insStrikes/insClaimsMonth/insPremiumMonth/insBadMonths/insDropped；
  // T19 的合同加 subsidyBalance/subsidyTopupTotal/advanceOwed/pendingDelist/delistDeadline）。
  // 以后再加无 default 的字段，这里要同步补——漏了会被 sim_hash 大声拒绝。
  const drivers = Array.from({ length: 1 + ri(8) }, (_, i) => ({ id: i + 1, name: `司机${i + 1}`, ebike: rand() < 0.3, screened: false }));
  const offer = rand() < 0.3 ? ["brand", "speed", "rest"].slice(0, 1 + ri(3)) : null;
  const buffs = {};
  if (rand() < 0.5) buffs[pick(["brand", "speed", "rest"])] = 1 + ri(3);
  const day = 1 + ri(30);
  return {
    day, date: day, cash: ri(6000) - 1000, earned: ri(20000), rating: 30 + ri(20),
    drivers, up: { heat: rand() < 0.3, station: rand() < 0.3, manager: rand() < 0.3 },
    buffs, msIdx: ri(3), buffOffer: offer, buffFree: rand() < 0.2, ch: ri(4),
    bankrupt: rand() < 0.05,
    focus: rand() < 0.4 ? [ri(12), ri(12)].slice(0, 1 + ri(2)) : [],
    reviews: [], jumpReport: null, negativeDays: 0, chapterStart: null, restarts: 0,
    contracts: [], contractBanned: [], ownApp: false, forkDone: 0,
    // 合同的新字段在 contracts 数组为空时用不到（T19 万象：补贴账户/先赔/下线）
    insPlan: "per_order", insStrikes: {}, insClaimsMonth: 0, insPremiumMonth: 0, insBadMonths: 0, insDropped: false,
  };
};
const makeCmd = () => pick([
  () => ({ type: "hire" }),
  () => ({ type: "buyUpgrade", key: pick(["ebike", "heat", "station", "manager", "bogus"]) }),
  () => ({ type: "recommendEbike", force: rand() < 0.3 }),
  () => ({ type: "pickBuff", i: ri(4) }),
])();
const makeInput = () => {
  const tick = ri(60);
  const driver = 1 + ri(10);
  return pick([
    () => ({ type: "rest", tick, driver }),
    () => ({ type: "decide", tick, choice: ri(3) }),
    () => ({ type: "callZone", tick, lot: ri(41) }),
  ])();
};
const cases = Array.from({ length: CASES }, () => ({
  state: makeState(),
  cmds: Array.from({ length: ri(4) }, makeCmd),
  ctx: { ownedSlots: Array.from({ length: 8 }, (_, i) => i).filter(() => rand() < 0.4), fareBonusPct: ri(31) },
  seed: Math.floor(rand() * 4294967296) >>> 0,
  inputs: Array.from({ length: ri(60) }, makeInput),
}));


// ---- 预期结果来自原生 sim_hash（和服务器同一份 Rust 代码，不经过 wasm）----
const run = (cmd, args, opts = {}) => {
  const r = spawnSync(cmd, args, { cwd: SERVER, stdio: "inherit", ...opts });
  if (r.status !== 0) {
    console.error(`命令失败：${cmd} ${args.join(" ")}`);
    process.exit(2);
  }
};
run("cargo", ["build", "--release", "-p", "daijia", "--bin", "sim_hash"]);
const simHash = join(SERVER, "target", "release", "sim_hash");

const expected = execFileSync(simHash, [], { input: cases.map((c) => JSON.stringify(c)).join("\n") + "\n", encoding: "utf8" })
  .split("\n").filter((l) => l.length > 0);
const configHash = execFileSync(simHash, ["--config-hash"], { encoding: "utf8" }).trim();
if (expected.length !== CASES) throw new Error(`sim_hash 只返回了 ${expected.length} 行`);
const fixture = { configHash, cases: cases.map((c, i) => ({ ...c, expected: expected[i] })) };

// 比对核心（照搬 proto/minigame-sim/game/runner.js）：
// 对每组用例，用 wasm 版 sim 算出「命令结果|状态哈希|夜晚哈希」，和原生 sim_hash 的结果逐字比对；
// 再用逐 tick 接口（new_night/tick/input/finish）重跑一遍，夜晚哈希必须和一次跑完相同。
// 这两项和 scripts/determinism.mjs 完全一致，只是换了运行环境。

function now() {
  return typeof performance !== "undefined" && performance.now ? performance.now() : Date.now();
}

function oneShot(sim, c) {
  let state = JSON.stringify(c.state);
  const outcomes = [];
  for (const cmd of c.cmds) {
    const out = JSON.parse(sim.apply_command_json(state, JSON.stringify(cmd)));
    if (out.state !== undefined) {
      state = JSON.stringify(out.state);
      outcomes.push("ok");
    } else outcomes.push(out.error);
  }
  const stateHash = sim.state_hash_json(state);
  const result = sim.run_night_json(state, JSON.stringify(c.ctx), c.seed, JSON.stringify(c.inputs));
  return outcomes.join(",") + "|" + stateHash + "|" + sim.night_hash_json(result);
}

function stepped(sim, c) {
  let state = JSON.stringify(c.state);
  for (const cmd of c.cmds) {
    const out = JSON.parse(sim.apply_command_json(state, JSON.stringify(cmd)));
    if (out.state !== undefined) state = JSON.stringify(out.state);
  }
  const accepted = [];
  const rejected = [];
  let lastTick = 0;
  for (const inp of c.inputs) {
    if (inp.tick < lastTick || inp.tick >= 2880) rejected.push(inp);
    else {
      lastTick = inp.tick;
      accepted.push(inp);
    }
  }
  sim.new_night(state, JSON.stringify(c.ctx), c.seed);
  let cursor = 0;
  for (let t = 0; t < 2880; t++) {
    sim.tick();
    while (cursor < accepted.length && accepted[cursor].tick === t) {
      sim.input_json(JSON.stringify(accepted[cursor]));
      cursor++;
    }
  }
  for (const r of rejected) sim.input_json(JSON.stringify(r));
  return sim.night_hash_json(sim.finish_json());
}

/** 装配置并跑完全部用例。sim 是已经初始化好的胶水模块。 */
function runCases(sim, fixture) {
  const r = { simVersion: sim.sim_version(), configHash: "", configOk: false, total: fixture.cases.length, pass: 0, steppedPass: 0, oneShotMs: 0, steppedMs: 0, firstMismatch: null };
  // 和小游戏运行时一样：用编译进 wasm 的两份默认配置（city.jsonc 含日历，games/daijia.jsonc）
  r.configHash = sim.install_default_config();
  r.configOk = r.configHash === fixture.configHash && sim.config_hash() === fixture.configHash;
  fixture.cases.forEach(function (c, i) {
    let t0 = now();
    const line = oneShot(sim, c);
    r.oneShotMs += now() - t0;
    if (line === c.expected) r.pass++;
    else if (!r.firstMismatch) r.firstMismatch = { i: i, expected: c.expected, got: line };
    t0 = now();
    const h = stepped(sim, c);
    r.steppedMs += now() - t0;
    if (h === line.split("|")[2]) r.steppedPass++;
  });
  r.oneShotMs = Math.round(r.oneShotMs);
  r.steppedMs = Math.round(r.steppedMs);
  r.ok = r.configOk && r.pass === r.total && r.steppedPass === r.total;
  return r;
}



// ---- 走小游戏会走的路径：TextCodec 补丁 → require 胶水 → 解压 .wasm.br 并实例化 → __initWithInstance ----
const codec = installTextCodec(globalThis, true);
const sim = loadCjs("daijia/daijia.js");
const bytes = brotliDecompressSync(readFileSync(join(DIST, "daijia", "daijia_bg.wasm.br")));
const { instance } = await WebAssembly.instantiate(bytes, sim.__wbg_get_imports());
sim.__initWithInstance(instance);
const r = runCases(sim, fixture);
console.log(
  `[mvp] ${r.ok ? "通过" : "不一致"} TextCodec=${codec} sim v${r.simVersion} 配置哈希${r.configOk ? "一致" : "不一致"} ` +
    `一次跑完 ${r.pass}/${r.total} 逐 tick ${r.steppedPass}/${r.total}（${r.oneShotMs}ms / ${r.steppedMs}ms）`,
);
if (r.firstMismatch) console.log(r.firstMismatch);
process.exit(r.ok ? 0 : 1);
