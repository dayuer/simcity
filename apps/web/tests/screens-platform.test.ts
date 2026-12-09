import { describe, expect, it } from "vitest";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import { platformPageView } from "../../../games/daijia/web/core/day/platformPage";
import { platformBody } from "../../../games/daijia/web/screens/platform";
import { hitTest, layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";
import type { Command, State } from "../../../games/daijia/web/core/api/gen";
import type { Tables } from "../../../games/daijia/web/core/day/tables";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const tables = JSON.parse(wasm.tables_json()) as Tables;
const find = (n: UiNode, id: string): UiNode | undefined => (n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean));
const texts = (n: UiNode, out: string[] = []): string[] => {
  if (n.text) out.push(n.text);
  n.children?.forEach((c) => texts(c, out));
  return out;
};
const base = () => JSON.parse(wasm.new_state_json()) as State;
const render = (st: State, cmds: Command[] = []) => {
  const root: UiNode = { dir: "col", w: "fill", h: 6000, children: platformBody(st, tables, { onCmd: (c) => cmds.push(c) }) };
  layout(root, 0, 0, 375, 6000, m);
  return root;
};
const tap = (root: UiNode, id: string) => {
  const n = find(root, id)!;
  expect(n, `没有节点 ${id}`).toBeDefined();
  hitTest(root, n.x! + 3, n.y! + 3)?.onTap?.();
};

describe("平台与联盟页（真 wasm 数据）", () => {
  it("万象还没进城：显示预计进城时间；渠道和结盟都是未解锁并说明原因", () => {
    const st = base();
    const v = platformPageView(st, tables);
    expect(v.phaseTitle).toBe("万象出行 · 尚未进城");
    expect(v.channelHint).toContain("万象出行进城后开放");
    expect(v.allianceHint).toContain("万象出行进城后开放");
    const root = render(st);
    expect(texts(root).join("|")).toContain("预计第 8 周");
    for (const ch of v.channels) expect(find(root, `channel-${ch.key}-sign`)!.disabled).toBe(true);
  });

  it("补贴期、门槛够、钱够：渠道可签约，对手可结盟，现金流断裂的对手可收购，点按钮发对应命令", () => {
    const st = base();
    st.platformPhase = "subsidy";
    st.cash = 10_000_000;
    st.users = 100_000;
    // 凑够司机数（门槛按人数）
    const tpl = st.drivers[0]!;
    st.drivers = Array.from({ length: 40 }, (_, i) => ({ ...tpl, id: 100 + i }));
    expect(st.rivals.length).toBeGreaterThan(0);
    st.rivals[0] = { ...st.rivals[0]!, allied: false, acquired: false, cash: 0 }; // 现金见底：可收购
    const v = platformPageView(st, tables);
    expect(v.channelHint).toBeNull();
    expect(v.allianceHint).toBeNull();
    const cmds: Command[] = [];
    const root = render(st, cmds);
    const ch = v.channels[0]!;
    tap(root, `channel-${ch.key}-sign`);
    const r0 = v.rivals[0]!;
    expect(r0.showAcquire).toBe(true);
    tap(root, `rival-${r0.id}-ally`);
    tap(root, `rival-${r0.id}-acquire`);
    expect(cmds).toEqual([
      { type: "signChannel", channel: ch.key },
      { type: "formAlliance", rival_id: r0.id },
      { type: "acquireRival", rival_id: r0.id },
    ]);
  });

  it("已结盟的对手：显示解约按钮和盟友账目；点解约发 breakAlliance", () => {
    const st = base();
    st.platformPhase = "subsidy";
    st.rivals[0] = { ...st.rivals[0]!, allied: true, acquired: false, ally: { ...st.rivals[0]!.ally, since: 3, sent: 10, done: 8, income: 500, fees: 200 } };
    const cmds: Command[] = [];
    const root = render(st, cmds);
    const id = st.rivals[0]!.id;
    expect(find(root, `rival-${id}-ally`)).toBeUndefined();
    tap(root, `rival-${id}-break`);
    expect(cmds).toEqual([{ type: "breakAlliance", rival_id: id }]);
    expect(find(root, `ally-${id}`)).toBeDefined();
    expect(texts(root).join("|")).toContain("盟友账目");
    expect(find(root, `ally-${id}-money`)!.style?.color).toBe("#7be08a"); // 净 +300 是绿色
  });
});
