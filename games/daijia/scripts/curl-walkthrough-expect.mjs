#!/usr/bin/env node
// 本地 sim（WASM）算一晚的期望结果，供 scripts/curl-walkthrough.sh 比对服务器。
// 输入（标准输入）：/api/daijia/run/start 的响应 JSON（取其中的 start、ctx、seed），可选 inputs（默认 []）。
// 输出：{"cash":…,"net":…,"hash":"…","checkpoints":[…]}。
//   hash 与服务器的 clientHash 同格式（state_hash，十六进制）；
//   checkpoints 是每隔 night.checkpoint_ticks 个 tick 采样一次的状态哈希序列
//   （与 server 侧 run_night_with_checkpoints、replay-worker 的逐 tick 回放同拍），
//   /api/daijia/run/finish 要求带这个字段（缺了返回 426）。
// 需要先构建：scripts/curl-walkthrough.sh 会自动构建 target/determinism/wasm/daijia.js。
import { createRequire } from "node:module";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const REPO = resolve(ROOT, "..", ".."); // 仓库根
const sim = createRequire(import.meta.url)(join(REPO, "target", "determinism", "wasm", "daijia.js"));
// wasm 没有内置默认数值：装两份配置（城市 + 剧本）。GAME_CONFIG_DIR 目录下有
// city.jsonc / games/daijia.jsonc 就用它（试数值用），缺哪个用哪个的仓库默认。
const cfgDir = process.env.GAME_CONFIG_DIR;
const readCfg = (rel, fallback) =>
  cfgDir && existsSync(join(cfgDir, rel)) ? readFileSync(join(cfgDir, rel), "utf8") : readFileSync(fallback, "utf8");
sim.install_config(
  readCfg("city.jsonc", join(REPO, "platform", "config", "city.jsonc")),
  readCfg("games/daijia.jsonc", join(ROOT, "config", "daijia.jsonc")),
);

const req = JSON.parse(readFileSync(0, "utf8"));
const inputs = [...(req.inputs ?? [])].sort((a, b) => a.tick - b.tick);
const nightTicks = sim.night_ticks();
const interval = JSON.parse(sim.rules_json()).checkpointTicks;

// 逐 tick 会话（与 replay-worker night_worker 同一条路）：
// 每 tick 先 tick()，再把落在该 tick 的操作喂进去，每逢采样间隔记一次 state_hash_now。
sim.new_night(JSON.stringify(req.start), JSON.stringify(req.ctx), Number(req.seed) >>> 0);
const checkpoints = [];
let cursor = 0;
for (let t = 0; t < nightTicks; t++) {
  const done = Boolean(sim.tick());
  while (cursor < inputs.length && inputs[cursor].tick === t) {
    sim.input_json(JSON.stringify(inputs[cursor]));
    cursor++;
  }
  if ((t + 1) % interval === 0) checkpoints.push(sim.state_hash_now());
  if (done) break;
}
const resultJson = String(sim.finish_json());
const res = JSON.parse(resultJson);
const hash = sim.state_hash_json(JSON.stringify(res.state));
process.stdout.write(
  JSON.stringify({ cash: res.state.cash, net: res.net, hash, checkpoints }) + "\n",
);
