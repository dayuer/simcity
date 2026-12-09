import { describe, expect, it } from "vitest";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import { competitionView } from "../../../games/daijia/web/core/day/competitionView";
import { competitionBody } from "../../../games/daijia/web/screens/competition";
import { procureBody } from "../../../games/daijia/web/screens/procure";
import { morningScreen } from "../../../games/daijia/web/screens/morning";
import { morningView } from "../../../games/daijia/web/core/day/morningView";
import { hitTest, layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";
import type { Command, RivalCompany, State } from "../../../games/daijia/web/core/api/gen";
import type { Tables } from "../../../games/daijia/web/core/day/tables";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const tables = JSON.parse(wasm.tables_json()) as Tables;
const base = () => JSON.parse(wasm.new_state_json()) as State;
const find = (n: UiNode, id: string): UiNode | undefined => (n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean));
const texts = (n: UiNode, out: string[] = []): string[] => {
  if (n.text) out.push(n.text);
  n.children?.forEach((c) => texts(c, out));
  return out;
};
const lay = (children: UiNode[]) => {
  const root: UiNode = { dir: "col", w: "fill", h: 6000, children };
  layout(root, 0, 0, 375, 6000, m);
  return root;
};
const tap = (root: UiNode, id: string) => {
  const n = find(root, id)!;
  expect(n, `没有节点 ${id}`).toBeDefined();
  hitTest(root, n.x! + 3, n.y! + 3)?.onTap?.();
};
const rival = (over: Partial<RivalCompany>): RivalCompany => ({ ...(base().rivals[0] as RivalCompany), ...over });

describe("同行与威胁页（真 wasm 数据）", () => {
  it("档位阈值来自 tables.threat，不在客户端写死", () => {
    expect(tables.threat.watch).toBeGreaterThan(0);
    expect(tables.threat.target).toBeGreaterThan(tables.threat.watch);
    const st = base();
    st.threat = 0;
    expect(competitionView(st, tables).level).toBe("low");
    st.threat = tables.threat.watch;
    expect(competitionView(st, tables).level).toBe("mid");
    st.threat = tables.threat.target;
    const v = competitionView(st, tables);
    expect(v.level).toBe("high");
    expect(v.badge).toContain("威胁 高");
  });

  it("对手卡片：价格战、冷却、快撑不住；已收购和已退出的不列", () => {
    const st = base();
    st.rivals = [
      rival({ id: "a", name: "甲", inPriceWar: true, priceWarDays: 3, cash: tables.alliance.acquireCashThreshold + 1 }),
      rival({ id: "b", name: "乙", inPriceWar: false, priceWarCooldown: 5, cash: 0 }),
      rival({ id: "c", name: "丙", acquired: true }),
      rival({ id: "d", name: "丁", retired: true }),
    ];
    const v = competitionView(st, tables);
    expect(v.rivals.map((r) => r.id)).toEqual(["a", "b"]);
    expect(v.rivals[0]!.status.text).toContain("价格战（第 3 晚）");
    expect(v.rivals[0]!.cash.tone).toBe("good");
    expect(v.rivals[1]!.status.text).toContain("休战中（余 5 晚）");
    expect(v.rivals[1]!.cash.tone).toBe("bad");
    const root = lay(competitionBody(st, tables));
    expect(find(root, "rival-card-a")).toBeDefined();
    expect(find(root, "rival-card-c")).toBeUndefined();
  });

  it("没有对手也能画；动态最多 5 条", () => {
    const st = base();
    st.rivals = [];
    st.rivalNews = ["1", "2", "3", "4", "5", "6"];
    const root = lay(competitionBody(st, tables));
    expect(texts(root).join("|")).toContain("当前没有活跃的同城对手");
    expect(find(root, "rival-news-4")).toBeDefined();
    expect(find(root, "rival-news-5")).toBeUndefined();
  });
});

describe("系统页的司管卡与客服卡", () => {
  const ui = { hire: { deposit: true, training: false } };
  const run = (st: State, buys: Command[], cmds: Command[]) =>
    lay(procureBody(st, tables, 0, ui, { onCmd: (c) => cmds.push(c), onBuy: (c) => buys.push(c), onHireOpt() {} }));

  it("未开岗：开岗按钮走 onBuy（买前提醒），钱够 + 阶段够才可点", () => {
    const st = base();
    st.ch = 5;
    st.day = 99;
    st.cash = 1e6;
    const buys: Command[] = [];
    const root = run(st, buys, []);
    expect(texts(root).join("|")).toContain("还没开岗");
    tap(root, "open-manager-post");
    expect(buys).toEqual([{ type: "buyUpgrade", key: "manager" }]);
  });

  it("已开岗：再雇 / 辞退；客服步进器加人走 onBuy、减人直接发命令", () => {
    const st = base();
    st.staff.managerPost = true;
    st.staff.managers = 1;
    st.staff.cs = 1;
    st.cash = 1e6;
    const buys: Command[] = [];
    const cmds: Command[] = [];
    const root = run(st, buys, cmds);
    tap(root, "hire-manager");
    tap(root, "fire-manager");
    tap(root, "cs-more");
    tap(root, "cs-less");
    expect(buys).toEqual([{ type: "hireManager" }, { type: "setCs", n: 2 }]);
    expect(cmds).toEqual([{ type: "fireManager" }, { type: "setCs", n: 0 }]);
  });
});

describe("晨间战役卡与收购结局", () => {
  const view = (st: State) => morningView(st, tables, null, st.prevM);
  const screen = (st: State) => {
    const root = morningScreen(view(st), { top: 40, scrollY: 0, onPick() {}, onBuff() {} });
    layout(root, 0, 0, 375, 667, m);
    return root;
  };

  it("价格战卡：三个应对选项都有按钮", () => {
    const st = base();
    st.chSeen = st.ch + 1;
    st.morningQ = [{ k: "priceWar", rival_name: "夜猫", rival_id: "r1" } as State["morningQ"][number]];
    const root = screen(st);
    expect(texts(root).join("|")).toContain("夜猫");
    for (const i of [0, 1, 2]) expect(find(root, `opt-${i}`)).toBeDefined();
  });

});
