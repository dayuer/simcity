// 早晨的卡片：晨间经营卡、章节开场、复盘卡、BUFF 三选一（原型的 showCard /
// showChapterIntro / showReview / showBuffPick，画在弹窗 #sheet 里）。
// 视图模型是纯函数，已搬到 core/day/morningView.ts；这里只剩 DOM 画法（MorningDom），并重新导出视图函数。

import { morningView, type CardView } from "../core/day/morningView";
import { el } from "../../../../platform/web/src/ui/sheet";

export { morningView };
export type { CardView };

/** 把卡片画到弹窗上。onPick 是选项回调（choice 0/1，开场/复盘/章节开场只有 0）。 */
export class MorningDom {
  constructor(
    private handlers: {
      onPick: (choice: number) => void;
      onBuff: (i: number) => void;
      onShare?: (v: CardView) => void;
    },
  ) {}

  render(root: HTMLElement, v: CardView) {
    root.append(el("p", "sub", v.sub), el("h2", "", v.title));
    if (v.text) root.append(el("p", "", v.text));

    if (v.metrics) {
      const rev = el("div", "review");
      for (const m of v.metrics) {
        const row = el("div", "mrow");
        row.append(el("b", "", m.n), el("span", "num", m.v));
        const metTxt = m.met === undefined ? "" : m.met ? "（达成）" : "（没达成）";
        row.append(el("span", "sub", m.d + metTxt + (m.prev ? ` 上一章是 ${m.prev}。` : "")));
        rev.append(row);
      }
      root.append(rev);
    }
    if (v.goalBox) {
      const fc = el("div", "fc hol");
      fc.append(el("b", "", "这一章的目标"), el("span", "", v.goalBox));
      root.append(fc);
    }
    if (v.lesson) {
      const fc = el("div", "fc hol");
      fc.append(el("b", "", "这一章教的事"), el("span", "", v.lesson));
      root.append(fc);
    }
    if (v.opBox) {
      const fc = el("div", "fc");
      fc.append(el("b", "", v.opBox.n), el("span", "", v.opBox.d));
      root.append(fc);
    }

    if (v.buffs) {
      const ups = el("div", "ups buffs");
      v.buffs.forEach((b, i) => {
        const btn = el("button", "up");
        btn.append(el("b", "", b.n), el("span", "", b.d), el("em", "", b.layers ? `已有 ${b.layers} 层` : "新"));
        btn.addEventListener("click", () => this.handlers.onBuff(i));
        ups.append(btn);
      });
      root.append(ups);
    } else if (v.options) {
      const ch = el("div", "choice");
      v.options.forEach((label, i) => {
        const b = el("button", i === 0 ? "btn" : "ghost", label);
        b.addEventListener("click", () => this.handlers.onPick(i));
        ch.append(b);
      });
      if (v.kind === "review" && this.handlers.onShare) {
        const shareBtn = el("button", "ghost", "分享复盘卡");
        shareBtn.addEventListener("click", () => this.handlers.onShare?.(v));
        ch.append(shareBtn);
      }
      root.append(ch);
      if (v.opBox) root.append(el("p", "sub", "以后可以在经营页的“运营手段”里随时开关。"));
    }
    root.scrollTop = 0;
  }
}
