// 经营看板：一眼看到一家代驾公司最该盯的数，每个数旁边一句话讲清楚它说明什么。
// 目标是让司机 / 老板 / 从业者在玩的过程中学会看这些指标、知道该往哪边调。
// 数据来自存档：规模类取当前值，过程类取近几晚累计（sim 的 ChapterStat，和复盘卡同一套口径）。

import type { State } from "../core/api/gen";
import type { Review } from "../core/api/gen";
import { VETERAN_STARS } from "../day/procure";
import { caseBacklog, cashRunway, managerCover, metricFmt, type Tables } from "../core/day/tables";
import { preNightHudView } from "./preNightHud";

export type Tone = "good" | "warn" | "bad" | "plain";

export interface DashMetric {
  key: string;
  name: string;
  value: string;
  /** 这个数说明什么、往哪边调（一句话）。 */
  desc: string;
  tone: Tone;
}

export interface DashSection {
  title: string;
  items: DashMetric[];
}

export interface DashboardView {
  /** 过程类指标的统计口径，如「近 3 晚累计」；还没跑过夜晚时提示跑完第一晚再看。 */
  scope: string;
  sections: DashSection[];
}

const fmtY = (n: number) => (n < 0 ? "-¥" : "¥") + Math.abs(Math.round(n)).toLocaleString("en-US");

/** 司机时薪：司机到手合计 ÷ 在岗小时合计（在岗时间按游戏分钟累计）。 */
export function driverHourly(stat: State["stat"]): number {
  return stat.workT > 0 ? stat.driverPaySum / (stat.workT / 60) : 0;
}

const STYLE_LABEL: Record<string, string> = {
  price: "价格屠夫",
  merchant: "商户关系户",
  service: "服务口碑派",
};

const ZONE_CN: Record<string, string> = {
  food: "餐饮街",
  night: "酒吧街",
  snack: "夜宵街",
  cbd: "商务区",
  hotel: "酒店区",
};

/** 管理覆盖率（DS-288）：被司管覆盖的司机 ÷ 车队人数，每名司管管 `staff.managerSpan` 人。 */
function coverageCard(st: State, tables: Tables): DashMetric {
  const def = tables.metrics["managerCoverage"] ?? { n: "管理覆盖率", d: "" };
  const fleet = st.drivers.length;
  if (fleet === 0) {
    return { key: "managerCoverage", name: def.n, value: "—", desc: `${def.d}（还没有司机）`, tone: "plain" };
  }
  const cover = managerCover(tables, st.staff.managers);
  const ratio = Math.min(1, cover / fleet);
  const tone: Tone = ratio >= 1 ? "good" : ratio >= 0.8 ? "warn" : "bad";
  return {
    key: "managerCoverage",
    name: def.n,
    value: `${Math.round(ratio * 100)}%`,
    desc: `${def.d} 现在 ${st.staff.managers} 名司管管 ${cover} 人 / 车队 ${fleet} 人。`,
    tone,
  };
}

/** 客服积压（DS-288）：还没办完的投诉与理赔件数，> 0 就要考虑加客服。 */
function backlogCard(st: State, tables: Tables): DashMetric {
  const def = tables.metrics["caseBacklog"] ?? { n: "客服积压", d: "" };
  const n = caseBacklog(st);
  const tone: Tone = n === 0 ? "good" : n <= 5 ? "warn" : "bad";
  return { key: "caseBacklog", name: def.n, value: `${n} 件`, desc: def.d, tone };
}

/** 每单系统费（DS-288）：按量分档，单价上去是规模该付的代价，最多提醒、不判红。 */
function sysFeeTone(v: number): Tone {
  if (v === 0) return "plain";
  if (v <= 0.5) return "good";
  if (v <= 2) return "plain";
  return "warn";
}

/** 人工占收入（DS-288）：司管 + 客服工资 ÷ 公司抽佣，这一章累计。 */
function laborShareTone(v: number): Tone {
  if (v === 0) return "plain";
  if (v < 0.2) return "warn";
  if (v <= 0.35) return "good";
  return v <= 0.45 ? "warn" : "bad";
}

function rivalShareSection(st: State): DashSection {
  const playerShare = st.playerShare ?? 0.22;
  const playerPrev = st.playerPrevShare ?? playerShare;
  const rivals = st.rivals ?? [];

  type Entry = {
    key: string;
    name: string;
    share: number;
    prev: number;
    desc: string;
    tone: Tone;
    isPlayer: boolean;
  };

  const entries: Entry[] = [
    {
      key: "share-player",
      name: "本公司（夜鹰代驾）",
      share: playerShare,
      prev: playerPrev,
      desc: "每周日收工更新全城单量份额；连续 4 周第一即「江城第一」。",
      tone: "plain",
      isPlayer: true,
    },
    ...rivals.map((r) => {
      const tags: string[] = [];
      if (r.priceCutDays > 0) tags.push(`降价促销(${r.priceCutDays}晚)`);
      if (r.signedZones.length > 0) {
        tags.push(`签约：${r.signedZones.map((z) => ZONE_CN[z] ?? z).join("、")}`);
      }
      if (r.squatZones.length > 0) {
        tags.push(`蹲点：${r.squatZones.map((z) => ZONE_CN[z] ?? z).join("、")}`);
      }
      const statLine = `司机 ${r.drivers} 人 · 口碑 ${(r.rating / 10).toFixed(1)}`;
      return {
        key: `share-${r.id}`,
        name: `${r.name}（${STYLE_LABEL[r.style] ?? r.style}）`,
        share: r.share,
        prev: r.prevShare,
        desc: tags.length > 0 ? `${statLine} · ${tags.join(" · ")}` : statLine,
        tone: (r.priceCutDays > 0 || r.signedZones.length > 0 ? "warn" : "plain") as Tone,
        isPlayer: false,
      };
    }),
  ];

  entries.sort((a, b) => b.share - a.share);

  const items: DashMetric[] = entries.map((e, idx) => {
    const pct = `${(e.share * 100).toFixed(1)}%`;
    const delta = (e.share - e.prev) * 100;
    const deltaStr =
      Math.abs(delta) >= 0.05
        ? `（较上周 ${delta >= 0 ? "+" : ""}${delta.toFixed(1)}%）`
        : "";
    const tone: Tone = e.isPlayer
      ? idx === 0
        ? "good"
        : delta < -0.5
          ? "warn"
          : "plain"
      : e.tone;
    return {
      key: e.key,
      name: `#${idx + 1} ${e.name}`,
      value: `${pct}${deltaStr}`,
      desc: e.desc,
      tone,
    };
  });

  return { title: "全城份额排名", items };
}

function platformNewsSection(st: State): DashSection | null {
  // 万象进城前不出现大平台动向
  if (st.platformPhase === "preEntry") return null;
  const news = st.platformNews ?? [];
  const phaseLabel =
    st.platformPhase === "subsidy"
      ? "补贴期（散客 -22%~38%）"
      : st.platformPhase === "ebb"
        ? "退潮期（抽成上升/回流）"
        : "尚未进城（第 8 周进城）";
  const items: DashMetric[] = [
    {
      key: "platform-phase",
      name: "万象出行",
      value: phaseLabel,
      desc: "大平台动态：第 8 周进城补贴，第 12 周补贴退潮。",
      tone: st.platformPhase === "subsidy" ? "warn" : st.platformPhase === "ebb" ? "good" : "plain",
    },
    ...news.slice(0, 3).map((line, i) => ({
      key: `platform-news-${i}`,
      name: `平台快讯 ${i + 1}`,
      value: st.platformPhase === "ebb" ? "退潮" : "补贴",
      desc: line,
      tone: (line.includes("挖走") ? "bad" : line.includes("退潮") ? "good" : "warn") as Tone,
    })),
  ];
  return { title: "大平台动向", items };
}

function rivalNewsSection(st: State): DashSection | null {
  const news = st.rivalNews ?? [];
  if (news.length === 0) return null;
  return {
    title: "对手动态",
    items: news.slice(0, 4).map((line, i) => ({
      key: `rival-news-${i}`,
      name: `动态 ${i + 1}`,
      value: "同城竞争",
      desc: line,
      tone: line.includes("挖走") || line.includes("抢签") || line.includes("特惠") ? "warn" : "plain",
    })),
  };
}

export function dashboardView(
  st: State,
  tables: Tables,
  review?: Review | null,
  weekLog?: { orders: number; prevOrders: number | null } | null,
): DashboardView {
  const m: Record<string, number> = review?.metrics ?? {};
  const ran = st.stat.nights > 0;
  const def = (k: string) => tables.metrics[k] ?? { n: k, d: "" };
  const metric = (key: string, tone: Tone): DashMetric => ({
    key,
    name: def(key).n,
    value: ran ? metricFmt(key, m[key] ?? 0) : "—",
    desc: def(key).d,
    tone: ran ? tone : "plain",
  });
  const vets = st.drivers.filter((d) => d.stars >= VETERAN_STARS - 1e-9).length;
  const onShift = st.drivers.filter((d) => !d.shiftOff).length;
  const avgMorale =
    st.drivers.length > 0
      ? Math.round(st.drivers.reduce((s, d) => s + d.morale, 0) / st.drivers.length)
      : 0;
  const weeklyPraises = st.weeklyPraises ?? 0;
  const weeklyComplaints = st.weeklyComplaints ?? 0;
  const hourly = driverHourly(st.stat);
  const by = (v: number, good: number, bad: number, higherIsBetter = true): Tone =>
    higherIsBetter ? (v >= good ? "good" : v <= bad ? "bad" : "warn") : v <= good ? "good" : v >= bad ? "bad" : "warn";

  // 成本、渠道、司机结构这几项原来挤在开工前地图上方（把地图压小了），统一放到看板里
  const hv = preNightHudView(st, tables, { companyName: "", charges: 8, unreadReportsCount: 0 });
  const note = (key: string, name: string, value: string, desc: string, tone: Tone = "plain"): DashMetric => ({ key, name, value, desc, tone });

  // 竞争战役成本指标（DS-298）
  let compLossYen = 0;
  const inPriceWar = (st.rivals ?? []).some((r) => r.inPriceWar);
  if (inPriceWar || st.platformPhase === "subsidy") {
    const weekOrders = (st.ledger?.days ?? []).slice(-7).reduce((acc, d) => acc + (d.book?.done ?? 0), 0);
    compLossYen = Math.round(weekOrders * (inPriceWar ? 5 : 8));
  }
  const compLossText = fmtY(compLossYen);

  const totalCash = st.ledger?.totalCash;
  const retainCostYen = totalCash ? -totalCash.retain : 0;
  const retainCostText = fmtY(retainCostYen);

  const burnCostYen = totalCash ? -totalCash.warBurn : 0;
  const burnCostText = fmtY(burnCostYen);
  const runway = cashRunway(st, tables);

  const newsSec = rivalNewsSection(st);
  const platSec = platformNewsSection(st);
  return {
    scope: ran ? `过程指标为近 ${st.stat.nights} 晚累计` : "跑完第一晚后，过程指标才有数",
    sections: [
      ...(platSec ? [platSec] : []),
      rivalShareSection(st),
      ...(newsSec ? [newsSec] : []),
      {
        title: "规模",
        items: [
          { key: "users", name: "用户数", value: st.users.toLocaleString("en-US"), desc: "会叫你家代驾的客人总数。用户多，夜里单子才多；丢单、差评会让它掉。", tone: "plain" },
          { key: "drivers", name: "司机", value: `${st.drivers.length} 人`, desc: `新手 ${st.drivers.length - vets} · 老手 ${vets}，今晚出工 ${onShift} 人。人少接不过来会丢单，人多了每人挣得少。`, tone: "plain" },
          coverageCard(st, tables),
          { key: "cash", name: "现金", value: fmtY(st.cash), desc: "账上的钱。招人、买装备、做活动都从这里出，见底就要靠救济。", tone: st.cash < 0 ? "bad" : "plain" },
          { ...metric("cashRunway", by(runway, 10, 3)), value: `${runway.toFixed(1)} 晚` },
          {
            key: "weekOrders",
            name: "本周单量",
            value: weekLog
              ? weekLog.prevOrders !== null
                ? `${weekLog.orders} 单（上周 ${weekLog.prevOrders}）`
                : `${weekLog.orders} 单（首周）`
              : "—",
            desc: "本周已完成单量 vs 上周。观察周内波动与城市渗透率增长。没有本周记录时显示「—」，不用累计单量冒充。",
            tone:
              weekLog && weekLog.prevOrders !== null
                ? weekLog.orders >= weekLog.prevOrders
                  ? "good"
                  : "warn"
                : "plain",
          },
        ],
      },
      {
        title: "司机",
        items: [
          {
            key: "driverSatisfaction",
            name: "司机满意度",
            value: st.drivers.length > 0 ? `${avgMorale} 分` : "—",
            desc: "全队士气均值，低于 45 易抱怨闹停工，高士气稳住出工率。",
            tone: st.drivers.length > 0 ? by(avgMorale, 70, 45) : "plain",
          },
          {
            key: "weeklyPraises",
            name: "本周被夸次数",
            value: `${weeklyPraises} 次`,
            desc: "本周客人五星好评点名表扬的累计次数，表扬或发奖金能提士气。",
            tone: weeklyPraises > 0 ? "good" : "plain",
          },
          {
            key: "driverHourly",
            name: "司机时薪",
            value: ran ? `${fmtY(hourly)}/小时` : "—",
            desc: "司机到手 ÷ 在岗时间。代驾司机比的就是时薪：太低人会走，太高公司不赚钱。",
            tone: ran ? by(hourly, 40, 25) : "plain",
          },
          metric("driverPay", by(m.driverPay ?? 0, 300, 180)),
          metric("idleRide", by(m.idleRide ?? 0, 0.3, 0.5, false)),
          metric("quitRate", by(m.quitRate ?? 0, 0.02, 0.06, false)),
        ],
      },
      {
        title: "服务",
        items: [
          backlogCard(st, tables),
          metric("lostRate", by(m.lostRate ?? 0, 0.1, 0.25, false)),
          metric("pickup", by(m.pickup ?? 0, 12, 20, false)),
          metric("rating", by(m.rating ?? 0, 4.6, 4.3)),
          {
            key: "complaintRate",
            name: "客诉率",
            value:
              weekLog && weekLog.orders > 0
                ? `${((weeklyComplaints / weekLog.orders) * 100).toFixed(1)}%（本周 ${weeklyComplaints} 起 / ${weekLog.orders} 单）`
                : `本周 ${weeklyComplaints} 起`,
            desc: "本周客人投诉 ÷ 本周单量。拒付、诬赖剐蹭处理硬了会升级成投诉，攒多了伤口碑。配行车记录仪能少背锅。",
            tone:
              weekLog && weekLog.orders > 0
                ? by(weeklyComplaints / weekLog.orders, 0.005, 0.02, false)
                : "plain",
          },
        ],
      },
      {
        title: "增长与盈利",
        items: [
          metric("keep", by(m.keep ?? 0, 0.95, 0.9)),
          metric("cac", by(m.cac ?? 0, 20, 40, false)),
          metric("ownShare", by(m.ownShare ?? 0, 0.6, 0.3)),
          metric("marginPerOrder", by(m.marginPerOrder ?? 0, 10, 0)),
          // 人力与系统成本（DS-288）：这一章累计的人工占比和每单系统费
          metric("laborShare", ran ? laborShareTone(m.laborShare ?? 0) : "plain"),
          metric("sysFeePerOrder", ran ? sysFeeTone(m.sysFeePerOrder ?? 0) : "plain"),
          // 竞争与战役损益（DS-298）
          note("compLoss", "本周竞争损失（估）", compLossText, "对手价格战与平台补贴压制导致的订单与车费折损估算。", compLossYen > 0 ? "warn" : "plain"),
          note("retainCost", "留人花费", retainCostText, "面对对手高薪挖角潮所支付的核心司机留人奖金累计。", retainCostYen > 0 ? "warn" : "plain"),
          note("burnCost", "跟烧花费", burnCostText, "平台补贴大战中选择跟着烧每单贴钱的花费累计。", burnCostYen > 0 ? "bad" : "plain"),
        ],
      },
      {
        title: "成本、渠道与司机结构",
        items: [
          note("insPerOrder", "每单保险", `${hv.insPerOrderText}（司机出）`, hv.costHint),
          note("ebikeComm", "电动车佣金", hv.ebikeCommText, "推荐司机买电动车，每卖一台公司收 30%（累计）。司机骑得快，接驾就快。"),
          note("tierDist", "司机等级", hv.tierSummary, hv.tierNote),
          note("receivable", "应收账款", hv.receivableText.replace(/^应收账款\s*/, ""), hv.receivableNote, hv.cashRunwayWarn ? "bad" : "plain"),
          note("partnerRebate", "商户返佣", hv.partnerRebateText.replace(/^商户返佣\s*/, ""), hv.partnerRebateNote),
          note("fareStruct", "客单价构成", hv.fareStructText.replace(/^客单价构成：/, ""), hv.fareStructNote),
          note("expectedOnline", "今晚预计上线", hv.expectedOnlineText.replace(/^今晚预计上线\s*/, ""), hv.expectedOnlineNote),
          note("depositBalance", "押金余额", hv.depositBalanceText.replace(/^押金余额\s*/, ""), hv.depositBalanceNote),
        ],
      },
    ],
  };
}

export function renderDashboardPanel(sheet: HTMLElement, v: DashboardView, header: HTMLElement): void {
  const doc = sheet.ownerDocument;
  sheet.className = "sheet px-panel hud-overlay-panel";
  sheet.replaceChildren(header);
  const body = doc.createElement("div");
  body.className = "hud-panel-body dash-body";
  const scope = doc.createElement("p");
  scope.className = "sub dash-scope";
  scope.textContent = v.scope;
  body.append(scope);
  for (const sec of v.sections) {
    const h = doc.createElement("div");
    h.className = "dash-sec-title";
    h.textContent = sec.title;
    body.append(h);
    const grid = doc.createElement("div");
    grid.className = "dash-grid";
    for (const it of sec.items) {
      const card = doc.createElement("div");
      card.className = `px-panel dash-card ${it.tone}`;
      card.dataset.metric = it.key;
      const name = doc.createElement("div");
      name.className = "dash-name";
      name.textContent = it.name;
      const val = doc.createElement("div");
      val.className = "dash-val num";
      val.textContent = it.value;
      const desc = doc.createElement("div");
      desc.className = "dash-desc";
      desc.textContent = it.desc;
      card.append(name, val, desc);
      grid.append(card);
    }
    body.append(grid);
  }
  sheet.append(body);
}
