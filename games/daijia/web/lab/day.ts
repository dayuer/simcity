// 白天界面预览：真 wasm + DaySession（命令只在本地生效，不连服务器）+ 画布界面，画在浏览器原生 Canvas2D 上。
// 参数：?tab=0|1|2 &sub=子页签 &cash=现金 &ch=阶段(0 基) &scale=渲染比例
import "../../../../platform/web/src/platform/register-web";
import cityText from "../../../../platform/config/city.jsonc?raw";
import cfgText from "../../config/daijia.jsonc?raw";
import { DaySession } from "../core/day/session";
import { lowCashWarning } from "../core/day/purchase";
import type { Command, State } from "../core/api/gen";
import type { Tables } from "../core/day/tables";
import { dayRoot, type DayUi } from "../screens/dayShell";
import { settleRoot } from "../screens/settle";
import { settleView } from "../core/summary/settleView";
import { UiStage } from "../../../../platform/web/src/ui/stage";
import { canvasRasterizer } from "../../../../platform/web/src/ui/text";
import { NumberTween } from "../../../../platform/web/src/ui/tween";

const q = new URLSearchParams(location.search);
const W = 375;
const H = 812;
const scale = Number(q.get("scale") ?? 2);

async function main() {
  const wasm = await import("../wasm/web/daijia.js");
  await wasm.default();
  wasm.install_config(cityText, cfgText);
  const tables = JSON.parse(wasm.tables_json()) as Tables;
  const sim = { apply_command_json: wasm.apply_command_json };

  // 推进到经营页（晨报卡一张张点掉）
  const toManage = (from: State): State => {
    let cur = from;
    for (let i = 0; i < 20; i++) {
      const probe = new DaySession({ state: cur, version: 1, tables, sim, send: async () => ({ ok: false, conflict: false, error: "x" }) });
      const k = probe.screen.k;
      if (k === "manage") break;
      const cmd: Command = k === "chapterIntro" ? { type: "ackChapter" } : k === "card" ? { type: "pickCard", choice: 0 } : k === "buff" ? { type: "pickBuff", i: 0 } : { type: "reviewAck" };
      cur = JSON.parse(wasm.apply_command_json(JSON.stringify(cur), JSON.stringify(cmd))).state;
    }
    return cur;
  };
  let st = toManage(JSON.parse(wasm.new_state_json()) as State);
  // ?nights=N：先真跑 N 晚（账本、战报页要有数据才好看）
  for (let i = 0; i < Number(q.get("nights") ?? 0); i++) {
    st = JSON.parse(wasm.run_night_json(JSON.stringify(st), JSON.stringify({ ownedSlots: [], fareBonusPct: 0 }), 20261124 + i, "[]")).state as State;
  }
  st = toManage(st);
  const ch = Number(q.get("ch") ?? st.ch);
  st = { ...st, cash: Number(q.get("cash") ?? 12800), ch, chSeen: Math.max(st.chSeen, ch + 1) };
  if (q.get("morning") === "1") st = JSON.parse(wasm.new_state_json());

  const session = new DaySession({ state: st, version: 1, tables, sim, send: async (_c, v) => ({ ok: true, version: v + 1, state: session.state }) });

  const cv = document.getElementById("cv") as HTMLCanvasElement;
  cv.width = W * scale;
  cv.height = H * scale;
  cv.style.width = `${W}px`;
  cv.style.height = `${H}px`;
  const ctx = cv.getContext("2d")!;
  const stage = new UiStage({
    ctx: ctx as never,
    rasterizer: canvasRasterizer(() => document.createElement("canvas"), scale),
    w: W,
    h: H,
    scale,
    begin: () => ctx.clearRect(0, 0, cv.width, cv.height),
    end: () => {},
  });

  let tab = Number(q.get("tab") ?? 0);
  let panelOpen = q.has("tab") || q.has("sub");
  let manageSub = tab === 0 ? Number(q.get("sub") ?? -1) : -1;
  let shopSub = tab === 1 ? Number(q.get("sub") ?? -1) : -1;
  let reportSub = tab === 2 ? Number(q.get("sub") ?? -1) : -1;
  const hire = { deposit: true, training: false };
  let confirm: { title: string; body: string; yes: () => void } | null = null;
  let toastText: string | null = null;
  const cash = new NumberTween(session.state.cash);
  const run = (cmd: Command) => {
    const r = session.apply(cmd);
    if (!r.ok) {
      toastText = r.error;
      setTimeout(() => ((toastText = null), render()), 1800);
      render();
    }
  };
  const ask = (cmd: Command, name: string, cost: number) => {
    const warn = lowCashWarning(session.state, tables, name, cost);
    if (!warn) return run(cmd);
    confirm = { title: "钱可能不够", body: warn, yes: () => run(cmd) };
    render();
  };
  let lastKey = "";
  const render = () => {
    // ?settle=1：用真实的一晚结算数据预览收工结算页
    if (q.get("settle") === "1") {
      const night = JSON.parse(wasm.run_night_json(JSON.stringify(st), JSON.stringify({ ownedSlots: [], fareBonusPct: 0 }), 20261124, "[]"));
      const v = settleView(night.summary, "周一 · 春·雾", { insurance: tables.insurance });
      stage.setRoot(settleRoot(v, { top: 44, bottom: 20, scrollY: (id) => stage.scrollY(id) }, { onContinue: () => {} }));
      return;
    }
    const key = `${session.screen.k}:${session.state.day}:${session.state.morningQ.length}:${tab}:${manageSub}:${shopSub}`;
    if (key !== lastKey) {
      lastKey = key;
      stage.resetScroll("morning-scroll");
      stage.resetScroll("page-scroll");
    }
    cash.to(session.state.cash, performance.now());
    const ui: DayUi = { tab, panelOpen, top: 44, cash: cash.value, company: "夜猫代驾", toast: toastText, scrollY: (id) => stage.scrollY(id), manageSub, shopSub, reportSub, hire, confirm: confirm ? { title: confirm.title, body: confirm.body } : null };
    stage.setRoot(
      dayRoot(session, ui, {
        onPick: (i) => {
          const k = session.screen.k;
          run(k === "chapterIntro" ? { type: "ackChapter" } : k === "review" ? { type: "reviewAck" } : k === "jump" ? { type: "ackJump" } : { type: "pickCard", choice: i });
        },
        onBuff: (i) => run({ type: "pickBuff", i }),
        onTab: (i) => ((tab = i), render()),
        onOpenPanel: () => ((panelOpen = true), render()),
        onClosePanel: () => ((panelOpen = false), (manageSub = shopSub = reportSub = -1), render()),
        onNight: () => alert("夜晚地图"),
        onManageSub: (i) => ((manageSub = i), render()),
        onShopSub: (i) => ((shopSub = i), render()),
        onReportSub: (i) => ((reportSub = i), render()),
        onRename: () => {},
        onPrompt: () => {},
        onHireOpt: (k) => ((hire[k] = !hire[k]), render()),
        onCmd: run,
        onBuy: ask,
        onConfirm: (yes) => {
          const c = confirm;
          confirm = null;
          if (yes) c?.yes();
          render();
        },
      }),
    );
  };
  session.onChange(render);
  render();
  let last = performance.now();
  const loop = () => {
    const now = performance.now();
    stage.tick(Math.min(100, now - last));
    last = now;
    if (cash.active) {
      cash.step(now);
      render();
    }
    stage.render();
    requestAnimationFrame(loop);
  };
  loop();
  cv.addEventListener("pointerdown", (e) => stage.down(e.offsetX, e.offsetY, performance.now()));
  cv.addEventListener("pointermove", (e) => stage.move(e.offsetX, e.offsetY, performance.now()));
  cv.addEventListener("pointerup", (e) => stage.up(e.offsetX, e.offsetY, performance.now()));
}
void main();
