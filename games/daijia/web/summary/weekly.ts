import type { State } from "../core/api/gen";
import { el } from "../../../../platform/web/src/ui/sheet";

export interface WeeklyReportView {
  week: number;
  head: string;
  sub: string;
  rows: [string, string, string][];
  shareNote: string;
  highlights: string[];
  driverMood: string;
  nextHint: string;
}

function buildNextWeekForecast(st: State, nextWeek: number): string {
  const hints: string[] = [];
  if (nextWeek === 8) {
    hints.push("预警：万象出行大平台下周一正式进城砸补贴，散客单预计承压 20–40%，注意稳住老司机与商户。");
  } else if (nextWeek === 12) {
    hints.push("转机：万象出行补贴下周退潮、平台抽成上调，散客与商户将开始回流。");
  }
  // 节日提醒不再用 52 周年历：有 wasm 的调用方把下一个节日放进 nextHint（O2O 第 2 步）。
  if ((st.lawsuits ?? []).length > 0) {
    const nextCourt = st.lawsuits[0]!;
    const daysLeft = Math.max(1, nextCourt.verdictDay - st.day);
    hints.push(`官司提醒：${nextCourt.driver}涉诉案预计约 ${daysLeft} 天后出判决。`);
  }
  if (hints.length === 0) {
    hints.push("下周城市代驾渗透率稳步微升，注意周五、周六深夜酒吧街与夜宵街高峰运力。");
  }
  return hints.join(" ");
}

function buildDriverMood(st: State): string {
  const n = st.drivers.length;
  if (n === 0) return "小周：车队暂时没人手了，赶紧招几位司机撑场面。";
  const avgMorale = Math.round(st.drivers.reduce((s, d) => s + d.morale, 0) / n);
  const discontent = st.drivers.filter((d) => d.discontent > 0 || d.morale < 45).length;
  const praises = st.weeklyPraises ?? 0;
  const complaints = st.weeklyComplaints ?? 0;
  const zhou = st.memories?.zhou;
  const zhouNote = zhou?.lastNote ? `（小周记着：${zhou.lastNote}）` : "";

  let mood = `在队 ${n} 人 · 平均士气 ${avgMorale}`;
  if (discontent > 0) {
    mood += ` · ${discontent} 人心里有怨气`;
  } else if (avgMorale >= 75) {
    mood += " · 全队干劲十足";
  } else {
    mood += " · 情绪整体平稳";
  }
  if (praises > 0 || complaints > 0) {
    mood += `（本周被夸 ${praises} 次，客诉 ${complaints} 起）`;
  }
  return `${mood}${zhouNote}`;
}

export function weeklyReportView(opts: {
  week: number;
  orders: number;
  revenue: number;
  prevOrders?: number | null;
  prevRevenue?: number | null;
  highlights?: string[];
  nextHint?: string;
  state?: State;
}): WeeklyReportView {
  const ordDelta =
    opts.prevOrders !== undefined && opts.prevOrders !== null
      ? `（较上周 ${opts.orders - opts.prevOrders >= 0 ? "+" : ""}${opts.orders - opts.prevOrders}）`
      : "（首周）";
  const revDelta =
    opts.prevRevenue !== undefined && opts.prevRevenue !== null
      ? `（较上周 ${opts.revenue - opts.prevRevenue >= 0 ? "+" : ""}¥${Math.round(opts.revenue - opts.prevRevenue).toLocaleString("en-US")}）`
      : "";

  const st = opts.state;
  if (!st) {
    return {
      week: opts.week,
      head: `第 ${opts.week} 周 周报`,
      sub: "周日收工 · 自然周经营小结",
      rows: [
        ["本周完成单量", `${opts.orders} 单${ordDelta}`, ""],
        ["本周总营收", `¥${Math.round(opts.revenue).toLocaleString("en-US")}${revDelta}`, "pos"],
        ["全城单量份额", "占位（待同城对手上线）", ""],
      ],
      shareNote: "份额目标：全城第一并连续保持 4 周（W5 对手上线后开启真实排名）。",
      highlights: opts.highlights ?? [],
      driverMood: "车队情绪平稳，下周继续稳扎稳打。",
      nextHint: opts.nextHint ?? "下周城市代驾渗透率继续小幅上升，注意周五周六深夜高峰运力。",
    };
  }

  const sharePct = (st.playerShare * 100).toFixed(1);
  const deltaPct = ((st.playerShare - st.playerPrevShare) * 100).toFixed(1);
  const deltaSign = st.playerShare >= st.playerPrevShare ? "+" : "";
  const activeRivals = (st.rivals ?? []).filter((r) => !r.acquired);
  const rank = 1 + activeRivals.filter((r) => r.share > st.playerShare).length;
  const leaderShare = activeRivals.reduce((m, r) => Math.max(m, r.share), st.playerShare);
  const rivalSummary = activeRivals
    .map((r) => `${r.name} ${(r.share * 100).toFixed(1)}%`)
    .join(" · ");

  const shareNote =
    rank === 1
      ? `全城第 1 名（同城对手：${rivalSummary || "已全部吞并"}）`
      : `全城第 ${rank} 名（距榜首差 ${((leaderShare - st.playerShare) * 100).toFixed(1)}% · ${rivalSummary}）`;

  const highlights = [...(opts.highlights ?? [])];
  if (highlights.length === 0) {
    highlights.push("本周江城夜场整体平稳，按部就班跑单蓄力。");
  }

  return {
    week: opts.week,
    head: `第 ${opts.week} 周 完整周报`,
    sub: "调度员小周呈报 · 周日收工总结",
    rows: [
      ["本周完成单量", `${opts.orders} 单${ordDelta}`, ""],
      ["本周总营收", `¥${Math.round(opts.revenue).toLocaleString("en-US")}${revDelta}`, "pos"],
      [
        "全城单量份额",
        `${sharePct}%（${deltaSign}${deltaPct}%）`,
        st.playerShare >= st.playerPrevShare ? "pos" : "neg",
      ],
      ["全城排名", `第 ${rank} 名`, rank === 1 ? "pos" : ""],
    ],
    shareNote,
    highlights,
    driverMood: buildDriverMood(st),
    nextHint: opts.nextHint ?? buildNextWeekForecast(st, opts.week + 1),
  };
}

export function renderWeeklyReport(root: HTMLElement, v: WeeklyReportView, onClose: () => void): void {
  root.replaceChildren();
  root.append(el("h2", "", v.head), el("p", "sub", v.sub));

  const ledger = el("div", "ledger reveal");
  for (const [label, value, cls] of v.rows) {
    ledger.append(el("span", "", label), el("span", cls, value));
  }
  root.append(ledger, el("p", "sub", v.shareNote));

  if (v.highlights.length > 0) {
    const sec = el("div", "weekly-sec");
    sec.append(el("div", "weekly-sec-title", "本周大事"));
    const ul = el("ul", "weekly-list");
    for (const item of v.highlights) {
      ul.append(el("li", "", item));
    }
    sec.append(ul);
    root.append(sec);
  }

  const moodSec = el("div", "weekly-sec");
  moodSec.append(el("div", "weekly-sec-title", "司机情绪"), el("p", "sub", v.driverMood));
  root.append(moodSec);

  const nextSec = el("div", "weekly-sec");
  nextSec.append(el("div", "weekly-sec-title", "下周预报"), el("p", "sub", v.nextHint));
  root.append(nextSec);

  const ch = el("div", "choice");
  const btn = el("button", "btn", "开启新一周");
  btn.addEventListener("click", onClose);
  ch.append(btn);
  root.append(ch);
  root.scrollTop = 0;
}
