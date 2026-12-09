import { describe, expect, it } from "vitest";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import { manageBody, MANAGE_SUBS } from "../../../games/daijia/web/screens/manage";
import type { Command, State } from "../../../games/daijia/web/core/api/gen";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import { hitTest, layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const tables = JSON.parse(wasm.tables_json()) as Tables;
const fresh = () => JSON.parse(wasm.new_state_json()) as State;
const find = (n: UiNode, id: string): UiNode | undefined =>
  n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean);
const texts = (n: UiNode, out: string[] = []): string[] => {
  if (n.text) out.push(n.text);
  n.children?.forEach((c) => texts(c, out));
  return out;
};
function build(st: State, sub: number) {
  const cmds: Command[] = [];
  const root: UiNode = { dir: "col", w: "fill", h: "fill", gap: 6, scroll: { y: 0 }, id: "page", children: manageBody(st, tables, sub, { onCmd: (c) => cmds.push(c) }) };
  layout(root, 0, 0, 375, 667, m);
  return { root, cmds };
}
const tap = (root: UiNode, id: string) => {
  const n = find(root, id);
  expect(n, `找不到 ${id}`).toBeDefined();
  hitTest(root, n!.x! + 2, n!.y! + 2)?.onTap?.();
};

describe("经营页", () => {
  it("三个子页签", () => expect([...MANAGE_SUBS]).toEqual(["活动", "调度", "价格方案"]));

  it("活动：每个运营手段一行，点开关发 toggleOp；显示当前价格方案和今晚固定开销", () => {
    const st = fresh();
    const { root, cmds } = build(st, 0);
    for (const o of tables.ops) expect(find(root, `op-${o.key}`), `缺少运营手段 ${o.key}`).toBeDefined();
    const first = tables.ops.find((o) => find(root, `op-${o.key}-sw`));
    expect(first, "至少有一个解锁的运营手段").toBeDefined();
    tap(root, `op-${first!.key}-sw`);
    expect(cmds).toEqual([{ type: "toggleOp", key: first!.key }]);
    const t = texts(root).join("|");
    expect(t).toContain("今晚固定开销");
    expect(t).toContain("当前价格方案");
  });

  it("活动：合作商户开着时多出返佣档位，点档位发 setPartnerRebate；关着时没有", () => {
    const off = build(fresh(), 0);
    expect(find(off.root, "rebate-food-0")).toBeUndefined();
    const st = { ...fresh(), ops: { ...fresh().ops, partner_food: true } } as State;
    const { root, cmds } = build(st, 0);
    expect(find(root, "rebate-food-0")).toBeDefined();
    expect(tables.partnerRebates.length).toBe(3);
    tap(root, "rebate-food-1");
    expect(cmds).toEqual([{ type: "setPartnerRebate", i: 1, partner: "food" }]);
  });

  it("调度：三种策略、溢价上限；点击发对应命令，当前策略标（当前）", () => {
    const st = fresh();
    const { root, cmds } = build(st, 1);
    const other = tables.dispatch.strategies.find((s) => s.key !== (st.dispatchStrategy ?? "nearest"))!;
    tap(root, `strat-${other.key}`);
    expect(cmds[0]).toEqual({ type: "setDispatchStrategy", key: other.key });
    expect(texts(root).filter((t) => t.endsWith("（当前）"))).toHaveLength(1);
    tap(root, "cap-1");
    expect(cmds[1]).toEqual({ type: "setSurgeCap", pct: Math.round(tables.dispatch.surgeCapOptions[1]! * 100) });
  });

  it("价格方案：每个方案一张卡，点第 i 张发 setFarePlan{i}", () => {
    const { root, cmds } = build(fresh(), 2);
    for (let i = 0; i < tables.farePlans.length; i++) expect(find(root, `plan-${i}`)).toBeDefined();
    tap(root, "plan-0");
    expect(cmds).toEqual([{ type: "setFarePlan", i: 0 }]);
  });
});
