// 经营页（原型的 showManage，画在弹窗 #sheet 里）。
// 视图是纯函数（manageView），ManageDom 按原型的 DOM 结构画出来。

import type { State } from "../core/api/gen";
import {
  DOW, farePlanExamples, hireCostOf, incomeMult, milestoneAt, nightFixedCost,
  type Tables,
} from "../core/day/tables";
import { SEASON_NAMES } from "../core/day/date";
import { dayBundle } from "../core/day/dayInfo";
import { el } from "../../../../platform/web/src/ui/sheet";
import { unlockCh, unlockDay, dayOfChapter, lockStageTxt, UNLOCK_DAY } from "../core/day/unlock";

const fmt = (n: number) => (n < 0 ? "-¥" : "¥") + Math.abs(Math.round(n)).toLocaleString("en-US");

export { unlockCh, unlockDay, dayOfChapter, lockStageTxt, UNLOCK_DAY };

export interface OpView {
  key: string;
  cat: string;
  n: string;
  d: string;
  on: boolean;
  /** 没到章节。 */
  shut: boolean;
  /** 到章节了但口碑不够。 */
  lock: boolean;
  lockCh: number;
  em: string;
}

export interface UpView {
  key: string;
  n: string;
  d: string;
  own: boolean;
  shut: boolean;
  can: boolean;
  em: string;
}

export interface ManageView {
  first: boolean;
  head: { cash: number; users: number; rating: number; day: number; dow: string; weekend: boolean };
  chapterBox: { n: number; t: string; goals: string[] } | null;
  mult: number;
  milestone: { next: string; now: number };
  buffChips: string[];
  forecast: { seasonN: string; wxN: string; wxD: string; temp: [number, number]; tip: string; dem: number; note: string; nextHol: string | null };
  biz: { name: string; k: number }[];
  holiday: { n: string; tip: string; dem: number } | null;
  drivers: { name: string; stars: number; morale: number; canTrain: boolean }[];
  hireCost: number;
  canHire: boolean;
  prices: { n: string; d: string; on: boolean }[];
  takes: { n: string; d: string; on: boolean; dis: boolean }[];
  takeNote: string;
  ads: { left: number; open: boolean; can: boolean };
  ops: OpView[];
  ups: UpView[];
  autoNote: string;
}

/** 经营页视图（纯函数）。日历信息来自 wasm 的 day_info_json（白天阶段由 main.ts 装进 dayBundle）。 */
export function manageView(st: State, tables: Tables, first: boolean): ManageView {
  const chDef = st.ch < tables.chapters.length ? tables.chapters[st.ch] : null;
  const bundle = dayBundle();
  const day = bundle.view;
  const nextHol = bundle.nextHol;
  const wxd = tables.weather[day.info.weather] ?? { n: "晴", dem: 1.0, tip: "路况好。", zone: {} };
  const seaN = SEASON_NAMES[day.info.season] ?? "";
  const biz = tables.venueNames.map(([z, name]) => ({
    name,
    k: day.zone[z] ?? 1,
  }));
  const hireCost = hireCostOf(st.take, tables);
  const adsOpen = st.day >= dayOfChapter(2);

  const ops: OpView[] = tables.ops.map((o) => {
    const on = !!st.ops[o.key];
    const reqCh = unlockCh(tables, "ops", o.key);
    const shut = st.ch + 1 < reqCh;
    const lock = !on && !shut && o.minRate != null && st.rating / 10 < o.minRate;
    const em = shut
      ? lockStageTxt(reqCh)
      : on
        ? "已开启 · 点击关闭"
        : lock
          ? `要口碑 ★${o.minRate}`
          : o.fixed
            ? `¥${o.fixed}/晚`
            : o.cost ?? "";
    return { key: o.key, cat: o.cat, n: o.n, d: o.d, on, shut, lock, lockCh: reqCh, em };
  });

  const ups: UpView[] = tables.ups.map((u) => {
    const own = !!(st.up as unknown as Record<string, boolean>)[u.key];
    const reqCh = unlockCh(tables, "ups", u.key);
    const shut = st.ch + 1 < reqCh;
    const can = !own && !shut && st.cash >= u.cost;
    const em = own ? "已拥有" : shut ? lockStageTxt(reqCh) : fmt(u.cost);
    return { key: u.key, n: u.n, d: u.d, own, shut, can, em };
  });

  return {
    first,
    head: {
      cash: st.cash, users: st.users, rating: st.rating / 10, day: st.day,
      dow: DOW[day.info.weekday] ?? "", weekend: day.demandDow >= 5,
    },
    chapterBox: chDef
      ? {
          n: chDef.n,
          t: chDef.t,
          goals: chDef.goals.map((g) => `${tables.metrics[g.metric]?.n ?? g.metric} ${g.cmp === "lt" ? "低于" : "高于"} ${g.v}`),
        }
      : null,
    mult: incomeMult(st, tables.owlShare),
    milestone: { next: fmt(milestoneAt(tables, st.msIdx)), now: st.earned },
    buffChips: Object.entries(st.buffs).map(([k, v]) => {
      const b = tables.buffs.find((x) => x.k === k);
      return `${b?.n ?? k}${v > 1 ? " ×" + v : ""}`;
    }),
    forecast: {
      seasonN: seaN, wxN: wxd.n, wxD: wxd.tip,
      temp: day.info.temp, tip: wxd.tip, dem: wxd.dem,
      note: (day.tip ? day.tip + " " : "") + (nextHol ? `下一个节日：第 ${nextHol.day} 晚 ${nextHol.name}。` : ""),
      nextHol: nextHol ? `第 ${nextHol.day} 晚 ${nextHol.name}` : null,
    },
    biz,
    holiday: day.name ? { n: day.name, tip: day.tip ?? "", dem: day.holDem } : null,
    drivers: st.drivers.map((d) => ({
      name: d.name, stars: d.stars, morale: d.morale,
      canTrain: d.stars < 4.95 && st.cash >= 300,
    })),
    hireCost,
    canHire: st.cash >= hireCost, // 招人不设上限（v13）
    prices: tables.farePlans.map((p, i) => {
      const ex = farePlanExamples(p, tables);
      return { n: p.n, d: `起步 ¥${p.base.join("/")} · ${ex.shortText} · ${ex.longText}`, on: st.farePlan === i };
    }),
    takes: tables.takes.map((t, i) => ({
      n: t.n, d: t.d, on: st.take === i, dis: i === 0 && st.day > tables.freeDays,
    })),
    takeNote:
      (st.take === 0 && st.day > tables.freeDays ? "开业免佣期结束了，抽成自动改成 10%。" : "") +
      `司机每单另交 ¥${tables.infoFee} 信息费。` +
      (st.take === 0 ? `免佣期招人只要 ¥200，还剩 ${Math.max(0, tables.freeDays - st.day + 1)} 晚。` : ""),
    ads: {
      left: st.adsLeft,
      open: adsOpen,
      can: adsOpen && st.cash >= tables.adsCost && st.adsLeft < 6,
    },
    ops,
    ups,
    autoNote: "调度员小周在岗，从第一晚起自动派单：单子进来就派给最近的空闲司机，你只管经营判断。",
  };
}

export interface ManageHandlers {
  onHire: () => void;
  onTrain: (driverId: number) => void;
  onSetPrice: (i: number) => void;
  onSetTake: (i: number) => void;
  onToggleOp: (key: string) => void;
  onBuyUp: (key: string) => void;
  onAds: () => void;
  onGoNight: () => void;
  onDistrict?: () => void;
}

/** 经营页 DOM（原型的 showManage 结构）。 */
export class ManageDom {
  constructor(private handlers: ManageHandlers) {}

  render(root: HTMLElement, v: ManageView, st: State, tables: Tables) {
    root.append(el("h2", "", v.first ? "开张前的准备" : "白天 · 经营"));

    // 账上 / 用户 / 口碑
    const row = el("div", "row2");
    const left = el("span", "");
    left.append("账上 ");
    const cash = el("b", "num pos", fmt(v.head.cash));
    left.append(cash, " · 用户 ");
    const users = el("b", "num", String(v.head.users));
    left.append(users);
    const right = el("span", "sub", `口碑 ★${v.head.rating.toFixed(2)} · 今晚 第${v.head.day}晚 ${v.head.dow}${v.head.weekend ? "，周末单多" : ""}`);
    row.append(left, right);
    root.append(row);

    // 章节目标
    if (v.chapterBox) {
      const c = v.chapterBox;
      const fc = el("div", "fc hol");
      fc.append(el("b", "", `第 ${c.n} 章 · ${c.t}`));
      for (const g of c.goals) fc.append(el("span", "", `评级目标：${g}`));
      if (!c.goals.length) fc.append(el("span", "", "自由经营，没有评级目标。"));
      root.append(fc);
    }

    // 收益倍率 + 里程碑 + BUFF 标签
    const mfc = el("div", "fc");
    mfc.append(
      el("b", "", `收益 ×${v.mult.toFixed(2)}`),
      el("span", "", `车费和全城单量的加成合在一起。下一样看家本事：累计净赚到 ${v.milestone.next}（现在 ${fmt(v.milestone.now)}）。`),
    );
    if (v.buffChips.length) {
      const chips = el("div", "chips");
      for (const c of v.buffChips) chips.append(el("span", "", c));
      mfc.append(chips);
    }
    root.append(mfc);

    // 今晚预报
    root.append(el("h3", "", "今晚预报"));
    const ffc = el("div", "fc");
    ffc.append(
      el("b", "", `${v.forecast.seasonN}季 · ${v.forecast.wxN} ${v.forecast.temp[0]}–${v.forecast.temp[1]}°`),
      el("span", "", v.forecast.tip + (v.forecast.dem > 1.02 ? `总单量 ×${v.forecast.dem.toFixed(2)}。` : "")),
    );
    root.append(ffc);
    if (v.holiday) {
      const hfc = el("div", "fc hol");
      hfc.append(
        el("b", "", `今晚是${v.holiday.n}`),
        el("span", "", v.holiday.tip + (v.holiday.dem !== 1 ? `总单量 ×${v.holiday.dem.toFixed(2)}。` : "")),
      );
      root.append(hfc);
    }
    const biz = el("div", "biz");
    for (const b of v.biz) {
      const s = el("span", b.k > 1.08 ? "up" : b.k < 0.92 ? "down" : "");
      s.append(`${b.name} `);
      const bb = el("b", "", (b.k > 1.08 ? "↑" : b.k < 0.92 ? "↓" : "–") + b.k.toFixed(1));
      s.append(bb);
      biz.append(s);
    }
    root.append(biz, el("p", "sub", v.forecast.note));

    // 司机
    root.append(el("h3", "", `司机 ${v.drivers.length} 人`));
    const roster = el("div", "roster");
    if (!v.drivers.length) {
      roster.append(el("p", "empty", "一个司机都没有了。招人吧。"));
    }
    v.drivers.forEach((d, i) => {
      const r = el("div", "rrow");
      const meter = el("div", "meter" + (d.morale < 35 ? " red" : ""));
      const bar = el("i", "");
      bar.style.width = d.morale + "%";
      meter.append(bar);
      const train = el("button", "mini", "培训 ¥300") as HTMLButtonElement;
      if (!d.canTrain) train.disabled = true;
      train.addEventListener("click", () => this.handlers.onTrain(st.drivers[i].id));
      r.append(el("span", "", d.name), el("span", "num", `★${d.stars.toFixed(2)}`), meter, train);
      roster.append(r);
    });
    root.append(roster);
    const hrow = el("div", "row2");
    hrow.append(
      el("span", "sub", `按单保险 ¥${tables.insurance.perOrder} 从司机这一单的收入里扣，公司不出（可改按人包月公司出）。条形是士气，太低会离职。培训 +0.15 星，★${tables.vipStars} 以上才能接 VIP。`),
    );
    const hire = el("button", "btn", `招一个 ${fmt(v.hireCost)}`) as HTMLButtonElement;
    if (!v.canHire) hire.disabled = true;
    hire.addEventListener("click", () => this.handlers.onHire());
    hrow.append(hire);
    root.append(hrow);

    // 价格方案
    root.append(el("h3", "", "价格方案"));
    const seg = el("div", "seg");
    v.prices.forEach((p, i) => {
      const b = el("button", p.on ? "on" : "");
      b.append(el("b", "", p.n), el("span", "", p.d));
      b.addEventListener("click", () => this.handlers.onSetPrice(i));
      seg.append(b);
    });
    root.append(seg);

    // 抽成
    root.append(el("h3", "", "公司抽成"));
    const seg4 = el("div", "seg seg4");
    v.takes.forEach((t, i) => {
      const b = el("button", t.on ? "on" : "") as HTMLButtonElement;
      if (t.dis) b.disabled = true;
      b.append(el("b", "", t.n), el("span", "", t.d));
      b.addEventListener("click", () => this.handlers.onSetTake(i));
      seg4.append(b);
    });
    root.append(seg4, el("p", "sub", v.takeNote));

    // 推广
    root.append(el("h3", "", "推广"));
    const arow = el("div", "row2");
    arow.append(
      el("span", "sub", v.ads.left > 0 ? `广告还剩 ${v.ads.left} 晚，需求 +22%` : "在外卖平台和酒吧门口投广告，3 晚需求 +22%。"),
    );
    const adsBtn = el("button", "btn", v.ads.open ? `投 ${fmt(tables.adsCost)}` : `第 ${dayOfChapter(2)} 天开放`) as HTMLButtonElement;
    if (!v.ads.can) adsBtn.disabled = true;
    adsBtn.addEventListener("click", () => this.handlers.onAds());
    arow.append(adsBtn);
    root.append(arow);

    // 运营手段
    root.append(el("h3", "", "运营手段"));
    root.append(
      el("p", "sub", `开着的每晚自动生效，费用在收工时结算。现在有 ${st.users} 个用户，用户越多单越多。`),
    );
    for (const cat of ["拉新", "留存", "司机"]) {
      root.append(el("div", "opcat", cat));
      const grid = el("div", "ups");
      for (const o of v.ops.filter((x) => x.cat === cat)) {
        const b = el("button", "up op" + (o.on ? " own" : o.shut ? " cant" : "")) as HTMLButtonElement;
        if (o.lock || o.shut) b.disabled = true;
        b.append(el("b", "", o.n), el("span", "", o.d), el("em", "", o.em));
        b.addEventListener("click", () => this.handlers.onToggleOp(o.key));
        grid.append(b);
      }
      root.append(grid);
    }

    // 装备与系统
    root.append(el("h3", "", "装备与系统"));
    root.append(el("p", "sub", v.autoNote));
    const ugrid = el("div", "ups");
    for (const u of v.ups) {
      const b = el("button", "up" + (u.own ? " own" : u.can ? "" : " cant")) as HTMLButtonElement;
      if (u.own || !u.can) b.disabled = true;
      b.append(el("b", "", u.n), el("span", "", u.d), el("em", "", u.em));
      b.addEventListener("click", () => this.handlers.onBuyUp(u.key));
      ugrid.append(b);
    }
    root.append(ugrid);

    const go = el("button", "btn", `开始第 ${v.head.day} 晚`);
    go.addEventListener("click", () => this.handlers.onGoNight());
    if (this.handlers.onDistrict) {
      const foot = el("div", "row2");
      const distBtn = el("button", "ghost", "片区地盘");
      distBtn.addEventListener("click", () => this.handlers.onDistrict!());
      foot.append(distBtn, go);
      root.append(foot);
    } else {
      root.append(go);
    }
    root.scrollTop = 0;
  }
}
