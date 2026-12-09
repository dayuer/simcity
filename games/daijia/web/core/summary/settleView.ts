// 收工结算的视图模型（纯函数，网页版和小游戏共用）：账本一行行列，司机人数，说明列表；救援 / 破产各有各的说法。

import type { NightSummary } from "../api/gen";

const fmt = (n: number) => (n < 0 ? "-¥" : "¥") + Math.abs(Math.round(n)).toLocaleString("en-US");

export interface SettleView {
  head: string;
  sub: string;
  /** 账本行（成对的「项目 / 数值」）。 */
  rows: [string, string, string][]; // [label, value, cls]
  tot: string;
  totNeg: boolean;
  /** 司机只说人数和人均，不列名单。 */
  drivers: { count: number; avgEarn: string; tiredCount: number };
  notes: string[];
  /** 江城晚报（W4/DS-218 雏形）：今晚的事故与官司各一条。 */
  paper: string[];
  costNote?: string;
  button: string;
}

export function settleView(
  s: NightSummary,
  weather: string,
  opts?: {
    ebikeComm?: number;
    insurance?: { perOrder?: number; monthlyPerHead?: number };
  },
): SettleView {
  void opts?.ebikeComm;
  const insPerOrder = opts?.insurance?.perOrder ?? 3;
  const insMonthly = opts?.insurance?.monthlyPerHead ?? 120;
  const fmtOut = (n: number) => (n === 0 ? "¥0" : "-" + fmt(Math.abs(n)).replace("-", ""));
  const book = s.book ?? {
    done: s.done,
    lost: s.lost,
    gross: s.gross,
    commission: s.gross - s.pay - s.ins,
    driverNet: s.pay,
    subsidy: 0,
    promoSubsidy: 0,
    reserve: s.ins,
    channel: 0,
    allyIncome: s.overflowIncome ?? 0,
  };
  const flow = s.flow;
  const rows: [string, string, string][] = [
    ["完成订单", String(s.done), ""],
    ["客人走了 / 迟到", `${s.lost} / ${s.late}`, ""],
    ["车费流水", fmt(book.gross), ""],
    [
      book.subsidy > 0 ? `司机净得（含补贴 ${fmt(book.subsidy)}）` : "司机净得",
      fmtOut(book.driverNet),
      "negc",
    ],
    // 每单保险从司机这一单里代扣，交给保险公司；列出来使订单流水分账严格加和
    ["司机保险（司机出）", fmtOut(book.reserve), "negc"],
  ];
  if (book.promoSubsidy > 0) rows.push(["老客营销补贴", fmtOut(book.promoSubsidy), "negc"]);
  if (book.channel > 0) rows.push(["渠道成本（返佣 / 导流）", fmtOut(book.channel), "negc"]);
  if ((flow?.allyIncome ?? book.allyIncome) > 0) {
    rows.push(["盟友分账进账", fmt(flow?.allyIncome ?? book.allyIncome), "pos"]);
  }
  if ((s.arAdded ?? 0) > 0) rows.push(["企业月结记应收", fmtOut(s.arAdded), "negc"]);
  if ((flow?.arCollected ?? s.arCollected ?? 0) > 0) {
    rows.push(["企业月结回款", fmt(flow?.arCollected ?? s.arCollected), "pos"]);
  }

  const opsFixed = flow ? -flow.opsFixed : s.opsCost ?? 0;
  const laborCost = flow ? -flow.labor : s.laborCost ?? 0;
  const systemFee = flow ? -flow.systemFee : s.systemFee ?? 0;
  const eventsCash = flow?.events ?? 0;
  const warBurn = flow ? -flow.warBurn : 0;
  const accidentCash = flow ? -flow.accident : s.accidentPaid ?? 0;
  const lawsuitCash = flow ? -flow.lawsuit : 0;

  rows.push(["运营固定成本", fmtOut(opsFixed), "negc"]);
  if (laborCost > 0) rows.push(["人工（司管 + 客服）", fmtOut(laborCost), "negc"]);
  if (systemFee > 0) rows.push(["系统服务费", fmtOut(systemFee), "negc"]);
  if (eventsCash !== 0) rows.push(["夜间拍板与事件", fmt(eventsCash), eventsCash >= 0 ? "pos" : "negc"]);
  if (warBurn > 0) rows.push(["平台补贴战烧钱", fmtOut(warBurn), "negc"]);
  if (accidentCash > 0) rows.push(["事故自掏", fmtOut(accidentCash), "negc"]);
  if (lawsuitCash > 0) rows.push(["官司当晚判赔", fmtOut(lawsuitCash), "negc"]);

  // 右列用像素数字字体，没有 ★ 字形，星号放左列；用户和新增/流失分两行，窄屏不折行
  rows.push(["口碑 ★", `${s.rating0.toFixed(2)} → ${s.rating1.toFixed(2)}`, ""]);
  if (s.users0) {
    rows.push(["用户", `${s.users0} → ${s.users1}`, ""]);
    rows.push(["新增 / 流失", `+${s.usersNew} / -${s.usersGone}`, ""]);
    rows.push(["老客留存", `${(s.keep * 100).toFixed(1)}%/晚`, ""]);
  }

  // 江城晚报：事故按分层写清楚，官司写怎么应对、结果和花了多少
  const paper: string[] = [];
  for (const a of s.accidentList ?? []) {
    const who = a.heavy ? "伤人事故" : "剐蹭";
    const covered = `车主保险 ${fmt(a.jqx + a.biz)}，代驾责任险 ${fmt(a.chauffeur)}`;
    const own = a.company > 0 || a.driverPaid > 0
      ? `，公司自掏 ${fmt(a.company)}${a.driverPaid > 0 ? `、${a.driver} 摊 ${fmt(a.driverPaid)}` : ""}`
      : "，公司没再掏钱";
    paper.push(`《${a.driver} 送客途中${who}》：定损 ${fmt(a.claim)}，${covered}${own}。`);
  }
  for (const l of s.lawsuits ?? []) {
    const how = l.strategy === "lawyer" ? "请了律师" : l.strategy === "settle" ? "庭外和解" : "硬扛到底";
    const tail = l.strategy === "settle"
      ? `和解赔 ${fmt(l.payout)}`
      : l.won
        ? "法院没支持索赔，公司全身而退"
        : `判赔 ${fmt(l.payout)}`;
    const layer = l.layers > 1 ? "（平台多层转单）" : "";
    paper.push(`《${l.driver} 伤人案宣判${layer}》：公司${how}，${tail}，合计支出 ${fmt(l.cost)}。`);
  }

  const notes: string[] = [];
  if (s.lost > 4) notes.push(`有 ${s.lost} 个客人没等到司机。人手不够，或者派单太慢。`);
  if (s.late > 3) notes.push(`${s.late} 单迟到。司机离热区太远，可以去车行司机页推荐电动车或开热区预测。`);
  // 返程难（v45）：送完偏远单打不到车回城
  const strOff = s.strandedOff ?? 0;
  const strRefuse = s.strandedRefuse ?? 0;
  if (strOff + strRefuse > 0) {
    const parts: string[] = [];
    if (strOff) parts.push(`${strOff} 人干脆收工回家`);
    if (strRefuse) parts.push(`${strRefuse} 人折腾半天才回到城里，之后不肯再接远单`);
    notes.push(`返程难：${strOff + strRefuse} 名司机送完远郊单打不到车回城，${parts.join("，")}。折叠电动车和接驳车能帮他们回来。`);
  }
  // 只报人数，不点名（不列司机名单）
  if (s.quits.length) notes.push(`今晚有 ${s.quits.length} 名司机嫌抽成太高、挣得太少，离职了。`);
  if (s.surgeQuit > 0) notes.push(`嫌贵走了 ${s.surgeQuit} 单（商圈溢价）`);
  if (s.starved > 0) notes.push(`${s.starved} 个司机干坐了一宿`);
  notes.push(...s.notes);
  const driverAcc = s.driverAccidentPaid ?? 0;
  const accPart = driverAcc > 0 ? ` 司机另行分摊事故赔款 ${fmt(driverAcc)}（已从其收入中扣除，未计入上表）。` : "";
  const costNote =
    `说明：保险按单收每单 ¥${insPerOrder}，从司机这一单的收入里扣，交给保险公司，公司不出（也可改按人包月，每人每月 ¥${insMonthly} 公司出）；` +
    `司机买电动车公司收 30% 佣金。${accPart}`;

  let head = `第 ${s.day} 晚 收工`;
  let sub = `${weather} · 早上 6:00`;
  let button = "去安排明天";
  if (s.end === "bankrupt") {
    // 历史线 D5：没有救济了，现金连续为负直接破产；完整的倒闭屏在任务 8 做
    head = "公司破产了";
    sub = `第 ${s.day} 晚结束，账上 ${fmt(s.cash0 + s.net)}。现金连着几晚为负，公司撑不下去了。`;
    button = "重开一家";
  }
  if (!notes.length && s.end !== "bankrupt") notes.push("今晚很顺。");

  return {
    head,
    sub,
    rows,
    tot: fmt(s.net),
    totNeg: s.net < 0,
    drivers: {
      count: s.drivers.length,
      avgEarn: s.drivers.length ? fmt(s.drivers.reduce((a, d) => a + d.earn, 0) / s.drivers.length) : "¥0",
      tiredCount: s.drivers.filter((d) => d.tired).length,
    },
    notes,
    paper,
    costNote,
    button,
  };
}
