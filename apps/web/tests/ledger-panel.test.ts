// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import type { NightResult, State } from "../../../games/daijia/web/core/api/gen";
import { bookMargin, hourLabel, ledgerPanelView, multEffect, renderLedgerPanel } from "../../../games/daijia/web/hud/ledgerPanel";

const ctx = JSON.stringify({ ownedSlots: [], fareBonusPct: 0 });

function runNights(n: number): State {
  let st = JSON.parse(sim.new_state_json()) as State;
  st.ops = { ...st.ops, peak: true, partner_food: true };
  for (let i = 0; i < n; i++) {
    const r = JSON.parse(sim.run_night_json(JSON.stringify(st), ctx, 500 + i, "[]")) as NightResult;
    st = r.state;
  }
  return st;
}

describe("经营面板「账本」页签（v45）", () => {
  it("还没跑过夜晚时只给一句提示", () => {
    const v = ledgerPanelView(JSON.parse(sim.new_state_json()) as State);
    expect(v.empty).toBe(true);
    const body = document.createElement("div");
    renderLedgerPanel(body, v);
    expect(body.querySelector("[data-ledger=scope]")?.textContent).toContain("跑完第一晚");
    expect(body.querySelector(".ledger-trend")).toBeNull();
  });

  it("跑几晚后：走势每晚一个点，热力图按商圈 × 小时，财报三栏对得上 sim 的账", () => {
    const st = runNights(3);
    const v = ledgerPanelView(st);
    expect(v.empty).toBe(false);
    expect(v.trends.map((t) => t.key)).toEqual(["margin", "net", "done", "idle", "fare", "online"]);
    for (const t of v.trends) expect(t.points).toHaveLength(3);
    expect(v.heat?.hours).toHaveLength(st.ledger.lastNight.length);
    expect(v.heat?.hours[0]).toBe("18");
    expect(v.reportCols).toEqual([`第 ${st.day - 1} 晚`, "近 3 晚", "开业以来"]);
    const margin = v.report.find((r) => r.key === "margin")!;
    expect(margin.cols[2]).toBe(bookMargin(st.ledger.total));
    const done = v.report.find((r) => r.key === "done")!;
    expect(done.cols[1]).toBe(st.ledger.days.reduce((a, d) => a + d.book.done, 0));
    const cashNet = v.cashRows.find((r) => r.key === "cashNet")!;
    expect(cashNet.cols[2]).toBe(st.cash - st.ledger.initialCash);

    const body = document.createElement("div");
    renderLedgerPanel(body, v);
    expect(body.querySelectorAll(".ledger-trend")).toHaveLength(6);
    expect(body.querySelectorAll(".ledger-line")).toHaveLength(6);
    const cells = body.querySelectorAll<HTMLButtonElement>(".ledger-heat-cell");
    expect(cells.length).toBe(v.heat!.rows.length * v.heat!.hours.length);
    cells[0]!.click();
    expect(body.querySelector("[data-heat=readout]")?.textContent).toMatch(/下单 \d+，跑成 \d+/);
    expect(body.querySelector("tr[data-row=margin]")?.textContent).toContain("¥");
    expect(body.querySelector(".ledger-cash tr[data-row=cashNet]")?.textContent).toContain("¥");
  });

  it("各商圈口碑（v49）：只列有单的商圈，口碑低的排前面，倍率换成百分比", () => {
    const st = runNights(3);
    const v = ledgerPanelView(st);
    const active = st.ledger.zones.filter((z) => z.orders > 0 || z.lost > 0);
    expect(active.length).toBeGreaterThan(0);
    expect(v.zones).toHaveLength(active.length);
    for (let i = 1; i < v.zones.length; i++) expect(v.zones[i]!.rep).toBeGreaterThanOrEqual(v.zones[i - 1]!.rep);
    const body = document.createElement("div");
    renderLedgerPanel(body, v);
    const rows = body.querySelectorAll(".ledger-zones tr[data-zone]");
    expect(rows).toHaveLength(v.zones.length);
    expect(rows[0]!.textContent).toContain("★");
    expect(multEffect(1)).toEqual({ effect: "持平", tone: "flat" });
    expect(multEffect(1.06)).toEqual({ effect: "+6%", tone: "good" });
    expect(multEffect(0.88)).toEqual({ effect: "−12%", tone: "bad" });
  });

  it("小时标签跨过午夜", () => {
    expect(hourLabel(1080)).toBe("18");
    expect(hourLabel(1500)).toBe("1");
  });
});
