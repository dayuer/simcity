// 经营面板「账本」页签（v45）：近几晚的经营走势、昨晚分小时的商圈热力图、财报。
// 数都来自 sim 存档里的 ledger（收工时打好的只读快照），这里只做换算和展示，不读夜里的实体。

import type { Book, CashFlow, DaySnap, HourSnap, State, ZoneSnap } from "../core/api/gen";

const fmtY = (n: number) => (n < 0 ? "-¥" : "¥") + Math.abs(Math.round(n)).toLocaleString("en-US");
const pct = (x: number) => `${Math.round(x * 100)}%`;

/** 热力图的商圈顺序，和 sim 的 ledger::ZONE_KEYS 一致。 */
export const LEDGER_ZONES = ["park", "res", "cbd", "hq", "food", "night", "river", "snack", "hotel"] as const;
const ZONE_CN: Record<(typeof LEDGER_ZONES)[number], string> = {
  park: "公园",
  res: "居民区",
  cbd: "商务区",
  hq: "公司",
  food: "餐饮街",
  night: "酒吧街",
  river: "江边",
  snack: "夜宵街",
  hotel: "酒店区",
};

/** 公司从订单里留下的毛利：抽佣 − 司机补贴 − 老客补贴 − 渠道成本 + 盟友分账。 */
export function bookMargin(b: Book): number {
  return b.commission - b.subsidy - (b.promoSubsidy ?? 0) - b.channel + b.allyIncome;
}
export function doneRate(b: Book): number | null {
  const all = b.done + b.lost;
  return all > 0 ? b.done / all : null;
}
export function idleRate(s: { idleMin: number; busyMin: number }): number | null {
  const t = s.idleMin + s.busyMin;
  return t > 0 ? s.idleMin / t : null;
}
export function avgFare(b: Book): number | null {
  return b.done > 0 ? b.gross / b.done : null;
}

/** 游戏分钟 → 「18 点」「次日 2 点」。 */
export function hourLabel(t0: number): string {
  const h = Math.floor(t0 / 60);
  return h >= 24 ? `${h - 24}` : `${h}`;
}

export interface TrendView {
  key: string;
  title: string;
  /** 这个数说明什么（一句话）。 */
  desc: string;
  /** 每晚一个点；没有数据的晚上是 null。 */
  points: { day: number; v: number | null }[];
  fmt: (v: number) => string;
  /** 最近一晚的值（已格式化）。 */
  last: string;
}

export interface HeatCell {
  orders: number;
  done: number;
}
export interface HeatView {
  hours: string[];
  rows: { zone: string; cells: HeatCell[] }[];
  max: number;
  /** 每小时的完单率 / 空驶率 / 在线人数。 */
  hourly: { label: string; done: string; idle: string; online: string }[];
}

export interface ReportRow {
  key: string;
  name: string;
  cols: number[];
  /** 合计行（毛利）加粗。 */
  strong?: boolean;
  /** 这一行是从公司口袋里出去的钱（显示成负数）。 */
  out?: boolean;
  /** 单数而不是金额。 */
  count?: boolean;
}

export interface ZoneRepRow {
  zone: string;
  /** 口碑（星，两位小数）。 */
  rep: number;
  /** 明晚新单倍率相对 1 的变化，例如「+6%」「−12%」「持平」。 */
  effect: string;
  tone: "good" | "bad" | "flat";
  /** 昨晚：下单、丢单、平均等车、服务分。 */
  orders: number;
  lost: number;
  wait: string;
  score: string;
}

export interface LedgerPanelView {
  empty: boolean;
  scope: string;
  trends: TrendView[];
  heat: HeatView | null;
  /** 各商圈口碑（v49）；昨晚哪儿都没单时为空。 */
  zones: ZoneRepRow[];
  reportCols: string[];
  report: ReportRow[];
  cashRows: ReportRow[];
  cashNote: string;
}

const CASH_FLOW_ZERO: CashFlow = {
  orderCash: 0,
  allyIncome: 0,
  arCollected: 0,
  opsFixed: 0,
  labor: 0,
  systemFee: 0,
  ads: 0,
  events: 0,
  retain: 0,
  warBurn: 0,
  ebikeComm: 0,
  accident: 0,
  lawsuit: 0,
  hireTrain: 0,
  capex: 0,
  expansion: 0,
  turfReward: 0,
  contractFee: 0,
  platformPayout: 0,
  contractPenalty: 0,
  insPremium: 0,
  subsidyTopUp: 0,
  rent: 0,
};

const CASH_FLOW_META: { key: keyof CashFlow; name: string }[] = [
  { key: "orderCash", name: "订单现结分成" },
  { key: "allyIncome", name: "盟友溢出分账" },
  { key: "arCollected", name: "企业月结回款" },
  { key: "opsFixed", name: "运营固定成本" },
  { key: "labor", name: "司管与客服工资" },
  { key: "systemFee", name: "系统服务费" },
  { key: "ads", name: "推广与招募广告" },
  { key: "events", name: "事件与拍板收支" },
  { key: "retain", name: "高薪留人支出" },
  { key: "warBurn", name: "平台补贴战烧钱" },
  { key: "ebikeComm", name: "电动车佣金进账" },
  { key: "accident", name: "事故公司自掏" },
  { key: "lawsuit", name: "官司费用与判赔" },
  { key: "hireTrain", name: "招聘与星级培训" },
  { key: "capex", name: "装备与设岗支出" },
  { key: "expansion", name: "渠道 / 结盟 / 吞并" },
  { key: "turfReward", name: "在线地盘收益" },
  { key: "contractFee", name: "合同固定费与保证金" },
  { key: "platformPayout", name: "平台单分账回款" },
  { key: "contractPenalty", name: "合同违约金" },
  { key: "insPremium", name: "保险包月保费" },
  { key: "subsidyTopUp", name: "补贴账户充值" },
  { key: "rent", name: "门面房租" },
];

export function cashFlowNet(f: CashFlow): number {
  let sum = 0;
  for (const { key } of CASH_FLOW_META) sum += f[key] ?? 0;
  return sum;
}

function addCashFlows(flows: (CashFlow | undefined)[]): CashFlow {
  const out: CashFlow = { ...CASH_FLOW_ZERO };
  for (const f of flows) {
    if (!f) continue;
    for (const { key } of CASH_FLOW_META) out[key] += f[key] ?? 0;
  }
  return out;
}

function sumBooks(days: DaySnap[]): Book {
  const z: Book = {
    done: 0,
    lost: 0,
    gross: 0,
    commission: 0,
    driverNet: 0,
    subsidy: 0,
    promoSubsidy: 0,
    reserve: 0,
    channel: 0,
    allyIncome: 0,
  };
  for (const d of days) {
    for (const k of Object.keys(z) as (keyof Book)[]) z[k] += d.book[k] ?? 0;
  }
  return z;
}

function trends(days: DaySnap[], nightMin: number): TrendView[] {
  const mk = (
    key: string,
    title: string,
    desc: string,
    f: (d: DaySnap) => number | null,
    fmt: (v: number) => string,
  ): TrendView => {
    const points = days.map((d) => ({ day: d.day, v: f(d) }));
    const lastV = points.length ? points[points.length - 1]!.v : null;
    return { key, title, desc, points, fmt, last: lastV === null ? "—" : fmt(lastV) };
  };
  return [
    mk("margin", "订单毛利", "抽佣扣掉补贴和渠道成本，再加盟友分账：公司从订单本身留下的钱，还没减固定开销。", (d) => bookMargin(d.book), fmtY),
    mk("net", "现金净变化", "当晚现金一共变了多少：订单毛利再算上固定开销、事故赔付、拍板事件和应收回款。", (d) => d.net, fmtY),
    mk("done", "完单率", "下单的客人里有多少真被接走了。低了说明人手不够或车派得太远。", (d) => doneRate(d.book), pct),
    mk("idle", "空驶率", "司机在岗却没载客（等单、回热区、骑车去接人）的时间占比。高了司机挣不到钱、容易走人。", (d) => idleRate(d), pct),
    mk("fare", "客单价", "平均每单的车费（含等候费）。", (d) => avgFare(d.book), fmtY),
    mk("online", "在线运力", "整晚平均同时在线的司机数。", (d) => (nightMin > 0 ? d.onlineMin / nightMin : null), (v) => v.toFixed(1)),
  ];
}

function heat(hours: HourSnap[]): HeatView | null {
  if (!hours.length || hours.every((h) => h.book.done + h.book.lost === 0)) return null;
  const rows = LEDGER_ZONES.map((z, zi) => ({
    zone: ZONE_CN[z],
    cells: hours.map((h) => ({ orders: h.zoneOrders[zi] ?? 0, done: h.zoneDone[zi] ?? 0 })),
  })).filter((r) => r.cells.some((c) => c.orders > 0 || c.done > 0));
  const max = Math.max(1, ...rows.flatMap((r) => r.cells.map((c) => c.orders)));
  return {
    hours: hours.map((h) => hourLabel(h.t0)),
    rows,
    max,
    hourly: hours.map((h) => {
      const dr = doneRate(h.book);
      const ir = idleRate(h);
      return {
        label: hourLabel(h.t0),
        done: dr === null ? "—" : pct(dr),
        idle: ir === null ? "—" : pct(ir),
        online: (h.onlineMin / 60).toFixed(1),
      };
    }),
  };
}

/** 新单倍率 → 「+6%」「−12%」「持平」。 */
export function multEffect(m: number): { effect: string; tone: ZoneRepRow["tone"] } {
  const d = Math.round((m - 1) * 100);
  if (d === 0) return { effect: "持平", tone: "flat" };
  return d > 0 ? { effect: `+${d}%`, tone: "good" } : { effect: `−${-d}%`, tone: "bad" };
}

/** 有单的商圈按口碑从低到高排（先看哪儿出了问题）；一单没有、口碑也没动过的商圈不列。 */
function zoneRows(zones: ZoneSnap[]): ZoneRepRow[] {
  return zones
    .filter((z) => z.orders > 0 || z.lost > 0 || z.score !== null)
    .map((z) => ({
      zone: ZONE_CN[z.zone as (typeof LEDGER_ZONES)[number]] ?? z.zone,
      rep: z.rep,
      ...multEffect(z.mult),
      orders: z.orders,
      lost: z.lost,
      wait: z.done > 0 ? `${z.wait.toFixed(1)} 分` : "—",
      score: z.score === null ? "—" : `★${z.score.toFixed(1)}`,
    }))
    .sort((a, b) => a.rep - b.rep);
}

export function ledgerPanelView(st: State): LedgerPanelView {
  const l = st.ledger;
  const days = l?.days ?? [];
  const nightMin = (l?.lastNight?.length ?? 0) * 60;
  if (!days.length) {
    return {
      empty: true,
      scope: "跑完第一晚，这里会出现经营走势和财报。",
      trends: [],
      heat: null,
      zones: [],
      reportCols: [],
      report: [],
      cashRows: [],
      cashNote: "",
    };
  }
  const last = days[days.length - 1]!;
  const week = days.slice(-7);
  const books = [last.book, sumBooks(week), l.total];
  const row = (key: string, name: string, f: (b: Book) => number, extra: Partial<ReportRow> = {}): ReportRow => ({
    key,
    name,
    cols: books.map(f),
    ...extra,
  });
  const dayFullFlow = (d: DaySnap) => addCashFlows([d.dayFlow, d.nightFlow]);
  const lastCash = dayFullFlow(last);
  const weekCash = addCashFlows(week.map(dayFullFlow));
  const totalCash = l.totalCash ?? CASH_FLOW_ZERO;
  const cashCols = [lastCash, weekCash, totalCash];
  const cashRows: ReportRow[] = CASH_FLOW_META.filter(
    ({ key }) => key === "orderCash" || cashCols.some((c) => (c[key] ?? 0) !== 0),
  ).map(({ key, name }) => ({
    key,
    name,
    cols: cashCols.map((c) => c[key] ?? 0),
  }));
  cashRows.push({
    key: "cashNet",
    name: "现金净变动",
    cols: cashCols.map(cashFlowNet),
    strong: true,
  });
  const initial = l.initialCash ?? 3000;
  const totalNet = cashFlowNet(totalCash);
  const pendingNet = cashFlowNet(l.pendingDay ?? CASH_FLOW_ZERO);
  const pendingPart = pendingNet !== 0 ? `（含今日白天未开夜 ${fmtY(pendingNet)}）` : "";
  const cashNote = `现金核对：开局 ${fmtY(initial)} + 累计净变动 ${fmtY(totalNet)} = 当前账上 ${fmtY(st.cash)}${pendingPart}。`;
  return {
    empty: false,
    scope: `走势：最近 ${days.length} 晚（每晚收工时记一次）· 热力图：第 ${last.day} 晚分小时`,
    trends: trends(days, nightMin),
    heat: heat(l.lastNight ?? []),
    zones: zoneRows(l.zones ?? []),
    reportCols: [`第 ${last.day} 晚`, `近 ${week.length} 晚`, "开业以来"],
    report: [
      row("done", "完单（单）", (b) => b.done, { count: true }),
      row("lost", "丢单（单）", (b) => b.lost, { count: true }),
      row("gross", "订单总额", (b) => b.gross),
      row("driverNet", "　司机净收入", (b) => b.driverNet),
      row("reserve", "　风险准备金（每单保险）", (b) => b.reserve),
      row("commission", "　平台抽佣", (b) => b.commission),
      row("subsidy", "司机补贴（高峰等）", (b) => b.subsidy, { out: true }),
      row("promoSubsidy", "营销补贴（老客）", (b) => b.promoSubsidy ?? 0, { out: true }),
      row("channel", "渠道成本（返佣、导流）", (b) => b.channel, { out: true }),
      row("allyIncome", "盟友分账", (b) => b.allyIncome),
      row("margin", "订单毛利", bookMargin, { strong: true }),
    ],
    cashRows,
    cashNote,
  };
}

const SVG = "http://www.w3.org/2000/svg";

function svgEl<K extends keyof SVGElementTagNameMap>(doc: Document, tag: K, attrs: Record<string, string | number>): SVGElementTagNameMap[K] {
  const e = doc.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
  return e;
}

/** 单序列折线（标题就是图例）。点按 / 悬停在图上，读数行显示最近那一晚的值。 */
function renderTrend(doc: Document, t: TrendView): HTMLElement {
  const card = doc.createElement("div");
  card.className = "px-panel ledger-trend";
  card.dataset.trend = t.key;
  const head = doc.createElement("div");
  head.className = "ledger-trend-head";
  const name = doc.createElement("span");
  name.className = "ops-name";
  name.textContent = t.title;
  const val = doc.createElement("span");
  val.className = "num ledger-trend-val";
  val.textContent = t.last;
  head.append(name, val);
  const readout = doc.createElement("div");
  readout.className = "ops-desc ledger-readout";
  readout.textContent = t.desc;

  const W = 300, H = 64, PX = 6, PY = 8;
  const vals = t.points.map((p) => p.v).filter((v): v is number => v !== null);
  const svg = svgEl(doc, "svg", { viewBox: `0 0 ${W} ${H}`, class: "ledger-spark", role: "img", "aria-label": `${t.title}走势` });
  if (vals.length) {
    let lo = Math.min(...vals), hi = Math.max(...vals);
    if (lo > 0 && t.key !== "net" && t.key !== "margin") lo = 0; // 比率、金额从 0 起，免得放大波动
    if (hi === lo) hi = lo + 1;
    const n = t.points.length;
    const x = (i: number) => (n === 1 ? W / 2 : PX + (i * (W - 2 * PX)) / (n - 1));
    const y = (v: number) => PY + (1 - (v - lo) / (hi - lo)) * (H - 2 * PY);
    if (lo < 0 && hi > 0) svg.append(svgEl(doc, "line", { x1: 0, x2: W, y1: y(0), y2: y(0), class: "ledger-zero" }));
    let d = "";
    t.points.forEach((p, i) => {
      if (p.v === null) return;
      d += `${d && t.points[i - 1]?.v !== null ? "L" : "M"}${x(i).toFixed(1)},${y(p.v).toFixed(1)}`;
    });
    svg.append(svgEl(doc, "path", { d, class: "ledger-line" }));
    const lastI = t.points.map((p) => p.v !== null).lastIndexOf(true);
    if (lastI >= 0) svg.append(svgEl(doc, "circle", { cx: x(lastI), cy: y(t.points[lastI]!.v!), r: 4, class: "ledger-dot" }));
    const cross = svgEl(doc, "line", { x1: 0, x2: 0, y1: 0, y2: H, class: "ledger-cross" });
    cross.style.display = "none";
    const mark = svgEl(doc, "circle", { cx: 0, cy: 0, r: 4, class: "ledger-dot ledger-hover" });
    mark.style.display = "none";
    svg.append(cross, mark);
    const pick = (ev: PointerEvent) => {
      const r = svg.getBoundingClientRect();
      const fx = r.width > 0 ? ((ev.clientX - r.left) / r.width) * W : 0;
      const i = n === 1 ? 0 : Math.max(0, Math.min(n - 1, Math.round(((fx - PX) * (n - 1)) / (W - 2 * PX))));
      const p = t.points[i]!;
      cross.setAttribute("x1", String(x(i)));
      cross.setAttribute("x2", String(x(i)));
      cross.style.display = "";
      if (p.v !== null) {
        mark.setAttribute("cx", String(x(i)));
        mark.setAttribute("cy", String(y(p.v)));
        mark.style.display = "";
      } else mark.style.display = "none";
      readout.textContent = `第 ${p.day} 晚：${p.v === null ? "没有数据" : t.fmt(p.v)}`;
    };
    svg.addEventListener("pointermove", pick);
    svg.addEventListener("pointerdown", pick);
    svg.addEventListener("pointerleave", () => {
      cross.style.display = "none";
      mark.style.display = "none";
      readout.textContent = t.desc;
    });
  }
  card.append(head, svg, readout);
  return card;
}

function renderHeat(doc: Document, h: HeatView): HTMLElement {
  const wrap = doc.createElement("div");
  wrap.className = "px-panel ledger-heat";
  const title = doc.createElement("div");
  title.className = "ops-name";
  title.textContent = "昨晚各商圈每小时下单量";
  const readout = doc.createElement("div");
  readout.className = "ops-desc ledger-readout";
  readout.dataset.heat = "readout";
  const hint = "颜色越亮下单越多。点一格看这一小时的下单和跑成。";
  readout.textContent = hint;
  const grid = doc.createElement("div");
  grid.className = "ledger-heat-grid";
  grid.style.gridTemplateColumns = `4.5em repeat(${h.hours.length}, minmax(0, 1fr))`;
  grid.append(doc.createElement("span"));
  for (const lb of h.hours) {
    const c = doc.createElement("span");
    c.className = "ledger-heat-hour num";
    c.textContent = lb;
    grid.append(c);
  }
  for (const r of h.rows) {
    const z = doc.createElement("span");
    z.className = "ledger-heat-zone";
    z.textContent = r.zone;
    grid.append(z);
    r.cells.forEach((cell, i) => {
      const b = doc.createElement("button");
      b.type = "button";
      b.className = "ledger-heat-cell";
      // 单色顺序色阶：teal 由暗到亮，0 单是底色
      const k = cell.orders / h.max;
      b.style.background = cell.orders > 0 ? `color-mix(in srgb, var(--teal) ${Math.round(18 + k * 82)}%, var(--panel))` : "var(--panel)";
      const txt = `${r.zone} ${h.hours[i]} 点：下单 ${cell.orders}，跑成 ${cell.done}`;
      b.title = txt;
      b.setAttribute("aria-label", txt);
      b.addEventListener("click", () => (readout.textContent = txt));
      b.addEventListener("pointerenter", () => (readout.textContent = txt));
      grid.append(b);
    });
  }
  wrap.append(title, grid, readout);
  // 分小时明细（表格视图）
  const tbl = doc.createElement("table");
  tbl.className = "ledger-table ledger-hourly";
  const hr = tbl.insertRow();
  for (const t of ["时段", "完单率", "空驶率", "在线"]) {
    const th = doc.createElement("th");
    th.textContent = t;
    hr.append(th);
  }
  for (const r of h.hourly) {
    const tr = tbl.insertRow();
    for (const v of [`${r.label} 点`, r.done, r.idle, r.online]) tr.insertCell().textContent = v;
  }
  const det = doc.createElement("details");
  const sum = doc.createElement("summary");
  sum.textContent = "分小时明细";
  det.append(sum, tbl);
  wrap.append(det);
  return wrap;
}

function renderZones(doc: Document, rows: ZoneRepRow[]): HTMLElement {
  const wrap = doc.createElement("div");
  wrap.className = "px-panel ledger-zones";
  const title = doc.createElement("div");
  title.className = "ops-name";
  title.textContent = "各商圈口碑";
  const desc = doc.createElement("p");
  desc.className = "ops-desc";
  desc.textContent = "每晚按这个商圈的等车时长、取消率和接单司机星级打服务分，口碑慢慢向它靠。口碑高的商圈明晚新单多，口碑差的客人改叫别家。";
  const tbl = doc.createElement("table");
  tbl.className = "ledger-table";
  const hr = tbl.insertRow();
  for (const t of ["商圈", "口碑", "明晚单量", "昨晚下单", "丢单", "平均等车", "服务分"]) {
    const th = doc.createElement("th");
    th.textContent = t;
    hr.append(th);
  }
  for (const r of rows) {
    const tr = tbl.insertRow();
    tr.dataset.zone = r.zone;
    tr.insertCell().textContent = r.zone;
    const rep = tr.insertCell();
    rep.className = "num";
    rep.textContent = `★${r.rep.toFixed(2)}`;
    const eff = tr.insertCell();
    eff.className = `num ledger-effect tone-${r.tone}`;
    eff.textContent = r.effect;
    for (const v of [String(r.orders), String(r.lost), r.wait, r.score]) {
      const td = tr.insertCell();
      td.className = "num";
      td.textContent = v;
    }
  }
  const scroll = doc.createElement("div");
  scroll.className = "ledger-scroll";
  scroll.append(tbl);
  wrap.append(title, desc, scroll);
  return wrap;
}

function buildTableWrap(
  doc: Document,
  cls: string,
  titleText: string,
  cols: string[],
  rows: ReportRow[],
  noteText: string,
): HTMLElement {
  const wrap = doc.createElement("div");
  wrap.className = `px-panel ${cls}`;
  const title = doc.createElement("div");
  title.className = "ops-name";
  title.textContent = titleText;
  const tbl = doc.createElement("table");
  tbl.className = "ledger-table";
  const hr = tbl.insertRow();
  for (const t of ["", ...cols]) {
    const th = doc.createElement("th");
    th.textContent = t;
    hr.append(th);
  }
  for (const r of rows) {
    const tr = tbl.insertRow();
    tr.dataset.row = r.key;
    if (r.strong) tr.className = "strong";
    tr.insertCell().textContent = r.name;
    for (const n of r.cols) {
      const td = tr.insertCell();
      td.className = "num";
      td.textContent = r.count ? n.toLocaleString("en-US") : fmtY(r.out ? -n : n);
    }
  }
  const note = doc.createElement("p");
  note.className = "sub";
  note.textContent = noteText;
  const scroll = doc.createElement("div");
  scroll.className = "ledger-scroll";
  scroll.append(tbl);
  wrap.append(title, scroll, note);
  return wrap;
}

function renderReport(doc: Document, v: LedgerPanelView): HTMLElement {
  return buildTableWrap(
    doc,
    "ledger-report",
    "订单分账表（每笔完单当场清算）",
    v.reportCols,
    v.report,
    "订单总额 = 司机净收入 + 风险准备金 + 平台抽佣 − 司机补贴。订单毛利 = 抽佣 − 司机补贴 − 老客补贴 − 渠道成本 + 盟友分账；企业月结单在完单时记账，回款见下表。",
  );
}

function renderCashFlow(doc: Document, v: LedgerPanelView): HTMLElement {
  return buildTableWrap(doc, "ledger-cash", "全盘现金流量表（与账上现金 1 元不差）", v.reportCols, v.cashRows, v.cashNote);
}

export function renderLedgerPanel(body: HTMLElement, v: LedgerPanelView): void {
  const doc = body.ownerDocument;
  const scope = doc.createElement("p");
  scope.className = "sub";
  scope.dataset.ledger = "scope";
  scope.textContent = v.scope;
  body.append(scope);
  if (v.empty) return;
  const list = doc.createElement("div");
  list.className = "ledger-trends";
  for (const t of v.trends) list.append(renderTrend(doc, t));
  body.append(list);
  if (v.heat) body.append(renderHeat(doc, v.heat));
  if (v.zones.length) body.append(renderZones(doc, v.zones));
  body.append(renderReport(doc, v));
  if (v.cashRows.length) body.append(renderCashFlow(doc, v));
}
