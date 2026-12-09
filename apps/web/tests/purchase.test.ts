import { describe, expect, it } from "vitest";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import { lowCashWarning } from "../../../games/daijia/web/core/day/purchase";
import { nightFixedCost, type Tables } from "../../../games/daijia/web/core/day/tables";
import type { State } from "../../../games/daijia/web/core/api/gen";

const tables = JSON.parse(wasm.tables_json()) as Tables;
const fresh = () => JSON.parse(wasm.new_state_json()) as State;
/** 开一个有固定开销的运营手段，保证 nightFixedCost > 0。 */
function withFixedCost(): State {
  const op = tables.ops.find((o) => (o.fixed ?? 0) > 0)!;
  const st = JSON.parse(wasm.apply_command_json(JSON.stringify({ ...fresh(), cash: 100000 }), JSON.stringify({ type: "toggleOp", key: op.key }))).state as State;
  return st;
}

describe("lowCashWarning", () => {
  it("有固定开销的存档，nightFixedCost > 0（测试前提）", () => {
    expect(nightFixedCost(withFixedCost(), tables)).toBeGreaterThan(0);
  });
  it("买完还够付今晚固定开销：不提醒", () => {
    const st = { ...withFixedCost(), cash: 100000 };
    expect(lowCashWarning(st, tables, "热区预测", 500)).toBeNull();
  });
  it("钱刚够买但买完不够付今晚固定开销：提醒，文字带名字、买价、剩余和需要的钱", () => {
    const base = withFixedCost();
    const need = nightFixedCost(base, tables);
    const st = { ...base, cash: 1000 };
    const cost = 1000 - (need - 1); // 买完剩下 need-1，差一块
    const w = lowCashWarning(st, tables, "热区预测", cost);
    expect(w).toContain("热区预测");
    expect(w).toContain(`¥${(need - 1).toLocaleString("en-US")}`);
    expect(w).toContain(`¥${need.toLocaleString("en-US")}`);
    expect(w).toContain("确定要买吗");
    // 剩下刚好够 need：不提醒
    expect(lowCashWarning(st, tables, "热区预测", 1000 - need)).toBeNull();
  });
  it("钱不够买（现金 < 价格）或免费：不走提醒", () => {
    const st = { ...withFixedCost(), cash: 50 };
    expect(lowCashWarning(st, tables, "x", 500)).toBeNull();
    expect(lowCashWarning(st, tables, "x", 0)).toBeNull();
  });
  it("extraNeed 会抬高需要的钱", () => {
    const st = { ...withFixedCost(), cash: 100000 };
    expect(lowCashWarning(st, tables, "x", 900, 0)).toBeNull();
    expect(lowCashWarning(st, tables, "x", 900, 10 ** 6)).not.toBeNull(); // 现金够买，但买完剩 99100，不够 1e6 + 固定开销
  });
});
