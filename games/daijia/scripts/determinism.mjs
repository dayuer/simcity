#!/usr/bin/env node
// 确定性检查：同一批随机用例分别交给原生 sim_hash 和 WASM 版本，逐条比对哈希。
// 用法：node scripts/determinism.mjs [用例数，默认 50]
// 退出码：0 全部一致；1 有不一致；2 环境缺失（例如没装 wasm-bindgen）。
import { execFileSync, spawnSync } from "node:child_process";
import { createRequire } from "node:module";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const REPO = resolve(ROOT, "..", ".."); // 仓库根
const SERVER = REPO; // cargo 要在仓库根下跑（.cargo/config.toml、rust-toolchain.toml）
const CASES = Number(process.argv[2] ?? 50);
const MASTER_SEED = 20261119;
const TICKS_RANGE = 60; // 超过 48 的 tick 也会生成，用来覆盖「越界操作」

const run = (cmd, args, opts = {}) => {
  const r = spawnSync(cmd, args, { cwd: SERVER, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"], ...opts });
  if (r.status !== 0) {
    console.error(`命令失败：${cmd} ${args.join(" ")}（退出码 ${r.status}）`);
    process.exit(2);
  }
  return r.stdout;
};

// 1. 工具检查
const wbg = process.env.WASM_BINDGEN ?? "wasm-bindgen";
if (spawnSync(wbg, ["--version"], { encoding: "utf8" }).status !== 0) {
  console.error("缺少 wasm-bindgen 命令行工具（需要版本 0.2.130）。安装：cargo install wasm-bindgen-cli --version 0.2.130 --locked");
  process.exit(2);
}

// 2. 构建原生 sim_hash 和 WASM
run("cargo", ["build", "--release", "-p", "daijia", "--bin", "sim_hash"], { stdio: "inherit" });
run("cargo", ["build", "--release", "--target", "wasm32-unknown-unknown", "-p", "daijia", "--lib"], { stdio: "inherit" });
const wasmOut = join(SERVER, "target", "determinism", "wasm");
mkdirSync(wasmOut, { recursive: true });
run(wbg, ["--target", "nodejs", "--out-dir", wasmOut, join(SERVER, "target", "wasm32-unknown-unknown", "release", "daijia.wasm")], { stdio: "inherit" });
const sim = createRequire(import.meta.url)(join(wasmOut, "daijia.js"));

// 2b. wasm 没有内置默认配置：把仓库里默认的两份配置装进去，并核对两端的合成配置哈希一致
const cityText = readFileSync(join(REPO, "platform", "config", "city.jsonc"), "utf8");
const gameText = readFileSync(join(ROOT, "config", "daijia.jsonc"), "utf8");
const wasmConfigHash = sim.install_config(cityText, gameText);
const nativeConfigHash = execFileSync(join(SERVER, "target", "release", "sim_hash"), ["--config-hash"], { encoding: "utf8" }).trim();
if (wasmConfigHash !== nativeConfigHash || sim.config_hash() !== nativeConfigHash) {
  console.error(`配置哈希不一致：native=${nativeConfigHash} wasm=${wasmConfigHash}`);
  process.exit(1);
}
console.log(`配置哈希一致：${nativeConfigHash}`);

// 3. 生成用例（固定主种子，可复现）
let s = MASTER_SEED >>> 0;
const rand = () => {
  s = (s + 0x6d2b79f5) >>> 0;
  let t = Math.imul(s ^ (s >>> 15), 1 | s);
  t = ((t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t) >>> 0;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const ri = (n) => Math.floor(rand() * n);
const pick = (xs) => xs[ri(xs.length)];

const makeState = () => {
  // 历史线 D10：新字段没有 serde default，手写旧版最小状态会被反序列化拒绝。
  // 所以从 wasm 的新开局（当前完整字段集）出发，只随机覆盖测试关心的字段。
  const base = JSON.parse(sim.new_state_json());
  const drivers = Array.from({ length: 1 + ri(8) }, (_, i) => ({
    ...base.drivers[0],
    id: i + 1,
    name: `司机${i + 1}`,
    ebike: rand() < 0.3,
  }));
  const offer = rand() < 0.3 ? ["brand", "speed", "rest"].slice(0, 1 + ri(3)) : null;
  const buffs = {};
  if (rand() < 0.5) buffs[pick(["brand", "speed", "rest"])] = 1 + ri(3);
  const day = 1 + ri(30);
  return {
    ...base,
    day,
    date: base.date + day - 1, // 开局是 day=1；day 和 date 同步推（跳年前一一对应）
    cash: ri(6000) - 1000, earned: ri(20000), rating: 30 + ri(20),
    drivers, up: { heat: rand() < 0.3, station: rand() < 0.3, manager: rand() < 0.3 },
    buffs, msIdx: ri(3), buffOffer: offer, buffFree: rand() < 0.2, ch: ri(4),
    bankrupt: rand() < 0.05,
    focus: rand() < 0.4 ? [ri(12), ri(12)].slice(0, 1 + ri(2)) : [],
  };
};
const makeCmd = () => pick([
  () => ({ type: "hire" }),
  () => ({ type: "buyUpgrade", key: pick(["ebike", "heat", "station", "manager", "bogus"]) }),
  () => ({ type: "recommendEbike", force: rand() < 0.3 }),
  () => ({ type: "pickBuff", i: ri(4) }),
])();
// 自动派单改版后夜里是休息、拍板和点名调人（assign/setAuto 已删，提交会 400）。
// callZone 的 lot 故意给到 0..40：非场所下标会返回 false 计入 ignored，两种都要覆盖。
const makeInput = () => {
  const tick = ri(TICKS_RANGE);
  const driver = 1 + ri(10);
  return pick([
    () => ({ type: "rest", tick, driver }),
    () => ({ type: "decide", tick, choice: ri(3) }),
    () => ({ type: "callZone", tick, lot: ri(41) }),
  ])();
};
const makeCase = () => ({
  state: makeState(),
  cmds: Array.from({ length: ri(4) }, makeCmd),
  ctx: { ownedSlots: Array.from({ length: 8 }, (_, i) => i).filter(() => rand() < 0.4), fareBonusPct: ri(31) },
  seed: Math.floor(rand() * 4294967296) >>> 0,
  inputs: Array.from({ length: ri(60) }, makeInput), // 不排序：乱序操作也要覆盖
});
const cases = Array.from({ length: CASES }, makeCase);

// 4. WASM 侧：与 sim_hash 的 run_case 逻辑一致
const wasmLine = (c) => {
  let state = JSON.stringify(c.state);
  const outcomes = [];
  for (const cmd of c.cmds) {
    const out = JSON.parse(sim.apply_command_json(state, JSON.stringify(cmd)));
    if (out.state !== undefined) { state = JSON.stringify(out.state); outcomes.push("ok"); }
    else outcomes.push(out.error);
  }
  const stateHash = sim.state_hash_json(state);
  const result = sim.run_night_json(state, JSON.stringify(c.ctx), c.seed, JSON.stringify(c.inputs));
  return `${outcomes.join(",")}|${stateHash}|${sim.night_hash_json(result)}`;
};

// 4b. 逐 tick 模式（DS-40）：同一操作日志用 new_night/tick/input/finish 跑完，
// 与一次 run_night 的结果必须相同（喂法见 crates/daijia/src/stepper.rs 的 replay）
const steppedLine = (c) => {
  let state = JSON.stringify(c.state);
  for (const cmd of c.cmds) {
    const out = JSON.parse(sim.apply_command_json(state, JSON.stringify(cmd)));
    if (out.state !== undefined) state = JSON.stringify(out.state);
  }
  // 和 run_night 相同的预过滤：按列表顺序，乱序/越界的最后喂（被拒、计入 ignored）
  const NIGHT_TICKS = sim.night_ticks();
  const accepted = [], rejected = [];
  let lastTick = 0;
  for (const inp of c.inputs) {
    if (inp.tick < lastTick || inp.tick >= NIGHT_TICKS) rejected.push(inp);
    else { lastTick = inp.tick; accepted.push(inp); }
  }
  sim.new_night(state, JSON.stringify(c.ctx), c.seed);
  let cursor = 0;
  for (let t = 0; t < NIGHT_TICKS; t++) {
    sim.tick();
    while (cursor < accepted.length && accepted[cursor].tick === t) {
      sim.input_json(JSON.stringify(accepted[cursor]));
      cursor++;
    }
  }
  for (const r of rejected) sim.input_json(JSON.stringify(r));
  const result = sim.finish_json();
  return sim.night_hash_json(result);
};

// 5. 原生侧：一次性把全部用例交给 sim_hash
const native = join(SERVER, "target", "release", "sim_hash");
const input = cases.map((c) => JSON.stringify(c)).join("\n") + "\n";
const nativeLines = execFileSync(native, [], { input, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 })
  .split("\n").filter((l) => l.length > 0);

// 6. 比对
let same = 0;
let steppedSame = 0;
const mismatches = [];
const steppedMismatches = [];
cases.forEach((c, i) => {
  const w = wasmLine(c);
  const n = nativeLines[i];
  if (n === w) same++;
  else mismatches.push({ i, native: n, wasm: w });
  // 逐 tick 跑完与一次跑完比哈希（DS-40）
  const steppedHash = steppedLine(c);
  const oneShotHash = w.split("|")[2];
  if (steppedHash === oneShotHash) steppedSame++;
  else steppedMismatches.push({ i, steppedHash, oneShotHash });
});
console.log(`sim_version=${sim.sim_version()} 用例 ${CASES} 组，主种子 ${MASTER_SEED}`);
for (const m of mismatches.slice(0, 5)) {
  console.log(`不一致 #${m.i}\n  native: ${m.native}\n  wasm:   ${m.wasm}`);
}
for (const m of steppedMismatches.slice(0, 5)) {
  console.log(`逐 tick 不一致 #${m.i}\n  stepped: ${m.steppedHash}\n  一次跑完: ${m.oneShotHash}`);
}
console.log(`${same}/${CASES} 哈希一致；逐 tick 与一次跑完 ${steppedSame}/${CASES} 一致`);
process.exit(same === CASES && steppedSame === CASES && nativeLines.length === CASES ? 0 : 1);
