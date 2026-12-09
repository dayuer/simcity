import { el } from "../../../../platform/web/src/ui/sheet";
import { DISTRICT_LOCKED_TEXT } from "./gate";
import type { DistrictResp, ReportView, TurfView } from "../core/district/types";

const fmtY = (n: number) => (n < 0 ? "-¥" : "¥") + Math.abs(Math.round(n)).toLocaleString("en-US");

/** 在像素地图上方绘制 12 个商圈叠加层与右下角角标。 */
export function renderMapTurfOverlay(
  overlay: HTMLElement,
  opts: {
    unlocked: boolean;
    data: DistrictResp | null;
    myPlayerId: number | null;
    onSelectTurf: (turf: TurfView) => void;
  },
): void {
  overlay.replaceChildren();

  if (!opts.unlocked) {
    const badge = el("div", "turf-corner locked", DISTRICT_LOCKED_TEXT);
    overlay.append(badge);
    return;
  }

  const d = opts.data;
  if (!d) {
    overlay.append(el("div", "turf-corner", "加载片区中…"));
    return;
  }

  const grid = el("div", "turf-grid-overlay");
  let ownedCount = 0;
  for (const t of d.turfs) {
    const isMine = opts.myPlayerId !== null && t.ownerId === opts.myPlayerId;
    const isOther = t.ownerId !== null && !isMine;
    if (isMine) ownedCount++;

    const cls = isMine ? "turf-box mine" : isOther ? "turf-box other" : "turf-box free";
    const box = el("button", cls);
    box.type = "button";
    const shortName = t.name.split("·")[0] ?? t.name;
    const ownerText = isMine ? "我的" : isOther ? t.ownerName ?? "他家" : "没人占";
    box.append(el("span", "turf-tag", `${shortName} · ${ownerText}`));
    box.addEventListener("click", () => opts.onSelectTurf(t));
    grid.append(box);
  }
  overlay.append(grid);

  const memberCount = d.earnedRank.length;
  const corner = el("div", "turf-corner", `地盘 ${ownedCount}/12 · 片区 ${memberCount} 家车队`);
  overlay.append(corner);
}

/** 渲染「排行」标签页（身家榜 + 本周积分榜）。 */
export function renderRankTab(
  root: HTMLElement,
  opts: {
    unlocked: boolean;
    data: DistrictResp | null;
    myPlayerId: number | null;
  },
): void {
  root.replaceChildren();
  root.append(el("h2", "", "片区排行"));
  if (!opts.unlocked) {
    root.append(el("p", "sub", DISTRICT_LOCKED_TEXT));
    return;
  }
  const d = opts.data;
  if (!d) {
    root.append(el("p", "sub", "正在加载片区排行…"));
    return;
  }

  const addBoard = (title: string, rows: DistrictResp["earnedRank"], fmtVal: (n: number) => string) => {
    const sec = el("section", "board-sec");
    sec.append(el("h3", "", title));
    const list = el("div", "roster");
    rows.forEach((r) => {
      const isMe = opts.myPlayerId === r.playerId;
      const row = el("div", "rrow" + (isMe ? " me" : ""));
      row.append(
        el("span", "num", `#${r.rank}`),
        el("span", "", `${r.companyName}${isMe ? "（我）" : ""}`),
        el("span", "outcome-tag", r.outcome ? `[${r.outcome}]` : ""),
        el("span", "num", fmtVal(r.score)),
      );
      list.append(row);
    });
    sec.append(list);
    root.append(sec);
  };

  addBoard("累计身家榜", d.earnedRank, fmtY);
  addBoard("本周地盘积分", d.seasonRank, (m) => `${m} 分钟`);
}

/** 渲染「战报」标签页（未读战报列表 + 抢回来 / 全部已读）。 */
export function renderReportsTab(
  root: HTMLElement,
  opts: {
    unlocked: boolean;
    reports: ReportView[];
    onCounterAttack: (r: ReportView) => void;
    onMarkAllRead: () => void;
  },
): void {
  root.replaceChildren();
  const hd = el("div", "board-hd");
  hd.append(el("h2", "", "战报"));
  if (opts.unlocked && opts.reports.length > 0) {
    const readAll = el("button", "mini", "全部已读");
    readAll.type = "button";
    readAll.addEventListener("click", () => opts.onMarkAllRead());
    hd.append(readAll);
  }
  root.append(hd);

  if (!opts.unlocked) {
    root.append(el("p", "sub", DISTRICT_LOCKED_TEXT));
    return;
  }
  if (opts.reports.length === 0) {
    root.append(el("p", "sub", "暂无未读战报。"));
    return;
  }

  const list = el("div", "board-ops");
  for (const r of opts.reports) {
    const card = el("div", "urgent-row " + (r.won ? "stolen" : ""));
    const msg = r.won
      ? `${r.slotName} 被 ${r.attackerName} 抢走了`
      : `${r.attackerName} 挑战 ${r.slotName}，被你守住了`;
    card.append(el("span", "", msg));
    if (r.won) {
      const btn = el("button", "mini danger", "抢回来");
      btn.type = "button";
      btn.addEventListener("click", () => opts.onCounterAttack(r));
      card.append(btn);
    }
    list.append(card);
  }
  root.append(list);
}
