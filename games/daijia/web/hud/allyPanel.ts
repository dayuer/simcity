// 经营面板「盟友」页签（v44）：和每家盟友的合作状态与账目——结盟费、转单、跑成、失约、投诉、分账。
// 数都来自 sim 存档里的 rivals[].ally（AllyLedger），这里只做展示。

import type { RivalCompany, State } from "../core/api/gen";
import { allyDoneRate } from "../core/day/platform";
import type { Tables } from "../core/day/tables";
import { svgIcon } from "../../../../platform/web/src/ui/icons";

const fmtY = (v: number) => `${v < 0 ? "-" : ""}¥${Math.abs(Math.round(v)).toLocaleString("en-US")}`;

/** 结过盟（现在是盟友，或者以前是）的对手：有盟友信息才显示这个页签。 */
export function allyPartners(st: State): RivalCompany[] {
  return (st.rivals ?? []).filter((r) => r.allied || (r.ally?.since ?? 0) > 0);
}

export interface AllyRowView {
  id: string;
  name: string;
  status: string;
  statusTone: "good" | "bad" | "plain";
  meta: string;
  totals: string;
  money: string;
  net: number;
  last: string;
}

export interface AllyPanelView {
  summary: string;
  rows: AllyRowView[];
}

export function allyPanelView(st: State, tables: Pick<Tables, "alliance">): AllyPanelView {
  const rows: AllyRowView[] = allyPartners(st).map((r) => {
    const l = r.ally;
    const status = r.acquired ? "已被我司收购" : r.allied ? `盟友中 · 第 ${l.since} 天结盟` : "已解约";
    const doneRate = l.sent > 0 ? Math.round((l.done / l.sent) * 100) : null;
    const net = l.income - l.fees;
    return {
      id: r.id,
      name: r.name,
      status,
      statusTone: r.allied && !r.acquired ? "good" : r.acquired ? "plain" : "bad",
      meta: `★${(r.rating / 10).toFixed(1)} · 司机 ${r.drivers} 人 · 每晚最多接 ${r.drivers * tables.alliance.overflowCapPerDriver} 张 · 预计完单 ${Math.round(allyDoneRate(r.rating, tables) * 100)}%`,
      totals: `累计转单 ${l.sent} · 跑成 ${l.done}${doneRate !== null ? `（${doneRate}%）` : ""} · 失约 ${l.failed} · 投诉 ${l.complaints}`,
      money: `分账进账 ${fmtY(l.income)} · 结盟费 ${fmtY(l.fees)} · 净 ${fmtY(net)}`,
      net,
      last: l.lastDay > 0 ? `第 ${l.lastDay} 晚：转 ${l.lastSent} 单，跑成 ${l.lastDone} 单，分账 ${fmtY(l.lastIncome)}` : "还没有转过溢出单",
    };
  });
  const sum = (f: (r: RivalCompany) => number) => allyPartners(st).reduce((a, r) => a + f(r), 0);
  const allies = (st.rivals ?? []).filter((r) => r.allied && !r.acquired).length;
  const income = sum((r) => r.ally.income);
  const fees = sum((r) => r.ally.fees);
  return {
    summary: `当前盟友 ${allies} 家 · 累计分账 ${fmtY(income)} · 结盟费 ${fmtY(fees)} · 净 ${fmtY(income - fees)} · 分账比例 ${Math.round(tables.alliance.overflowSplitRate * 100)}%`,
    rows,
  };
}

export function renderAllyPanel(body: HTMLElement, v: AllyPanelView, onOpenAlliance: () => void): void {
  const doc = body.ownerDocument;
  const head = doc.createElement("p");
  head.className = "sub";
  head.dataset.ally = "summary";
  head.textContent = v.summary;
  body.append(head);
  const note = doc.createElement("p");
  note.className = "sub";
  note.textContent = "等太久没人接的单子轮流转给盟友：盟友接满了算丢单；没跑成也算我司丢单，被投诉记在我司头上。";
  body.append(note);
  const list = doc.createElement("div");
  list.className = "ops-list";
  for (const r of v.rows) {
    const card = doc.createElement("div");
    card.className = "px-panel ops-card";
    card.dataset.ally = r.id;
    card.append(svgIcon("trophy", 22));
    const info = doc.createElement("div");
    info.className = "ops-info";
    const nm = doc.createElement("div");
    nm.className = "ops-name";
    nm.textContent = `${r.name} · ${r.status}`;
    if (r.statusTone === "bad") nm.style.color = "var(--bad, #ff6b6b)";
    info.append(nm);
    for (const [t, key] of [[r.meta, "meta"], [r.totals, "totals"], [r.money, "money"], [r.last, "last"]] as const) {
      const d = doc.createElement("div");
      d.className = "ops-desc";
      d.dataset.f = key;
      d.textContent = t;
      if (key === "money") d.style.color = r.net >= 0 ? "var(--good, #5fd38a)" : "var(--bad, #ff6b6b)";
      info.append(d);
    }
    card.append(info);
    list.append(card);
  }
  body.append(list);
  const go = doc.createElement("button");
  go.type = "button";
  go.className = "px-btn-sec";
  go.dataset.action = "open-alliance";
  go.textContent = "去联盟面板（结盟 / 解约 / 收购）";
  go.addEventListener("click", onOpenAlliance);
  body.append(go);
}
