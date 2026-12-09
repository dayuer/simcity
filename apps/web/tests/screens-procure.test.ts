import { describe, expect, it } from "vitest";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import { procureBody, SHOP_SUBS } from "../../../games/daijia/web/screens/procure";
import type { Command, State } from "../../../games/daijia/web/core/api/gen";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import { unlockCh } from "../../../games/daijia/web/core/day/unlock";
import { hitTest, layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const tables = JSON.parse(wasm.tables_json()) as Tables;
const fresh = () => ({ ...(JSON.parse(wasm.new_state_json()) as State) });
const find = (n: UiNode, id: string): UiNode | undefined =>
  n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean);
const texts = (n: UiNode, out: string[] = []): string[] => {
  if (n.text) out.push(n.text);
  n.children?.forEach((c) => texts(c, out));
  return out;
};
function build(st: State, sub: number, hire = { deposit: true, training: false }) {
  const cmds: Command[] = [];
  const buys: { cmd: Command; name: string; cost: number }[] = [];
  const opts: string[] = [];
  const root: UiNode = {
    dir: "col", w: "fill", h: "fill", gap: 6, scroll: { y: 0 }, id: "page",
    children: procureBody(st, tables, sub, { hire }, { onCmd: (c) => cmds.push(c), onBuy: (cmd, name, cost) => buys.push({ cmd, name, cost }), onHireOpt: (k) => opts.push(k) }),
  };
  layout(root, 0, 0, 375, 4000, m); // 够高：整页内容都在可见区里，按钮才点得到（真机上靠滚动）
  return { root, cmds, buys, opts };
}
const tap = (root: UiNode, id: string) => {
  const n = find(root, id);
  expect(n, `找不到 ${id}`).toBeDefined();
  hitTest(root, n!.x! + 2, n!.y! + 2)?.onTap?.();
};
const hired = (n: number, cash = 1_000_000): State => {
  let st = { ...fresh(), cash } as State;
  for (let i = 0; i < n; i++) st = JSON.parse(wasm.apply_command_json(JSON.stringify(st), JSON.stringify({ type: "hire", senior: false, deposit: true, training: false }))).state;
  return st;
};

describe("采购页", () => {
  it("三个子页签", () => expect([...SHOP_SUBS]).toEqual(["系统", "装备", "司机"]));

  it("司机页：招新手 / 招老手两个并排按钮是标准按钮高，不被撑高", () => {
    const { root } = build(hired(3), 2);
    const novice = find(root, "hire-novice")!;
    const senior = find(root, "hire-senior")!;
    expect(novice.rh).toBe(52);
    expect(senior.rh).toBe(52);
    expect(novice.lines).toHaveLength(1);
  });

  it("系统页：每项一张卡，钱够就能买，点买走 onBuy 且带名字和价格", () => {
    const { root, buys } = build({ ...fresh(), ch: 4, cash: 1_000_000 }, 0);
    const key = tables.ups.find((u) => find(root, `up-${u.key}-buy`))?.key;
    expect(key, "系统页至少有一件可买的").toBeDefined();
    tap(root, `up-${key}-buy`);
    const u = tables.ups.find((x) => x.key === key)!;
    expect(buys).toEqual([{ cmd: { type: "buyUpgrade", key }, name: u.n, cost: u.cost }]);
  });

  it("阶段没到：显示「升到……解锁」，没有买按钮（sim 按阶段判断，不按天）", () => {
    const { root, buys } = build({ ...fresh(), ch: 0, cash: 1_000_000 }, 0);
    for (const u of tables.ups) {
      if (find(root, `up-${u.key}`) && unlockCh(tables, "ups", u.key) > 1) {
        expect(find(root, `up-${u.key}-buy`), `${u.key} 还没到阶段，不该有买按钮`).toBeUndefined();
        expect(texts(find(root, `up-${u.key}`)!).join("|")).toContain("解锁");
      }
    }
    expect(buys).toEqual([]);
  });

  it("钱不够：买按钮禁用，点了不会发", () => {
    const { root, buys } = build({ ...fresh(), ch: 4, cash: 0 }, 0);
    const key = tables.ups.find((u) => find(root, `up-${u.key}-buy`))?.key;
    expect(key).toBeDefined();
    expect(find(root, `up-${key}-buy`)!.disabled).toBe(true);
    tap(root, `up-${key}-buy`);
    expect(buys).toEqual([]);
  });

  it("司机页：招新手 / 招老手带上押金和培训选项；选项开关回调", () => {
    const { root, buys, opts } = build({ ...fresh(), cash: 1_000_000 }, 2, { deposit: false, training: true });
    tap(root, "hire-novice");
    tap(root, "hire-senior");
    expect(buys[0]!.cmd).toEqual({ type: "hire", senior: false, deposit: false, training: true });
    expect(buys[1]!.cmd).toEqual({ type: "hire", senior: true, deposit: false, training: true });
    expect(buys[1]!.cost).toBe(tables.seniorHireCost);
    tap(root, "opt-deposit-sw");
    tap(root, "opt-training-sw");
    expect(opts).toEqual(["deposit", "training"]);
  });

  it("司机页：休息 +、不接偏远单 +、电动车、等级抽成发对应命令", () => {
    const { root, cmds } = build(hired(2), 2);
    tap(root, "rest-more");
    tap(root, "remote-more");
    tap(root, "ebike-btn");
    const tier = tables.tiers[0]!;
    tap(root, `tiertake-${tier.tier}-0`);
    expect(cmds.map((c) => c.type)).toEqual(["setShift", "setDriverNoRemote", "recommendEbike", "setTierTake"]);
    expect(cmds[0]).toMatchObject({ off: true });
    expect(cmds[1]).toMatchObject({ on: true });
    expect(cmds[3]).toEqual({ type: "setTierTake", tier: tier.tier, i: 0 });
  });

  it("司机页：培训走 onBuy，带目标司机和 ¥300；招募广告走 onBuy", () => {
    const { root, buys } = build(hired(1), 2);
    tap(root, "train-one");
    tap(root, "recruit-ad");
    expect(buys[0]!.cmd.type).toBe("train");
    expect(buys[0]!.cost).toBe(300);
    expect(buys[1]!.cmd).toEqual({ type: "recruitAd" });
  });

  it("没有可休息的人时，休息 +/− 禁用（不绑回调）", () => {
    const st = { ...fresh(), drivers: [] } as State;
    const { root, cmds } = build(st, 2);
    expect(find(root, "rest-more")!.disabled).toBe(true);
    tap(root, "rest-more");
    expect(cmds).toEqual([]);
  });

  it("所有按钮都在内容高度内，页面能被滚动容器装下", () => {
    const { root } = build({ ...fresh(), cash: 1_000_000 }, 2);
    expect(texts(root).join("|")).toContain("招司机");
    const btn = find(root, "hire-novice")!;
    expect(btn.y! + btn.rh!).toBeLessThanOrEqual(root.contentH! + 1);
    const last = find(root, "ebike-btn")!;
    expect(last.y! + last.rh!).toBeLessThanOrEqual(root.contentH! + 1);
  });
});
