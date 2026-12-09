import { describe, expect, it } from "vitest";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import type { State } from "../../../games/daijia/web/core/api/gen";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
import { hubBody, hubCards } from "../../../games/daijia/web/screens/hub";

const tables = JSON.parse(wasm.tables_json()) as Tables;
const fresh = () => JSON.parse(wasm.new_state_json()) as State;
const apply = (st: State, cmd: object) => JSON.parse(wasm.apply_command_json(JSON.stringify(st), JSON.stringify(cmd))).state as State;

describe("hubBody", () => {
  it("每张卡 id 为 hub-i，点击回调下标", () => {
    const hit: number[] = [];
    const nodes = hubBody([{ title: "甲", summary: "x" }, { title: "乙", summary: "y" }], (i) => hit.push(i));
    expect(nodes.map((n) => n.id)).toEqual(["hub-0", "hub-1"]);
    nodes[1]!.onTap!();
    expect(hit).toEqual([1]);
  });
});

describe("hubCards（真 wasm 数据）", () => {
  it("经营：三张卡；换派单策略和价格方案后摘要跟着变", () => {
    const a = hubCards(0, fresh(), tables);
    expect(a.map((c) => c.title)).toEqual(["活动", "调度", "价格方案"]);
    expect(a[0]!.summary).toMatch(/^已开 \d+ \/ \d+ 项 · 今晚固定开销 /);
    let st = apply(fresh(), { type: "setDispatchStrategy", key: tables.dispatch.strategies[1]!.key });
    st = apply(st, { type: "setFarePlan", i: 0 });
    const b = hubCards(0, st, tables);
    expect(b[1]!.summary).toContain(tables.dispatch.strategies[1]!.n);
    expect(b[2]!.summary).toBe(tables.farePlans[0]!.n);
    expect(b[2]!.summary).not.toBe(a[2]!.summary);
  });
  it("采购：三张卡；摘要有已买件数和司机人数", () => {
    const c = hubCards(1, fresh(), tables);
    expect(c.map((x) => x.title)).toEqual(["系统", "装备", "司机"]);
    expect(c[0]!.summary).toMatch(/^已买 0 \/ \d+ 件 · 司管 0 人 · 客服 0 人$/);
    expect(c[2]!.summary).toMatch(/^\d+ 名司机 · 新手 \d+ \/ 老手 \d+$/);
  });
});
