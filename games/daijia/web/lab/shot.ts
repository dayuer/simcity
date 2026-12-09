// 截图台（开发用，不进正式构建）：把真实的面板 / HUD 用真实 wasm 摆出来的状态渲染一遍，
// 供 `?kind=` 逐块截图（DS-288 的验收图）。样式直接取 index.html 里的那份，不复制第二份 CSS。

import "../../../../platform/web/src/platform/register-web";
import type { State } from "../core/api/gen";
import { procureView } from "../day/procure";
import { renderOpsPanel, renderShopPanel } from "../hud/panels";
import { dashboardView, renderDashboardPanel } from "../hud/dashboard";
import { preNightHudView, renderPreNightHud } from "../hud/preNightHud";
import { SettleDom } from "../summary/settle";
import { settleView } from "../summary/settle";
import type { Tables } from "../core/day/tables";
// @ts-ignore vite 的 ?raw 导入
import defaultCityConfig from "../../../../platform/config/city.jsonc?raw";
import defaultGameConfig from "../../config/daijia.jsonc?raw";

type Sim = typeof import("../wasm/web/daijia.js");

function reviewOfLab(mod: Sim, st: State): import("../core/api/gen").Review {
  try {
    return JSON.parse(mod.review_json(JSON.stringify(st))) as import("../core/api/gen").Review;
  } catch {
    return { ch: st.ch, nights: st.stat.nights, goals: [], metrics: {} } as import("../core/api/gen").Review;
  }
}

function el(tag: string, cls: string, text = ""): HTMLElement {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  e.textContent = text;
  return e;
}

/** 把 index.html 的样式搬进这个页面，截图里跟正式页面一模一样。 */
async function copyAppStyles() {
  const html = await (await fetch("/index.html")).text();
  const css = html.match(/<style>([\s\S]*?)<\/style>/)?.[1];
  if (!css) throw new Error("index.html 里没找到 <style>");
  // 正式页面里面板自己滚；截图要一整张，就把限高和滚动关掉
  document.head.append(
    el("style", "", css + "\n.sheet,.hud-panel-body{max-height:none!important;overflow:visible!important;height:auto!important}"),
  );
}

/** 司管 2 人（管 16 人）/ 车队 19 人/ 客服 2 人 / 有 3 件积压 —— 都是真实 sim 命令摆出来的。 */
function staffedState(mod: Sim): State {
  const cmd = (st: State, c: unknown): State =>
    JSON.parse(mod.apply_command_json(JSON.stringify(st), JSON.stringify(c))).state as State;
  let st = JSON.parse(mod.new_state_json()) as State;
  st = { ...st, day: 30, ch: 4, cash: 260_000, users: 1_240, rating: 46, earned: 88_000 };
  st = cmd(st, { type: "buyUpgrade", key: "manager" });
  st = cmd(st, { type: "hireManager" });
  st = cmd(st, { type: "setCs", n: 2 });
  while (st.drivers.length < 19) st = cmd(st, { type: "hire", senior: false, deposit: false, training: false });
  // 近 7 晚事项量与还没办完的积压（截图用：3 件）
  st = {
    ...st,
    caseHistory: [4, 5, 6, 5, 7, 6, 8],
    cases: [
      { kind: "complaint", weight: 1, day: 30, driverId: null, claim: 0, sued: false, escalated: false },
      { kind: "incident", weight: 1, day: 30, driverId: 3, claim: 0, sued: false, escalated: false },
      { kind: "lightAccident", weight: 1, day: 30, driverId: 5, claim: 900, sued: false, escalated: false },
    ],
    stat: { ...st.stat, nights: 12, doneTotal: 1_480, marginSum: 9_600, laborSum: 6_240, systemSum: 5_328, companySum: 24_800, cashLast: st.cash, ratingLast: 4.6 },
  };
  return st;
}

let labState: State;

async function mount(kind: string, mod: Sim) {
  const root = document.getElementById("root")!;
  const tables = JSON.parse(mod.tables_json()) as Tables;
  const st = staffedState(mod);
  labState = st;
  root.replaceChildren();
  root.style.maxWidth = kind === "topbar" ? "900px" : "520px";

  if (kind === "shop") {
    // 车行「系统」页：热区预测 + 司管卡（超出覆盖标黄）+ 客服卡。
    // 按钮接的是真的 sim 命令，点一下数字就变（截图台也当交互验收用）。
    const apply = (c: unknown): State =>
      JSON.parse(mod.apply_command_json(JSON.stringify(labState), JSON.stringify(c))).state as State;
    const draw = () => {
      const sheet = document.createElement("div");
      renderShopPanel(sheet, procureView(labState, tables), labState, "sys", {
        onTab: () => {}, onBuyUpgrade: () => {}, onHire: () => {}, onHireSenior: () => {},
        onTrain: () => {}, onSetShift: () => {}, onSetNoRemote: () => {}, onClose: () => {},
        onOpenManagerPost: () => { labState = apply({ type: "buyUpgrade", key: "manager" }); draw(); },
        onHireManager: () => { labState = apply({ type: "hireManager" }); draw(); },
        onFireManager: () => { labState = apply({ type: "fireManager" }); draw(); },
        onSetCs: (n) => { labState = apply({ type: "setCs", n }); draw(); },
      });
      root.replaceChildren(sheet);
    };
    draw();
  } else if (kind === "topbar") {
    // 白天顶栏：公司徽章旁的客服积压红点
    const top = document.createElement("div");
    const mid = document.createElement("div");
    const bottom = document.createElement("div");
    const v = preNightHudView(st, tables, { companyName: "夜鹰代驾", charges: 6, unreadReportsCount: 0 });
    renderPreNightHud(top, mid, bottom, v, {
      onOpenCompany: () => {}, onOpenChapter: () => {}, onOpenShop: () => {},
      onOpenReports: () => {}, onStartNight: () => {}, onBatchNight: () => {}, onOpenStaff: () => {},
    });
    root.append(top);
  } else if (kind === "ops") {
    // 运营面板底部：今晚固定开销（含司管 / 客服工资）+ 系统服务费「约」
    const state: State = { ...st, orders30: Array.from({ length: 30 }, (_, i) => 130 + (i % 5) * 3) };
    const sheet = document.createElement("div");
    renderOpsPanel(sheet, state, tables, { onToggleOp: () => {}, onClose: () => {} });
    root.append(sheet);
  } else if (kind === "dashboard") {
    const sheet = document.createElement("div");
    const tabs = document.createElement("div");
    renderDashboardPanel(sheet, dashboardView(st, tables, reviewOfLab(mod!, st)), tabs);
    root.append(sheet);
  } else if (kind === "settle" || kind === "settle-late") {
    // 真跑夜晚：人工 2×120 + 2×100 = 440，系统费按当晚单数分档收。
    // settle-late：把档摆到「会招人的老板打到第 66 晚」的样子（人多、车队满），再真跑 30 晚，
    // 最后这晚就是长局第 96 晚的结算（近 30 晚窗口里都是真实单量，系统费走到企业档）。
    const late = kind === "settle-late";
    const q = new URLSearchParams(location.search);
    const nights = late ? 30 : Math.max(1, Number(q.get("nights") ?? 1));
    const topup = late ? 19 : Number(q.get("topup") ?? 0);
    const ctx = JSON.stringify({ ownedSlots: [], fareBonusPct: 0 });
    const start: State = late ? { ...st, day: 66, users: 9_000, cash: 200_000, rating: 47 } : st;
    let res = JSON.parse(mod.run_night_json(JSON.stringify(start), ctx, 777, JSON.stringify([])));
    const trace: unknown[] = [];
    for (let i = 1; i < nights; i++) {
      let s2 = res.state as State;
      if (topup > 0 && s2.drivers.length < topup) {
        let guard = 0;
        while (s2.drivers.length < topup && guard++ < 40) {
          s2 = JSON.parse(mod.apply_command_json(JSON.stringify(s2), JSON.stringify({ type: "hire", senior: false, deposit: false, training: false }))).state as State;
        }
      }
      res = JSON.parse(mod.run_night_json(JSON.stringify(s2), ctx, 777, JSON.stringify([])));
      trace.push({ day: res.state.day, drv: res.state.drivers.length, cash: res.state.cash, done: res.summary.done, labor: res.summary.laborCost, sys: res.summary.systemFee });
    }
    console.log("trace:", JSON.stringify(trace.filter((_, i) => i % 10 === 0)));
    console.log("trace-last:", JSON.stringify(trace[trace.length - 1]));
    const sheet = document.createElement("div");
    sheet.className = "sheet";
    const dom = new SettleDom(() => {});
    dom.render(sheet, settleView(res.summary, "春 · 晴", { insurance: tables.insurance }));
    root.append(sheet);
  } else {
    root.append(el("p", "", `未知的截图块：${kind}`));
  }
}

interface ShotWindow extends Window {
  __shot?: { kinds: string[]; mount: (kind: string) => Promise<void> };
}

void (async () => {
  await copyAppStyles();
  const mod = (await import("../wasm/web/daijia.js")) as unknown as Sim;
  await (mod as unknown as { default: () => Promise<void> }).default();
  mod.install_config(defaultCityConfig, defaultGameConfig);
  const kinds = ["shop", "topbar", "dashboard", "ops", "settle", "settle-late"];
  (globalThis as unknown as ShotWindow).__shot = {
    kinds,
    mount: (kind: string) => mount(kind, mod),
  };
  const want = new URLSearchParams(location.search).get("kind") ?? "shop";
  await mount(want, mod);
  document.documentElement.dataset.ready = "1";
})();
