// 地盘页与战报弹窗 DOM 渲染（全部使用 textContent，绝不拼 HTML）。

import { el } from "../../../../platform/web/src/ui/sheet";
import type { DistrictResp, RankEntry, ReportView, TurfView } from "../core/district/types";

export type DistrictTab = "turfs" | "earned" | "season" | "online";

const CATEGORY_LABEL: Record<string, string> = {
  core: "核心",
  sub: "次级",
  edge: "边缘",
};

const fmtY = (n: number) => (n < 0 ? "-¥" : "¥") + Math.abs(Math.round(n)).toLocaleString("en-US");

function fmtCountdown(msLeft: number): string {
  const sec = Math.max(0, Math.ceil(msLeft / 1000));
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

export interface DistrictSheetHandlers {
  onTab: (tab: DistrictTab) => void;
  onChallenge: (slot: number) => void;
  onRefresh: () => void;
  onClose: () => void;
}

export interface DistrictSheetRenderOpts {
  data: DistrictResp | null;
  myPlayerId: number | null;
  tokens: number;
  tab: DistrictTab;
  busySlot: number | null;
  notice: { text: string; ok: boolean } | null;
  wsState: string;
  nowMs?: number;
}

export class DistrictSheetDom {
  constructor(private handlers: DistrictSheetHandlers) {}

  render(root: HTMLElement, opts: DistrictSheetRenderOpts): void {
    root.replaceChildren();
    const now = opts.nowMs ?? Date.now();
    const d = opts.data;

    const headRow = el("div", "row2");
    headRow.append(
      el("h2", "", d ? `${d.district.cityName} · ${d.district.name}` : "片区地盘"),
    );
    const closeBtn = el("button", "ghost", "返回");
    closeBtn.addEventListener("click", () => this.handlers.onClose());
    headRow.append(closeBtn);
    root.append(headRow);

    if (!d) {
      root.append(el("p", "sub", "正在加载片区数据…"));
      return;
    }

    const meta = el(
      "p",
      "sub",
      `出车令 ${opts.tokens}/5 · 在线 ${d.online.length} 家${d.district.isMerged ? " · 已合区" : ""} · 同步:${opts.wsState === "open" ? "实时" : "重连中"}`,
    );
    root.append(meta);

    if (d.offseason) {
      root.append(el("div", "fc hol", "周日 22:00–24:00 休赛期，暂停挑战商圈"));
    }

    if (opts.notice) {
      const box = el("div", opts.notice.ok ? "fc" : "fc rv");
      box.append(el("b", "", opts.notice.text));
      root.append(box);
    }

    const tabs = el("div", "seg seg4");
    const defs: [DistrictTab, string, string][] = [
      ["turfs", "商圈", `${d.turfs.length}`],
      ["earned", "身家榜", `${d.earnedRank.length}`],
      ["season", "赛季榜", `${d.seasonRank.length}`],
      ["online", "在线", `${d.online.length}`],
    ];
    for (const [k, label, sub] of defs) {
      const b = el("button", opts.tab === k ? "on" : "");
      b.append(el("b", "", label), el("span", "", sub));
      b.addEventListener("click", () => this.handlers.onTab(k));
      tabs.append(b);
    }
    root.append(tabs);

    if (opts.tab === "turfs") {
      this.renderTurfs(root, d.turfs, opts, now);
    } else if (opts.tab === "earned") {
      this.renderRanks(root, d.earnedRank, opts.myPlayerId, (s) => fmtY(s));
    } else if (opts.tab === "season") {
      this.renderRanks(root, d.seasonRank, opts.myPlayerId, (s) => `${s} 分`);
    } else {
      this.renderOnline(root, d, opts.myPlayerId);
    }

    const foot = el("div", "row2");
    const refBtn = el("button", "ghost", "刷新片区");
    refBtn.addEventListener("click", () => this.handlers.onRefresh());
    foot.append(refBtn);
    root.append(foot);
  }

  private renderTurfs(
    root: HTMLElement,
    turfs: TurfView[],
    opts: DistrictSheetRenderOpts,
    now: number,
  ): void {
    const grid = el("div", "dgrid");
    for (const t of turfs) {
      const mine = opts.myPlayerId !== null && t.ownerId === opts.myPlayerId;
      const shielded = t.shieldUntil !== null && t.shieldUntil > now;
      const card = el("div", "up" + (mine ? " own" : ""));
      card.dataset.slot = String(t.slot);

      const cat = CATEGORY_LABEL[t.category] ?? t.category;
      card.append(el("b", "", `${t.name}`));
      const ownerLine = mine
        ? "归属：我方车队"
        : t.ownerName
          ? `归属：${t.ownerName}`
          : "归属：无主空地";
      card.append(el("span", "", `${cat} · ${ownerLine}`));

      if (mine) {
        card.append(el("em", "", shielded ? `保护中 ${fmtCountdown(t.shieldUntil! - now)}` : "已占领"));
      } else if (shielded) {
        const btn = el("button", "mini", `保护 ${fmtCountdown(t.shieldUntil! - now)}`) as HTMLButtonElement;
        btn.disabled = true;
        card.append(btn);
      } else {
        const label = opts.busySlot === t.slot ? "挑战中…" : t.ownerId === null ? "占领" : "抢夺";
        const btn = el("button", "mini", label) as HTMLButtonElement;
        btn.disabled = opts.data?.offseason || opts.busySlot !== null;
        btn.addEventListener("click", () => this.handlers.onChallenge(t.slot));
        card.append(btn);
      }
      grid.append(card);
    }
    root.append(grid);
  }

  private renderRanks(
    root: HTMLElement,
    entries: RankEntry[],
    myPlayerId: number | null,
    fmtScore: (score: number) => string,
  ): void {
    if (entries.length === 0) {
      root.append(el("p", "empty", "暂无上榜车队"));
      return;
    }
    const list = el("div", "roster");
    for (const r of entries) {
      const mine = myPlayerId !== null && r.playerId === myPlayerId;
      const row = el("div", "rrow" + (mine ? " pos" : ""));
      row.append(
        el("span", "num", `#${r.rank}`),
        el("span", "", mine ? "我方" : ""),
        el("span", "", r.companyName),
        el("span", "outcome-tag", r.outcome ? `[${r.outcome}]` : ""),
        el("span", "num", fmtScore(r.score)),
      );
      list.append(row);
    }
    root.append(list);
  }

  private renderOnline(root: HTMLElement, d: DistrictResp, myPlayerId: number | null): void {
    if (d.online.length === 0) {
      root.append(el("p", "empty", "当前没有其他在线车队"));
      return;
    }
    const list = el("div", "roster");
    for (const p of d.online) {
      const mine = myPlayerId !== null && p.playerId === myPlayerId;
      const row = el("div", "rrow" + (mine ? " pos" : ""));
      row.append(
        el("span", "num", `Lv.${p.level}`),
        el("span", "", mine ? "我方" : "在线"),
        el("span", "", p.companyName),
        el("span", "num", `${p.slots.length} 地盘`),
      );
      list.append(row);
    }
    root.append(list);
  }
}

export interface ReportModalHandlers {
  onCounterAttack: (report: ReportView) => void;
  onDismiss: (report: ReportView) => void;
}

export class ReportModalDom {
  constructor(private handlers: ReportModalHandlers) {}

  render(
    root: HTMLElement,
    report: ReportView,
    totalCount: number,
    busy = false,
    errorText: string | null = null,
  ): void {
    root.replaceChildren();
    root.append(el("p", "sub", totalCount > 1 ? `战报（还有 ${totalCount - 1} 条未读）` : "最新战报"));
    root.append(el("h2", "", report.won ? `${report.slotName} 被抢走了` : `成功守住 ${report.slotName}`));

    const desc = report.won
      ? `${report.attackerName} 向你的「${report.slotName}」发起挑战并夺走了地盘。`
      : `${report.attackerName} 试图抢夺你的「${report.slotName}」，但被你的车队击退。`;
    root.append(el("p", "", desc));

    if (errorText) {
      const errBox = el("div", "fc rv");
      errBox.append(el("b", "", errorText));
      root.append(errBox);
    }

    const actions = el("div", "choice");
    const fightBtn = el("button", "btn", busy ? "发起挑战中…" : "抢回来") as HTMLButtonElement;
    fightBtn.disabled = busy;
    fightBtn.addEventListener("click", () => this.handlers.onCounterAttack(report));

    const okBtn = el("button", "ghost", "知道了") as HTMLButtonElement;
    okBtn.disabled = busy;
    okBtn.addEventListener("click", () => this.handlers.onDismiss(report));

    actions.append(fightBtn, okBtn);
    root.append(actions);
  }
}
