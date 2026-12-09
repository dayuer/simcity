import { describe, expect, it } from "vitest";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import { DaySession } from "../../../games/daijia/web/core/day/session";
import { dayRoot, type DayUi } from "../../../games/daijia/web/screens/dayShell";
import type { Command, State } from "../../../games/daijia/web/core/api/gen";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import { hitTest, layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const tables = JSON.parse(wasm.tables_json()) as Tables;
const sim = { apply_command_json: wasm.apply_command_json };

function pickCmd(kind: string, i: number): Command {
  if (kind === "chapterIntro") return { type: "ackChapter" };
  if (kind === "review" || kind === "victory") return { type: "reviewAck" };
  return { type: "pickCard", choice: i };
}
function find(n: UiNode, id: string): UiNode | undefined {
  return n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean);
}

describe("白天流程：真 wasm + DaySession + 画布界面", () => {
  it("新档一路点按钮到经营页；每一屏都有可点的按钮；本地与服务器存档一致、版本号逐条递增", async () => {
    const initial = JSON.parse(wasm.new_state_json()) as State;
    // 假服务器：用同一个 wasm 重放命令
    let serverState = initial;
    const sent: Command[] = [];
    const session = new DaySession({
      state: initial,
      version: 1,
      tables,
      sim,
      send: async (cmd, v) => {
        sent.push(cmd);
        const out = JSON.parse(wasm.apply_command_json(JSON.stringify(serverState), JSON.stringify(cmd))) as { state?: State; error?: string };
        if (!out.state) return { ok: false, conflict: false, error: out.error ?? "x" };
        serverState = out.state;
        return { ok: true, version: v + 1, state: serverState };
      },
    });
    const ui: DayUi = { tab: 0, top: 40, cash: 0, toast: null, scrollY: () => 0, manageSub: 0, shopSub: 0, reportSub: -1, hire: { deposit: true, training: false }, confirm: null };
    const extra = { onManageSub() {}, onShopSub() {}, onReportSub() {}, onRename() {}, onPrompt() {}, onHireOpt() {}, onCmd() {}, onBuy() {}, onConfirm() {} };
    const kinds: string[] = [];

    for (let step = 0; step < 30 && session.screen.k !== "manage"; step++) {
      kinds.push(session.screen.k);
      const root = dayRoot(session, ui, {
        onPick: (i) => session.apply(pickCmd(session.screen.k, i)),
        onBuff: (i) => session.apply({ type: "pickBuff", i }),
        onTab() {},
        onNight() {},
        ...extra,
      });
      layout(root, 0, 0, 375, 667, m);
      // 这一屏必须有可点的主按钮：晨报/复盘/开场是 opt-0，BUFF 是 buff-0
      const target = find(root, "opt-0") ?? find(root, "buff-0");
      expect(target, `第 ${step} 屏（${session.screen.k}）没有可点的按钮`).toBeDefined();
      expect(target!.y! + target!.rh!).toBeLessThanOrEqual(667);
      const hit = hitTest(root, target!.x! + 4, target!.y! + 4);
      expect(hit?.onTap, "按钮点不到").toBeDefined();
      hit!.onTap!();
      await session.flush();
    }

    expect(session.screen.k).toBe("manage");
    expect(kinds[0]).toBe("chapterIntro");
    expect(sent.length).toBe(kinds.length);
    expect(session.version).toBe(1 + sent.length);
    expect(session.state).toEqual(serverState);

    // 默认先落到白天主界面（只有「经营」与「开工」），点进「经营」后才有页签栏
    const home = dayRoot(session, ui, { onPick() {}, onBuff() {}, onTab() {}, onNight() {}, ...extra });
    layout(home, 0, 0, 375, 667, m);
    expect(find(home, "open-panel")).toBeDefined();
    expect(find(home, "to-night")).toBeDefined();
    expect(find(home, "tabs")).toBeUndefined();

    const shell = dayRoot(session, { ...ui, panelOpen: true }, { onPick() {}, onBuff() {}, onTab() {}, onNight() {}, ...extra });
    layout(shell, 0, 0, 375, 667, m);
    expect(find(shell, "tabs")).toBeDefined();
    expect(find(shell, "to-night")).toBeUndefined();
  });
});
