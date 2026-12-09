#!/usr/bin/env node
// 生成「改版玩法的一晚」的操作日志（rw-spec §3/§5），供 curl-walkthrough.sh 提交：
// 每 30 游戏分钟点名一个有等待订单的商圈（callZone，引导热区）；
// 拍板事件挂起的那一 tick 提交 decide（choice 0，处理客诉走第一项）。
// 输入（标准输入）：/api/daijia/run/start 的响应 JSON；输出：Input 数组的 JSON 文本。
// 本地 sim 与服务器跑同一段代码，这份日志在两边都真实生效（applied > 0）。
import { createRequire } from "node:module";
import { existsSync, readFileSync } from "node:fs";
import { join, resolve, dirname } from "node:path";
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

const start = JSON.parse(readFileSync(0, "utf8"));
const city = JSON.parse(sim.city_json());
const entToVenue = new Map(city.venues.map((lot) => [city.lots[lot].ent, lot]));

// 整晚 tick 数从 sim 模块读（night::TICKS 的 wasm 导出），不写死数字。
const nightTicks = sim.night_ticks();

sim.new_night(JSON.stringify(start.start), JSON.stringify(start.ctx), Number(start.seed) >>> 0);

const inputs = [];
let decided = 0;
let snap = JSON.parse(sim.snapshot_json());
for (let tick = 0; tick < nightTicks && !snap.dueEnd; tick++) {
  sim.tick();
  snap = JSON.parse(sim.snapshot_json());
  const t = snap.tick - 1; // 操作属于刚完成的那个 tick
  // 引导热区：每 30 游戏分钟（120 tick）点名一个商圈——优先等单最多的，
  // 没有等单就点当前订单最多的（需求所在），保证日志里有真实生效的 callZone。
  if (t > 0 && t % 120 === 0) {
    const pick = (states) => {
      const byLot = new Map();
      for (const o of snap.orders) {
        if (!states.includes(o.state)) continue;
        const lot = entToVenue.get(o.vEnt);
        if (lot !== undefined) byLot.set(lot, (byLot.get(lot) ?? 0) + 1);
      }
      let best = null, bestN = 0;
      for (const [lot, n] of byLot) {
        if (n > bestN) { best = lot; bestN = n; }
      }
      return best;
    };
    const best = pick(["wait"]) ?? pick(["wait", "pick", "ride"]) ?? city.venues[5];
    const inp = { type: "callZone", tick: t, lot: best };
    inputs.push(inp);
    sim.input_json(JSON.stringify(inp));
  }
  // 处理客诉：拍板挂起的那一 tick 拍第一项
  if (snap.dec !== null && decided < 2) {
    const inp = { type: "decide", tick: t, choice: 0 };
    inputs.push(inp);
    sim.input_json(JSON.stringify(inp));
    decided++;
  }
}
process.stdout.write(JSON.stringify(inputs) + "\n");
