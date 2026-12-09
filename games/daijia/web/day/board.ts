import type { State } from "../core/api/gen";
import type { ReportView } from "../core/district/types";
import { el } from "../../../../platform/web/src/ui/sheet";
import { unlockCh } from "./manage";
import {
  effectiveFarePlan,
  farePlanExamples,
  fareTierText,
  incomeMult,
  nightFixedCost,
  summarizeTiers,
  type Tables,
} from "../core/day/tables";
import { SEASON_NAMES } from "../core/day/date";
import { dayBundle } from "../core/day/dayInfo";

/** 成长名号（D11）：按司机数和全城份额取满足门槛的最后一档；只展示，不影响玩法。 */
export function titleOf(st: State, tables: Tables): string {
  const tiers = tables.titles;
  const hit = [...tiers].reverse().find((t) => st.drivers.length >= t.minDrivers && st.playerShare >= t.minShare);
  return hit?.n ?? tiers[0]?.n ?? "个体户";
}

const fmt = (n: number) => (n < 0 ? "-¥" : "¥") + Math.abs(Math.round(n)).toLocaleString("en-US");

export interface BoardEventView {
  title: string;
  text: string;
  options: [string, string];
}

export interface BoardView {
  companyName: string;
  charges: number;
  chargesMax: number;
  cash: string;
  cashNeg: boolean;
  rating: string;
  mult: string;
  dayLabel: string;
  /** 要处理：被抢战报 + 待拍板的早上卡片 */
  stolenReports: ReportView[];
  pendingCard: BoardEventView | null;
  /** 已开放的运营活动（未开放的不显示） */
  ops: { key: string; n: string; d: string; feeText: string; on: boolean }[];
  fixedCost: number;
  /** 定价与抽成（看板经营决策，非采购） */
  prices: { i: number; n: string; active: boolean; shortText: string; longText: string }[];
  fareExampleText: string;
  takes: { i: number; n: string; active: boolean; disabled: boolean }[];
  /** 章头（历史线任务 8）：第 N 章 · 章名；评级目标逐行；成长名号。 */
  chapterName: string;
  chapterGoals: string[];
  title: string;
  forecast: {
    when: string;
    wx: string;
    volume: string;
    hot: string;
    staffHint: string;
  };
  /** 司机等级分布与规则说明 */
  tierDist: {
    summary: string;
    note: string;
  };
  /** 底部固定操作区 */
  batchCount: number;
  canBatch: boolean;
}

export function boardView(
  st: State,
  tables: Tables,
  opts: {
    companyName: string | null;
    charges: number;
    stolenReports: ReportView[];
    pendingCard?: BoardEventView | null;
  },
): BoardView {
  const chDef = st.ch < tables.chapters.length ? tables.chapters[st.ch] : null;
  const day = dayBundle().view;
  const wxN = tables.weather[day.info.weather]?.n ?? "晴";
  const seaN = SEASON_NAMES[day.info.season] ?? "";
  const wxMeta = tables.weather[day.info.weather]?.tip ?? "正常";

  const ops = tables.ops
    .filter((o) => st.ch + 1 >= unlockCh(tables, "ops", o.key))
    .map((o) => ({
      key: o.key,
      n: o.n,
      d: o.d,
      feeText: o.fixed ? `¥${o.fixed}/晚` : o.cost ?? "按单计费",
      on: !!st.ops[o.key],
    }));

  // 历史线任务 8：章头是「第 N 章 · 章名」，评级目标逐行列（指标名 + 门槛）；时间窗走完换章
  const cmpText = (c: "lt" | "gt") => (c === "lt" ? "低于" : "高于");
  const goalRows: string[] = (chDef?.goals ?? []).map(
    (g) => `${tables.metrics[g.metric]?.n ?? g.metric} ${cmpText(g.cmp)} ${g.metric === "rating" ? g.v.toFixed(1) : g.v}`,
  );

  const needDrivers = Math.max(4, Math.min(12, Math.round(4 + st.users / 250)));
  const staffHint =
    st.drivers.length < needDrivers
      ? `司机 ${st.drivers.length} 人，大概要 ${needDrivers} 人`
      : `司机 ${st.drivers.length} 人，人手够用`;
  const tierStats = summarizeTiers(st.drivers, tables.tiers);

  // 改版：批量跑不再以买了智能派单为条件，只看储备 >= 2（rw-spec §12）
  const canBatch = opts.charges >= 2;
  const batchCount = Math.min(opts.charges, 5);

  return {
    companyName: (opts.companyName ?? "").trim() || "夜鹰代驾",
    charges: opts.charges,
    chargesMax: tables.charges.cap,
    cash: fmt(st.cash),
    cashNeg: st.cash < 0,
    rating: `★${(st.rating / 10).toFixed(2)}`,
    mult: `×${incomeMult(st, tables.owlShare).toFixed(2)}`,
    dayLabel: `第${st.day}晚`,
    stolenReports: opts.stolenReports,
    pendingCard: opts.pendingCard ?? null,
    ops,
    fixedCost: nightFixedCost(st, tables),
    prices: tables.farePlans.map((p, i) => {
      const ex = farePlanExamples(p, tables);
      return { i, n: p.n, active: st.farePlan === i, shortText: ex.shortText, longText: ex.longText };
    }),
    fareExampleText: (() => {
      const plan = effectiveFarePlan(st, tables);
      const ex = farePlanExamples(plan, tables);
      return `${fareTierText(plan, tables)} · 示例：${ex.shortText} / ${ex.longText}`;
    })(),
    takes: tables.takes.map((t, i) => ({
      i,
      n: t.n,
      active: st.take === i,
      disabled: i === 0 && st.day > tables.freeDays,
    })),
    chapterName: chDef ? `第 ${chDef.n} 章 · ${chDef.t}` : tables.freePlay.t,
    chapterGoals: goalRows,
    title: titleOf(st, tables),
    forecast: {
      when: day.name ? `${day.date} · ${day.name}` : day.date,
      wx: `${seaN} · ${wxN} ${day.info.temp[0]}–${day.info.temp[1]}°`,
      volume: wxMeta,
      hot: "酒吧街 / 餐饮街",
      staffHint,
    },
    tierDist: {
      summary: tierStats.summary,
      note: "高等级派单优先；黄金以上可接 VIP 与长途单，可按等级分档设抽成。",
    },
    batchCount,
    canBatch,
  };
}

export interface BoardHandlers {
  onSettings: () => void;
  onCounterAttack: (report: ReportView) => void;
  onCardChoice: (choice: number) => void;
  onToggleOp: (key: string) => void;
  onSetPrice: (i: number) => void;
  onSetTake: (i: number) => void;
  onGoProcure: () => void;
  onStartNight: () => void;
  onBatchNight: (n: number) => void;
}

/** 经营看板 DOM：严禁放任何购买、招人、培训按钮，仅保留看板与决策。 */
export class BoardDom {
  constructor(private handlers: BoardHandlers) {}

  render(root: HTMLElement, v: BoardView): void {
    root.replaceChildren();

    // 1. 顶栏（两行）
    const top = el("div", "board-top");
    const r1 = el("div", "board-r1");
    const titleGrp = el("div", "board-brand");
    titleGrp.append(
      el("span", "board-cname", v.companyName),
      el("span", "board-lv", v.title),
    );
    const rightGrp = el("div", "board-acts");
    rightGrp.append(el("span", "board-charges", `储备 ${v.charges}/${v.chargesMax}`));
    const setBtn = el("button", "mini board-settings", "设置");
    setBtn.type = "button";
    setBtn.addEventListener("click", () => this.handlers.onSettings());
    rightGrp.append(setBtn);
    r1.append(titleGrp, rightGrp);

    const r2 = el("div", "board-r2");
    const cashEl = el("span", "num " + (v.cashNeg ? "negc" : "pos"), v.cash);
    r2.append(
      cashEl,
      el("span", "num board-rate", v.rating),
      el("span", "num board-mult", `倍率 ${v.mult}`),
      el("span", "sub", v.dayLabel),
    );
    top.append(r1, r2);
    root.append(top);

    // 2. 要处理（没有事时整块隐藏）
    const urgentCount = v.stolenReports.length + (v.pendingCard ? 1 : 0);
    if (urgentCount > 0) {
      const sec = el("section", "board-sec board-urgent");
      const hd = el("div", "board-hd");
      const title = el("h3", "", "要处理");
      const badge = el("span", "urgent-badge", String(urgentCount));
      hd.append(title, badge);
      sec.append(hd);

      for (const rep of v.stolenReports) {
        const card = el("div", "urgent-row stolen");
        card.append(el("span", "", `${rep.slotName}被${rep.attackerName}抢走了`));
        const act = el("button", "mini danger", "抢回来");
        act.type = "button";
        act.addEventListener("click", () => this.handlers.onCounterAttack(rep));
        card.append(act);
        sec.append(card);
      }

      if (v.pendingCard) {
        const card = el("div", "urgent-row event");
        card.append(
          el("b", "", v.pendingCard.title),
          el("span", "sub", v.pendingCard.text),
        );
        const btns = el("div", "row2");
        v.pendingCard.options.forEach((lbl, idx) => {
          const b = el("button", idx === 0 ? "btn" : "ghost", lbl);
          b.type = "button";
          b.addEventListener("click", () => this.handlers.onCardChoice(idx));
          btns.append(b);
        });
        card.append(btns);
        sec.append(card);
      }
      root.append(sec);
    }

    // 3. 运营活动（仅显示已开放）
    const opsSec = el("section", "board-sec");
    const opsHd = el("div", "board-hd");
    opsHd.append(
      el("h3", "", "运营活动"),
      el("span", "sub", `今晚固定开销 ${fmt(v.fixedCost)}`),
    );
    opsSec.append(opsHd);

    if (v.ops.length === 0) {
      opsSec.append(el("p", "sub", "第 2 章起逐步解锁各类运营活动。"));
    } else {
      const list = el("div", "board-ops");
      for (const op of v.ops) {
        const row = el("div", "op-row");
        const info = el("div", "op-info");
        info.append(el("b", "", op.n), el("span", "sub", `${op.d}（${op.feeText}）`));
        const tog = el("button", "tog" + (op.on ? " on" : ""), op.on ? "已开" : "关闭");
        tog.type = "button";
        tog.addEventListener("click", () => this.handlers.onToggleOp(op.key));
        row.append(info, tog);
        list.append(row);
      }
      opsSec.append(list);
    }

    // 价格方案与抽成调节（非购买）
    const strat = el("div", "board-strat");
    const pRow = el("div", "row2");
    pRow.append(el("span", "sub", "价格方案"));
    const pBtns = el("div", "seg");
    for (const p of v.prices) {
      const b = el("button", "mini" + (p.active ? " on" : ""), p.n);
      b.type = "button";
      b.dataset.action = "set-fare-plan";
      b.dataset.plan = String(p.i);
      b.addEventListener("click", () => this.handlers.onSetPrice(p.i));
      pBtns.append(b);
    }
    pRow.append(pBtns, el("span", "sub", v.fareExampleText));

    const tRow = el("div", "row2");
    tRow.append(el("span", "sub", "抽成"));
    const tBtns = el("div", "seg");
    for (const t of v.takes) {
      const b = el("button", "mini" + (t.active ? " on" : ""), t.n);
      b.type = "button";
      b.disabled = t.disabled;
      b.addEventListener("click", () => this.handlers.onSetTake(t.i));
      tBtns.append(b);
    }
    tRow.append(tBtns);
    strat.append(pRow, tRow);
    opsSec.append(strat);
    root.append(opsSec);

    // 4. 判断
    const judgeSec = el("section", "board-sec");
    judgeSec.append(el("h3", "", "判断"));
    const goalBox = el("div", "fc hol");
    goalBox.append(el("b", "", v.chapterName));
    for (const g of v.chapterGoals) goalBox.append(el("span", "", g));
    if (!v.chapterGoals.length) goalBox.append(el("span", "", "自由经营，没有评级目标。"));
    judgeSec.append(goalBox);

    const fcBox = el("div", "fc");
    fcBox.append(
      el("b", "", `明晚预报 · ${v.forecast.when}`),
      el("span", "sub", `${v.forecast.wx} · 单量：${v.forecast.volume} · 热点：${v.forecast.hot}`),
    );
    const staffRow = el("div", "row2");
    staffRow.append(el("span", "", v.forecast.staffHint));
    const goProcure = el("button", "mini go-procure", "去招人");
    goProcure.type = "button";
    goProcure.addEventListener("click", () => this.handlers.onGoProcure());
    staffRow.append(goProcure);
    fcBox.append(staffRow);
    judgeSec.append(fcBox);

    const tierBox = el("div", "fc board-tier-box");
    tierBox.append(
      el("b", "", "司机等级分布"),
      el("span", "board-tier-dist", v.tierDist.summary),
      el("span", "sub board-tier-note", v.tierDist.note),
    );
    judgeSec.append(tierBox);
    root.append(judgeSec);

    // 5. 底部操作区
    const foot = el("div", "board-foot");
    const actRow = el("div", "row2");
    const startBtn = el("button", "btn start-night", "开始今晚（用 1 晚储备）");
    startBtn.type = "button";
    startBtn.addEventListener("click", () => this.handlers.onStartNight());
    actRow.append(startBtn);

    if (v.canBatch) {
      const batchBtn = el("button", "ghost batch-night", `一次跑完 ${v.batchCount} 晚（拍板全按默认）`);
      batchBtn.type = "button";
      batchBtn.addEventListener("click", () => this.handlers.onBatchNight(v.batchCount));
      actRow.append(batchBtn);
    }
    foot.append(actRow, el("p", "sub board-warn", "开车不玩，接单不玩"));
    root.append(foot);
  }
}
