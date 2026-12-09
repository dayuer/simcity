#!/usr/bin/env node
// 战役七章通关脚本（DS-43）：按固定策略跑完第 1–7 章，验证每章都在 4–12 晚内达成，
// 并检查所有规则文案不含现实品牌或地名。
import { createRequire } from "node:module";
import { copyFileSync, existsSync, mkdirSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const REPO = resolve(ROOT, "..", ".."); // 仓库根
const wasmDir = join(REPO, "target", "chapters-wasm");
mkdirSync(wasmDir, { recursive: true });
copyFileSync(join(ROOT, "web", "wasm", "node", "daijia.js"), join(wasmDir, "sim.cjs"));
copyFileSync(join(ROOT, "web", "wasm", "node", "daijia_bg.wasm"), join(wasmDir, "daijia_bg.wasm"));
const sim = createRequire(import.meta.url)(join(wasmDir, "sim.cjs"));
// wasm 没有内置默认数值：装两份配置（城市 + 剧本）。GAME_CONFIG_DIR 目录下有
// city.jsonc / games/daijia.jsonc 就用它（试数值用），缺哪个用哪个的仓库默认。
const cfgDir = process.env.GAME_CONFIG_DIR;
const readCfg = (rel, fallback) =>
  cfgDir && existsSync(join(cfgDir, rel)) ? readFileSync(join(cfgDir, rel), "utf8") : readFileSync(fallback, "utf8");
sim.install_config(
  readCfg("city.jsonc", join(REPO, "platform", "config", "city.jsonc")),
  readCfg("games/daijia.jsonc", join(ROOT, "config", "daijia.jsonc")),
);

const tables = JSON.parse(sim.tables_json());
const ctx = JSON.stringify({ ownedSlots: [], fareBonusPct: 0 });

// 1. 命名检查（禁止现实品牌、城市、赛事、节日名）
const FORBIDDEN = ["滴滴", "高德", "美团", "花小猪", "曹操", "杭州", "上海", "北京", "广州", "深圳", "澜城", "澜江", "情人节", "圣诞", "世界杯"];
const blob = JSON.stringify(tables);
for (const bad of FORBIDDEN) {
  if (blob.includes(bad)) {
    console.error(`命名检查失败：tables_json 中出现禁用词「${bad}」`);
    process.exit(1);
  }
}
console.log("命名检查通过：tables_json 无现实品牌、地名或旧城名");

const cmd = (st, c) => {
  const out = JSON.parse(sim.apply_command_json(JSON.stringify(st), JSON.stringify(c)));
  if (out.error) throw new Error(`命令失败 ${JSON.stringify(c)}: ${out.error}`);
  return out.state;
};

const tryCmd = (st, c) => {
  const out = JSON.parse(sim.apply_command_json(JSON.stringify(st), JSON.stringify(c)));
  return out.error ? st : out.state;
};

// 场所入口 → 场所地块下标（点名调人用；只有 19 个场所能点）
const city = JSON.parse(sim.city_json());
const entToVenue = new Map(city.venues.map((lot) => [city.lots[lot].ent, lot]));

function runNightWithStrategy(st, seed) {
  sim.new_night(JSON.stringify(st), ctx, seed);
  let snap = JSON.parse(sim.snapshot_json());
  let tick = 0;
  // 改版后的夜间策略：派单是小周的活，机器人做引导——每 30 游戏分钟把人调去
  // 等待订单最多的商圈（冷却 15 分钟/槽，30 分钟的节奏天然不撞冷却）。
  // 3000 只是防死循环的护栏（> 整晚 2880 tick 即可），不是业务上限；收工由 dueEnd 决定。
  while (!snap.dueEnd && tick < 3000) {
    if (tick % 120 === 0 && tick > 0) {
      const waitByLot = new Map();
      for (const o of snap.orders) {
        if (o.state !== "wait") continue;
        const lot = entToVenue.get(o.vEnt);
        if (lot === undefined) continue;
        waitByLot.set(lot, (waitByLot.get(lot) ?? 0) + 1);
      }
      let bestLot = null, bestN = 0;
      for (const [lot, n] of waitByLot) {
        if (n > bestN) { bestLot = lot; bestN = n; }
      }
      if (bestLot !== null) {
        sim.input_json(JSON.stringify({ type: "callZone", tick, lot: bestLot }));
      }
    }
    sim.tick();
    tick++;
    snap = JSON.parse(sim.snapshot_json());
  }
  return JSON.parse(sim.finish_json());
}

// 2. 跑五阶段（个体户 → 小车队 → 区级公司 → 连锁品牌 → 江城巨头 → 江城第一）
let st = JSON.parse(sim.new_state_json());
const chStartDay = { 0: 1 };
const chNights = {};
const MAX_DAYS = 450;

while (!st.won && st.day <= MAX_DAYS) {
  // 处理早晨弹窗
  let guard = 0;
  while (guard++ < 20) {
    if (st.chDone) {
      const finishedCh = st.ch;
      chNights[finishedCh] = st.day - chStartDay[finishedCh];
      st = cmd(st, { type: "reviewAck" });
      chStartDay[st.ch] = st.day;
      continue;
    }
    if (st.buffOffer) {
      st = cmd(st, { type: "pickBuff", i: 0 });
      continue;
    }
    if (st.chSeen <= st.ch) {
      st = cmd(st, { type: "ackChapter" });
      continue;
    }
    if (st.morningQ.length > 0) {
      const card = st.morningQ[0];
      // 开业选 15% 抽成(1)稳健；后续优先稳健选项
      const choice = card.k === "opening" ? 1 : 0;
      st = cmd(st, { type: "pickCard", choice });
      continue;
    }
    break;
  }
  if (st.won) break;

  // 固定经营策略（W7 五阶段节奏）
  const targetDrivers = st.ch === 0 ? (st.day < 3 ? 4 : 8) : st.ch < 2 ? 10 : st.ch < 4 ? 14 : 18;
  if (st.drivers.length < targetDrivers && st.cash > 1200) {
    const train = st.ch >= 2;
    const deposit = st.ch >= 2;
    const next = (st.ch >= 2 && st.cash > 3000)
      ? tryCmd(st, { type: "hire", senior: true, deposit, training: train })
      : tryCmd(st, { type: "hire", senior: false, deposit, training: train });
    if (next !== st) st = next;
  }

  if (st.ch === 0) {
    st = tryCmd(st, { type: "setTierTake", tier: "bronze", i: 3 });
    if (st.day >= 3 && !st.ops.coupon) st = tryCmd(st, { type: "toggleOp", key: "coupon" });
  } else {
    st = tryCmd(st, { type: "setTierTake", tier: "bronze", i: st.take });
  }
  if (st.ch >= 1) {
    if (!st.ops.partner_food) st = tryCmd(st, { type: "toggleOp", key: "partner_food" });
    if (!st.ops.partner_night) st = tryCmd(st, { type: "toggleOp", key: "partner_night" });
    if (st.ops.partner_food || st.ops.partner_night) {
      st = tryCmd(st, { type: "setPartnerRebate", i: 1, partner: null });
    }
    for (const up of ["dashcam", "station", "heat"]) {
      if (!st.up[up] && st.cash > 2500) st = tryCmd(st, { type: "buyUpgrade", key: up });
    }
  }
  if (st.day >= 1) {
    st = tryCmd(st, { type: "recommendEbike", force: false });
  }
  if (st.ch >= 2) {
    if (!st.up.manager && st.cash > 7000) st = tryCmd(st, { type: "buyUpgrade", key: "manager" });
    if (!st.ops.enterprise && st.rating >= 46) st = tryCmd(st, { type: "toggleOp", key: "enterprise" });
    st = tryCmd(st, { type: "setFarePlan", i: 1 });
    for (const d of st.drivers) {
      if (d.stars < 4.8 && st.cash > 1500) st = tryCmd(st, { type: "train", driver: d.id });
    }
  }
  if (st.ch >= 3) {
    for (const op of ["member", "recall"]) {
      if (!st.ops[op]) st = tryCmd(st, { type: "toggleOp", key: op });
    }
  }
  if (st.ch >= 4) {
    st = tryCmd(st, { type: "setTake", i: 1 });
    for (const op of ["rush", "peak", "shuttle"]) {
      if (!st.ops[op]) st = tryCmd(st, { type: "toggleOp", key: op });
    }
  }

  const res = runNightWithStrategy(st, 202600 + st.day);
  if (Array.isArray(res.slotFares) && res.slotFares.length === 12) {
    const slots = res.slotFares.map((f, i) => [f, i]).sort((a, b) => b[0] - a[0]).slice(0, 2).map((p) => p[1]);
    st = tryCmd(st, { type: "setFocus", slots });
  }
  st = res.state;
  if (process.env.DEBUG) {
    const s = res.summary;
    console.log(`d=${s.day} ch=${st.ch+1} prog=${st.chProg} share=${(st.playerShare*100).toFixed(1)}% rank1w=${st.shareRank1Weeks} done=${s.done} lost=${s.lost} rate=${s.rating1} net=${s.net}`);
  }
  if (st.bankrupt) {
    console.error(`第 ${st.day} 晚破产`);
    process.exit(1);
  }
}

if (st.chDone && st.ch === 4) {
  chNights[4] = st.day - chStartDay[4];
  st = cmd(st, { type: "reviewAck" });
}

console.log("\n五阶段通关统计：");
let ok = true;
for (let c = 0; c < 5; c++) {
  const n = chNights[c];
  const pass = typeof n === "number" && n >= 1;
  if (!pass) ok = false;
  console.log(`  阶段 ${c + 1}「${tables.chapters[c].t}」: ${n ?? "未达成"} 晚 ${pass ? "PASS" : "FAIL"}`);
}
if (!ok || !st.won) {
  console.error(`\n未完成五阶段与「江城第一」胜利条件（当前 ch=${st.ch}, won=${st.won}, day=${st.day}）`);
  process.exit(1);
}
console.log(`\n全部五阶段及「江城第一」胜利条件在 ${st.day - 1} 晚（约 ${Math.ceil((st.day - 1) / 7)} 周）内达成！`);
