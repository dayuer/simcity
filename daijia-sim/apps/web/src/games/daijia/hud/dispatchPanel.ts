// 经营面板「调度」页签（规格 2026-11-21-dispatch-matching.md §4.2、§5.3）：
// 派单策略四选一、商圈溢价上限四档。选项和说明都来自 sim 的 tables_json。

import type { State } from "../core/api/gen";
import type { Tables } from "../core/day/tables";

import { dispatchPanelView, type DispatchPanelView } from "../core/day/dispatchView";
export { dispatchPanelView };
export type { DispatchPanelView };

export function renderDispatchPanel(
  body: HTMLElement,
  v: DispatchPanelView,
  h: { onSetStrategy: (key: string) => void; onSetSurgeCap: (pct: number) => void },
): void {
  const doc = body.ownerDocument;
  const sec = (title: string) => {
    const s = doc.createElement("section");
    s.className = "board-sec";
    const h3 = doc.createElement("h3");
    h3.textContent = title;
    s.append(h3);
    body.append(s);
    return s;
  };

  const s1 = sec("派单策略");
  const list = doc.createElement("div");
  list.className = "ops-list";
  for (const s of v.strategies) {
    const b = doc.createElement("button");
    b.type = "button";
    b.className = "px-panel ops-card" + (s.active ? " on" : "");
    b.dataset.strategy = s.key;
    const nm = doc.createElement("div");
    nm.className = "ops-name";
    nm.textContent = s.active ? `${s.n}（当前）` : s.n;
    const d = doc.createElement("div");
    d.className = "ops-desc";
    d.textContent = s.d;
    b.append(nm, d);
    b.addEventListener("click", () => h.onSetStrategy(s.key));
    list.append(b);
  }
  s1.append(list);

  const s2 = sec("商圈溢价上限");
  const seg = doc.createElement("div");
  seg.className = "seg";
  for (const c of v.caps) {
    const b = doc.createElement("button");
    b.type = "button";
    b.className = "mini" + (c.active ? " on" : "");
    b.dataset.cap = String(c.pct);
    b.textContent = c.label;
    b.addEventListener("click", () => h.onSetSurgeCap(c.pct));
    seg.append(b);
  }
  s2.append(seg);
  const p = doc.createElement("p");
  p.className = "sub";
  p.textContent = v.note;
  s2.append(p);
}
