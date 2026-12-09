import { describe, expect, it } from "vitest";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import { DaySession } from "../../../games/daijia/web/core/day/session";
import { lowCashWarning } from "../../../games/daijia/web/core/day/purchase";
import { dayRoot, type DayActions, type DayUi } from "../../../games/daijia/web/screens/dayShell";
import type { Command, State } from "../../../games/daijia/web/core/api/gen";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import { hitTest, layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const tables = JSON.parse(wasm.tables_json()) as Tables;
const sim = { apply_command_json: wasm.apply_command_json };
const find = (n: UiNode, id: string): UiNode | undefined =>
  n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean);

function toManage(): State {
  let st = JSON.parse(wasm.new_state_json()) as State;
  for (let i = 0; i < 20; i++) {
    const s = new DaySession({ state: st, version: 1, tables, sim, send: async () => ({ ok: false, conflict: false, error: "x" }) }).screen.k;
    if (s === "manage") return { ...st, cash: 50_000 };
    const cmd = s === "chapterIntro" ? { type: "ackChapter" } : s === "card" ? { type: "pickCard", choice: 0 } : s === "buff" ? { type: "pickBuff", i: 0 } : { type: "reviewAck" };
    st = JSON.parse(wasm.apply_command_json(JSON.stringify(st), JSON.stringify(cmd))).state;
  }
  throw new Error("没推进到经营页");
}

describe("经营 / 采购：界面 → 命令 → 存档", () => {
  it("点价格方案、策略、开关、买装备、招人，本地存档变化，服务器重放后一致", async () => {
    const initial = toManage();
    let serverState = initial;
    const session = new DaySession({
      state: initial,
      version: 1,
      tables,
      sim,
      send: async (cmd, v) => {
        const out = JSON.parse(wasm.apply_command_json(JSON.stringify(serverState), JSON.stringify(cmd))) as { state?: State; error?: string };
        if (!out.state) return { ok: false, conflict: false, error: out.error ?? "x" };
        serverState = out.state;
        return { ok: true, version: v + 1, state: serverState };
      },
    });
    const ui: DayUi = { tab: 0, panelOpen: true, top: 0, cash: 0, toast: null, scrollY: () => 0, manageSub: 0, shopSub: 0, reportSub: -1, hire: { deposit: true, training: false }, confirm: null };
    const act: DayActions = {
      onPick() {}, onBuff() {}, onTab() {}, onNight() {}, onManageSub() {}, onShopSub() {}, onReportSub() {}, onRename() {}, onPrompt() {}, onHireOpt() {}, onConfirm() {},
      onCmd: (c: Command) => void session.apply(c),
      onBuy: (c, name, cost) => {
        expect(lowCashWarning(session.state, tables, name, cost)).toBeNull(); // 钱很多，不该弹确认
        session.apply(c);
      },
    };
    let applied = 0;
    const press = (id: string) => {
      const root = dayRoot(session, ui, act);
      layout(root, 0, 0, 375, 5000, m); // 够高，页面所有按钮都在可见区
      const n = find(root, id);
      expect(n, `找不到 ${id}`).toBeDefined();
      const hit = hitTest(root, n!.x! + 3, n!.y! + 3);
      expect(hit?.onTap, `${id} 点不到`).toBeDefined();
      hit!.onTap!();
      applied += 1;
    };

    // 价格方案
    ui.manageSub = 2;
    const other = (initial.farePlan ?? 1) === 0 ? 1 : 0;
    press(`plan-${other}`);
    expect(session.state.farePlan).toBe(other);

    // 派单策略
    ui.manageSub = 1;
    const strat = tables.dispatch.strategies.find((s) => s.key !== (session.state.dispatchStrategy ?? "nearest"))!;
    press(`strat-${strat.key}`);
    expect(session.state.dispatchStrategy).toBe(strat.key);

    // 运营手段开关
    ui.manageSub = 0;
    const op = tables.ops.find((o) => !session.state.ops[o.key] && find(dayRoot(session, ui, act), `op-${o.key}-sw`))!;
    press(`op-${op.key}-sw`);
    expect(session.state.ops[op.key]).toBe(true);

    // 买装备（行车记录仪：第 1 阶段就开放；热区预测等要升阶段，界面上没有买按钮）
    ui.tab = 1;
    ui.shopSub = 1;
    const up = tables.ups.find((u) => find(dayRoot(session, ui, act), `up-${u.key}-buy`) && !(session.state.up as unknown as Record<string, boolean>)[u.key])!;
    press(`up-${up.key}-buy`);
    expect((session.state.up as unknown as Record<string, boolean>)[up.key]).toBe(true);

    // 招新手
    ui.shopSub = 2;
    const before = session.state.drivers.length;
    press("hire-novice");
    expect(session.state.drivers.length).toBe(before + 1);

    await session.flush();
    expect(session.state).toEqual(serverState);
    expect(session.version).toBe(1 + applied);
  });
});
