// 收工结算（原型的 showSummary，画在弹窗 #sheet 里）：账本一行行列，
// 司机花名册，说明列表；救援 / 破产各有各的说法。

import type { NightSummary } from "../core/api/gen";
import { settleView, type SettleView } from "../core/summary/settleView";
export { settleView, type SettleView };
import { el } from "../../../../platform/web/src/ui/sheet";

const fmt = (n: number) => (n < 0 ? "-¥" : "¥") + Math.abs(Math.round(n)).toLocaleString("en-US");

export class SettleDom {
  constructor(
    private onDone: () => void,
    private onShare?: (v: SettleView) => void,
  ) {}

  render(root: HTMLElement, v: SettleView) {
    // 标题里的晚数用像素数字字体单独画（展示字体的数字和空格太窄，「第1晚」会挤在一起）
    const h2 = el("h2", "");
    for (const part of v.head.split(/(\d+)/)) {
      if (/^\d+$/.test(part)) h2.append(el("span", "head-n", part));
      else if (part) h2.append(part.trim() === "" ? " " : part);
    }
    root.append(h2, el("p", "sub", v.sub));
    const ledger = el("div", "ledger reveal");
    for (const [label, value, cls] of v.rows) {
      ledger.append(el("span", "", label), el("span", cls, value));
    }
    ledger.append(el("span", "tot", "今晚净赚"), el("span", "tot " + (v.totNeg ? "negc" : "pos"), v.tot));
    root.append(ledger);
    if (v.costNote) root.append(el("p", "sub settle-cost-note", v.costNote));

    root.append(el("h3", "", "司机"));
    const d = v.drivers;
    root.append(
      el(
        "p",
        "sub",
        d.count === 0
          ? "今晚没有司机出工。"
          : `${d.count} 人出工，人均到手 ${d.avgEarn}${d.tiredCount ? `，${d.tiredCount} 人累坏了` : ""}。`,
      ),
    );

    if (v.notes.length) {
      const ul = el("ul", "notes");
      for (const n of v.notes) ul.append(el("li", "", n));
      root.append(ul);
    }

    // 江城晚报雏形（W4/DS-218）：今晚的事故和官司结果
    if (v.paper.length) {
      const paper = el("div", "paper");
      paper.append(el("h3", "paper-name", "江城晚报"));
      const ul = el("ul", "paper-list");
      for (const line of v.paper) ul.append(el("li", "", line));
      paper.append(ul);
      root.append(paper);
    }

    const ch = el("div", "choice");
    const btn = el("button", "btn", v.button);
    btn.addEventListener("click", () => this.onDone());
    ch.append(btn);
    if (this.onShare) {
      const shareBtn = el("button", "ghost", "分享战绩");
      shareBtn.addEventListener("click", () => this.onShare?.(v));
      ch.append(shareBtn);
    }
    root.append(ch);
    root.scrollTop = 0;
  }
}
