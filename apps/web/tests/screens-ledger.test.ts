import { describe, expect, it } from "vitest";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import { ledgerPanelView } from "../../../games/daijia/web/hud/ledgerPanel";
import { ledgerPage, type LedgerKind } from "../../../games/daijia/web/screens/ledger";
import { layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";
import type { State } from "../../../games/daijia/web/core/api/gen";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const find = (n: UiNode, id: string): UiNode | undefined => (n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean));
const texts = (n: UiNode, out: string[] = []): string[] => {
  if (n.text) out.push(n.text);
  n.children?.forEach((c) => texts(c, out));
  return out;
};
const KINDS: LedgerKind[] = ["trend", "heat", "zones", "report"];
const ledgerBody = (v: ReturnType<typeof ledgerPanelView>) => KINDS.flatMap((k) => ledgerPage(k, v));
const ctx = JSON.stringify({ ownedSlots: [], fareBonusPct: 0 });

/** 真 wasm 连跑两晚，拿带账本的存档。 */
function stateAfterNights(n: number): State {
  let st = JSON.parse(wasm.new_state_json()) as State;
  for (let i = 0; i < n; i++) st = JSON.parse(wasm.run_night_json(JSON.stringify(st), ctx, 20261124 + i, "[]")).state as State;
  return st;
}
const render = (nodes: UiNode[]): UiNode => {
  const root: UiNode = { dir: "col", w: "fill", h: 4000, children: nodes };
  layout(root, 0, 0, 375, 4000, m);
  return root;
};

describe("ledgerBody", () => {
  it("还没跑过夜：只提示跑完第一晚后出现", () => {
    const v = ledgerPanelView(JSON.parse(wasm.new_state_json()) as State);
    expect(v.empty).toBe(true);
    const root = render(ledgerBody(v));
    expect(find(root, "ledger-empty")!.text).toContain("跑完第一晚");
  });

  it("跑过两晚：走势卡片、热力图、财报都出来，每条走势一根柱子对应一晚", () => {
    const st = stateAfterNights(2);
    const v = ledgerPanelView(st);
    expect(v.empty).toBe(false);
    const root = render(ledgerBody(v));
    const t = texts(root).join("|");
    expect(t).toContain(v.scope);
    for (const tr of v.trends) {
      expect(find(root, `trend-${tr.key}`), tr.key).toBeDefined();
      expect(find(root, `trend-${tr.key}-last`)!.text).toBe(tr.last);
      const bars = tr.points.length;
      for (let i = 0; i < bars; i++) expect(find(root, `trend-${tr.key}-bar-${i}`)).toBeDefined();
    }
    expect(t).toContain("订单毛利");
    v.reportCols.forEach((c) => expect(t).toContain(c));
    if (v.heat) expect(find(root, "ledger-heat")).toBeDefined();
  });

  it("财报里的「补贴 / 渠道成本」显示成负的，单数不带 ¥", () => {
    const v = ledgerPanelView(stateAfterNights(2));
    const root = render(ledgerBody(v));
    const done = find(root, "ledger-report-done")!;
    expect(done.children![1]!.text).toBe(String(Math.round(v.report.find((r) => r.key === "done")!.cols[0]!)));
    expect(done.children![1]!.text).not.toContain("¥");
    const sub = find(root, "ledger-report-subsidy")!;
    expect(sub.children![1]!.text!.startsWith("-") || sub.children![1]!.text === "-¥0").toBe(true);
  });

  it("拆成四页：每页只有自己那一块，节点数比整页少得多", () => {
    const v = ledgerPanelView(stateAfterNights(3));
    const count = (n: UiNode): number => 1 + (n.children ?? []).reduce((a, c) => a + count(c), 0);
    const page = (k: LedgerKind) => render(ledgerPage(k, v));
    const trend = page("trend");
    expect(find(trend, `trend-${v.trends[0]!.key}`)).toBeDefined();
    expect(find(trend, "ledger-report")).toBeUndefined();
    expect(find(trend, "ledger-heat")).toBeUndefined();
    const report = page("report");
    expect(find(report, "ledger-report")).toBeDefined();
    expect(find(report, "ledger-cash")).toBeDefined();
    expect(find(report, "ledger-cash-cashNet")).toBeDefined();
    expect(find(report, `trend-${v.trends[0]!.key}`)).toBeUndefined();
    const heat = page("heat");
    if (v.heat) expect(find(heat, "ledger-heat")).toBeDefined();
    expect(find(heat, "ledger-report")).toBeUndefined();
    const zones = page("zones");
    if (v.zones.length) expect(find(zones, "ledger-zones")).toBeDefined();
    const whole = render(ledgerBody(v));
    for (const k of KINDS) expect(count(page(k)), k).toBeLessThan(count(whole));
  });
  it("还没跑过夜：四页都只提示跑完第一晚后出现", () => {
    const v = ledgerPanelView(JSON.parse(wasm.new_state_json()) as State);
    for (const k of KINDS) expect(find(render(ledgerPage(k, v)), "ledger-empty")!.text).toContain("跑完第一晚"), k;
  });
});
