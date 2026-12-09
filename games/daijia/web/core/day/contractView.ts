// 服务商合同页的视图数据（历史线任务 17）：纯函数，从剧本配置 + 快照 + 当天日期现算，客户端不存副本。
// 签 / 终止 / 答复的效果都在 sim 的命令层（signContract / terminate / answerNotice），这里只算显示。

import type { DayInfo, State } from "../api/gen";
import { gameConfig } from "../simConfig";

/** config/games/daijia.jsonc 里 contracts.defs 的一条（展示层只读这份的形状）。 */
export interface ContractDefCfg {
  key: string;
  name: string;
  offer_from: { y: number; m: number; d: number };
  offer_ch: number;
  fixed_fee: number;
  tranches: [number, number, number];
  setup_nights: number;
  open_nights: number;
  deposit: number;
  summary?: string[];
  subsidy_account?: { min_balance: number; daily_burn_per_order: number; fee_discount_per_10k: number; fee_discount_max: number };
}

export interface MonthlyCfg {
  scale_min_daily_done: number;
  safety_max_accidents: number;
  gov_min_manager_cover: number;
  complaint_max_rate: number;
  tier_by_passed: number[];
  target_notice_day: number;
}

export interface RuleChangeCfg {
  id: number;
  contract: string;
  era: string;
}

/** 装好的剧本配置里的 contracts 组；没装好（演示模式等）返回 null，页面按「配置未加载」显示。 */
export function contractsConfig(): { defs: ContractDefCfg[]; monthly?: MonthlyCfg; rule_changes?: RuleChangeCfg[] } | null {
  const cfg = gameConfig() as { contracts?: { defs?: ContractDefCfg[]; monthly?: MonthlyCfg; rule_changes?: RuleChangeCfg[] } } | null;
  const c = cfg?.contracts;
  return c && Array.isArray(c.defs) ? { defs: c.defs, monthly: c.monthly, rule_changes: c.rule_changes } : null;
}

/** 江城纪年的一个日期显示（配置里的 y/m/d）。 */
export function formatYmd(d: { y: number; m: number; d: number }): string {
  return `江城${d.y}年${d.m}月${d.d}日`;
}

/** 合同当月进度的一行（月度考核五项的「当前 / 目标」）。 */
export interface MonthProgressRow {
  name: string;
  now: string;
  goal: string;
  ok: boolean;
}

export interface ContractRow {
  key: string;
  name: string;
  /** 没开放：显示「{date} 起开放」，按钮置灰。 */
  notOfferedYet: boolean;
  offerDate: string;
  /** 已签：下面几组数据有值。 */
  signed: boolean;
  tier: number;
  tierName: string;
  deposit: number;
  /** 下一笔付款：还差几晚、说明、金额；三笔付完为 null。 */
  nextPayment: { nightsLeft: number; atNight: number; label: string; amount: number } | null;
  monthRows: MonthProgressRow[];
  solicitHits: number;
  /** 签约按钮：现金不够时置灰并写差多少。 */
  firstDue: number;
  cashShort: number;
  summary: string[];
  /** 已签且配了补贴账户：账户余额和累计充值（历史线任务 19）。 */
  subsidy: { balance: number; topupTotal: number } | null;
}

const TIER_NAMES = ["一档", "二档", "三档", "四档"];

function monthRowsOf(monthly: MonthlyCfg | undefined, managers: number, driverCount: number, month: State["contracts"][number]["month"]): MonthProgressRow[] {
  const nights = Math.max(1, month.nights);
  const cover = driverCount > 0 ? (managers * 8) / driverCount : 0;
  return [
    {
      name: "规模 · 日均平台单",
      now: (month.done / nights).toFixed(1),
      goal: `≥ ${monthly?.scale_min_daily_done ?? 25}`,
      ok: month.done / nights >= (monthly?.scale_min_daily_done ?? 25),
    },
    { name: "安全 · 平台单事故", now: String(month.accidents), goal: `≤ ${monthly?.safety_max_accidents ?? 0}`, ok: month.accidents <= (monthly?.safety_max_accidents ?? 0) },
    { name: "治理 · 司管覆盖", now: `${Math.round(cover * 100)}%`, goal: `≥ ${Math.round((monthly?.gov_min_manager_cover ?? 0.8) * 100)}%`, ok: cover >= (monthly?.gov_min_manager_cover ?? 0.8) },
    {
      name: "客诉 · 平台单投诉率",
      now: month.orders > 0 ? `${Math.round((month.complaints / month.orders) * 1000) / 10}%` : "—",
      goal: `≤ ${Math.round((monthly?.complaint_max_rate ?? 0.03) * 1000) / 10}%`,
      ok: month.orders === 0 || month.complaints / month.orders <= (monthly?.complaint_max_rate ?? 0.03),
    },
    { name: "合规 · 不私自拉客", now: `${month.solicitHits} 次`, goal: "0 次", ok: month.solicitHits === 0 },
  ];
}

/** 今天的江城日期晚于（含）开放日吗：年月日逐项比，和 sim 的 date 序号无关。 */
export function offeredToday(info: Pick<DayInfo, "yearNo" | "month" | "day">, from: { y: number; m: number; d: number }): boolean {
  if (info.yearNo !== from.y) return info.yearNo > from.y;
  if (info.month !== from.m) return info.month > from.m;
  return info.day >= from.d;
}

/** 合同页视图：每份合同一块；另带等答复的通知原文（通知卡正文用）。 */
export function contractPageView(
  st: State,
  info: Pick<DayInfo, "yearNo" | "month" | "day">,
): { rows: ContractRow[]; configLoaded: boolean; noticeEra: string | null } {
  const cfg = contractsConfig();
  if (!cfg) {
    return { rows: [], configLoaded: false, noticeEra: null };
  }
  const pending = st.contracts.find((c) => c.pendingNotice != null);
  const rule = pending ? cfg.rule_changes?.find((r) => r.id === pending.pendingNotice) : undefined;
  const rows: ContractRow[] = cfg.defs.map((d) => {
    const signed = st.contracts.find((c) => c.key === d.key);
    const firstDue = Math.round(d.fixed_fee * d.tranches[0]) + d.deposit;
    let nextPayment: ContractRow["nextPayment"] = null;
    if (signed && signed.tranchesPaid < 3) {
      const at = signed.tranchesPaid === 1 ? d.setup_nights : d.open_nights;
      nextPayment = {
        nightsLeft: Math.max(0, at - signed.nights),
        atNight: at,
        label: signed.tranchesPaid === 1 ? "系统对接完成，付第二笔" : "开城，付清第三笔",
        amount: Math.round(d.fixed_fee * d.tranches[signed.tranchesPaid]),
      };
    }
    const monthRows = signed ? monthRowsOf(cfg.monthly, st.staff?.managers ?? 0, st.drivers.length, signed.month) : [];
    return {
      key: d.key,
      name: d.name,
      notOfferedYet: !signed && !offeredToday(info, d.offer_from),
      offerDate: formatYmd(d.offer_from),
      signed: !!signed,
      tier: signed?.tier ?? 0,
      tierName: TIER_NAMES[signed?.tier ?? 0] ?? `${signed?.tier ?? 0} 档`,
      deposit: signed?.depositHeld ?? d.deposit,
      nextPayment,
      monthRows,
      solicitHits: signed?.solicitHits ?? 0,
      firstDue,
      cashShort: Math.max(0, firstDue - st.cash),
      summary: d.summary ?? [],
      subsidy: signed && d.subsidy_account ? { balance: signed.subsidyBalance, topupTotal: signed.subsidyTopupTotal } : null,
    };
  });
  return { rows, configLoaded: true, noticeEra: rule?.era ?? null };
}
