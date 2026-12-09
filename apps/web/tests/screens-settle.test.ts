import { describe, expect, it } from "vitest";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import { settleView } from "../../../games/daijia/web/core/summary/settleView";
import { settleRoot } from "../../../games/daijia/web/screens/settle";
import { hitTest, layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";
import type { NightSummary, State } from "../../../games/daijia/web/core/api/gen";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const find = (n: UiNode, id: string): UiNode | undefined => (n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean));
const texts = (n: UiNode, out: string[] = []): string[] => {
  if (n.text) out.push(n.text);
  n.children?.forEach((c) => texts(c, out));
  return out;
};

/** 真 wasm 跑完一晚拿真实的 NightSummary。 */
function realSummary(): NightSummary {
  const st = JSON.parse(wasm.new_state_json()) as State;
  const res = JSON.parse(wasm.run_night_json(JSON.stringify(st), JSON.stringify({ ownedSlots: [], fareBonusPct: 0 }), 20261124, "[]"));
  return res.summary as NightSummary;
}

describe("settleRoot（真实结算数据）", () => {
  const summary = realSummary();
  const v = settleView(summary, "第 1 晚 · 周一 · 春·雾", { insurance: { perOrder: 3, monthlyPerHead: 120 } });
  const calls: string[] = [];
  const mk = (ui = { top: 40, bottom: 20, scrollY: () => 0 }) => {
    const root = settleRoot(v, ui, { onContinue: () => calls.push("go") });
    layout(root, 0, 0, 375, 812, m);
    return root;
  };

  it("标题、净收入、每条账本、司机行都显示", () => {
    const root = mk();
    const t = texts(root).join("|");
    expect(t).toContain(v.head);
    expect(find(root, "settle-net")!.text).toBe(v.tot);
    v.rows.forEach(([label, value]) => {
      expect(t).toContain(label);
      expect(t).toContain(value);
    });
    expect(t).toContain(`${v.drivers.count} 名司机上工`);
  });
  it("净收入为负是红色、为正是绿色；账本里的支出行是红色", () => {
    const root = mk();
    expect(find(root, "settle-net")!.style?.color).toBe(v.totNeg ? "#ff5d6c" : "#7be08a");
    const neg = v.rows.findIndex((r) => r[2] === "negc");
    if (neg >= 0) expect(find(root, `settle-row-${neg}`)!.children![1]!.style?.color).toBe("#ff5d6c");
  });
  it("「继续」按钮在底部，点了回调；内容超出一屏时可滚动（遮罩不透明）", () => {
    const root = mk();
    const b = find(root, "settle-continue")!;
    expect(b.text).toBe(v.button);
    hitTest(root, b.x! + 3, b.y! + 3)?.onTap?.();
    expect(calls).toEqual(["go"]);
    expect(find(root, "settle-head")!.z).toBeGreaterThanOrEqual(1);
    expect(find(root, "settle-bottom")!.style?.fill).toBeTruthy();
    expect(find(root, "settle-scroll")!.scroll).toBeDefined();
  });
  it("破产时标题和按钮是破产的说法", () => {
    const bankrupt = settleView({ ...summary, end: "bankrupt" }, "x");
    expect(bankrupt.head).toBe("公司破产了");
    const root = settleRoot(bankrupt, { top: 40, bottom: 20, scrollY: () => 0 }, { onContinue: () => {} });
    layout(root, 0, 0, 375, 812, m);
    expect(find(root, "settle-continue")!.text).toBe("重开一家");
  });
});
