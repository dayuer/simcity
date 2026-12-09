// 白天界面用的规则表。表本身全部来自 sim 的 tables_json（单一来源），
// 这里只有类型和几张卡的文案（原型里 t/d/a 本来就是显示层的函数）。

import type { Driver, DriverTier, State } from "../api/gen";

export interface FarePlanDef {
  n: string;
  /** 四个时段的起步价，顺序同 FARE_TIER_FROM_MIN（22 点前 / 22 点 / 23 点 / 0 点后）。 */
  base: number[];
  baseKm: number;
  blockKm: number;
  blockFee: number;
  waitFreeMin: number;
  waitPerMin: number;
  returnPct: number;
  dem: number;
  mult: number;
  d: string;
}

/** 某个游戏分钟落在第几档起步价（与 sim::fare_tier_of 一致）。tierFromMin 来自 sim 的价目表（tables.fareTierFromMin）。 */
export function fareTierOf(tMin: number, tierFromMin: readonly number[]): number {
  let idx = 0;
  tierFromMin.forEach((from, i) => {
    if (tMin >= from) idx = i;
  });
  return idx;
}


export interface TierDef {
  tier: DriverTier;
  key: "bronze" | "silver" | "gold" | "king";
  name: string;
  minStars: number;
  minOrders: number;
  vipLong: boolean;
  dispatchBonus: number;
}

export interface Tables {
  owlShare: number;
  prices: { n: string; mult: number; dem: number; d: string }[];
  farePlans: FarePlanDef[];
  /** 起步价各时段的起始时刻（游戏分钟，跨零点继续累加）。 */
  fareTierFromMin: number[];
  fareTierLabels: string[];
  takes: { v: number; n: string; d: string }[];
  ops: { key: string; cat: string; n: string; d: string; fixed: number | null; cost: string | null; minRate: number | null }[];
  ups: { key: string; n: string; cost: number; d: string }[];
  cards: { op: string | null; k: string | null; minCh: number }[];
  buffs: { k: string; n: string; d: string }[];
  chapters: {
    n: number;
    key: string;
    t: string;
    intro: string;
    /** 窗口（含两端），江城纪年。 */
    from: { y: number; m: number; d: number };
    to: { y: number; m: number; d: number };
    /** 窗口首尾的日期序号（city::calendar::ordinal；时间轴算进度用）。 */
    fromOrd: number;
    toOrd: number;
    goals: { metric: string; cmp: "lt" | "gt"; v: number }[];
    keys: string[];
    ops: string[];
    ups: string[];
    suggestAfter: number;
  }[];
  freePlay: { t: string; intro: string };
  /** 现金连续几晚为负就倒闭（D5）。 */
  bankruptDays: number;
  /** 成长名号五档（D11，看板显示；取满足门槛的最后一档）。 */
  titles: { n: string; minDrivers: number; minShare: number }[];
  milestones: number[];
  hireCost: number;
  /** 熟手司机招聘价（★4.85 即战力；rw-spec §4）。 */
  seniorHireCost: number;
  /** 招人可选押金（元，进负债，离职退还；DS-191）。 */
  hireDeposit?: number;
  /** 入职培训星级加成（DS-191）。 */
  trainingStarsBonus?: number;
  adsCost: number;
  freeDays: number;
  /** 代驾责任险（历史线任务 18）：按单/按人包月二选一，出险满不保、赔付率连续三月解约、私了不赔。 */
  insurance: {
    perOrder: number;
    monthlyPerHead: number;
    maxStrikes: number;
    badRatio: number;
    badMonthsDrop: number;
    excluded: string[];
  };
  /** 夜晚储备的自动补充（服务器计时；这里只用来写说明）：每 intervalMin 分钟补 1 晚，最多存 cap 晚，每天最多自动补 dailyMax 晚。 */
  charges: { cap: number; intervalMin: number; dailyMax: number };
  ebikePrice: number;
  ebikeComm: number;
  maxDrivers: number;
  /** 显示层用的天气名和提示（图例；季节 / 节日改读 wasm 的 day_info_json）。 */
  weather: Record<string, { n: string; dem: number; tip: string; zone: Record<string, number> }>;
  venueNames: [string, string][];
  dowMult: number[];
  infoFee: number;
  vipStars: number;
  tiers: TierDef[];
  buffMax: number;
  /** 签约商户每单返佣档位（元/单）与对应单量倍率。 */
  partnerRebates: number[];
  partnerRebateMults: number[];
  /** 「现金能撑几晚」低于它时预警；估算用的日烧钱下限、最长推演晚数、应收账期。 */
  cashRunwayWarnNights: number;
  runwayMinBurn: number;
  runwayHorizonNights: number;
  receivableDays: number;
  /** 兼职司机单晚折算工时。 */
  shiftHours: number;
  /** 免佣期（抽成档 0）招普通司机的价格。 */
  hireCostFreeTake: number;
  /** 兼职司机上线概率的参数（与 sim::driver_online_prob 一致）。 */
  online: {
    base: number;
    perYuan: number;
    cap: number;
    badWxMult: number;
    floor: number;
    newcomerHourlyBase: number;
    takeFallback: number;
  };
  /** 连横：跨界渠道（签约费来自 sim 配置）。 */
  channels: { key: "insurance" | "bank" | "dealer4s" | "liquor"; name: string; desc: string; cost: number }[];
  /** 树大招风威胁度档位（来自 sim 配置）：低于 watch 为低，达到 target 为高。 */
  threat: { watch: number; target: number };
  /** 跨周官司费用配置（来自 sim 配置，避免前端硬编码漂移）。 */
  lawsuit: { lawyerFee: number; settleShare: number };
  /** 合纵与吞并：结盟费、可收购的对手现金线、收购价（来自 sim 配置）。 */
  alliance: {
    fee: number;
    minUsers: number;
    minDrivers: number;
    channelMinUsers: number;
    channelMinDrivers: number;
    acquireCashThreshold: number;
    acquireBaseCost: number;
    acquirePerDriverCost: number;
    overflowSplitRate: number;
    /** 每家盟友一晚最多接 司机数 × overflowCapPerDriver 张溢出单。 */
    overflowCapPerDriver: number;
    /** 盟友完单率：★4.5 时 allyDoneBase，每 0.1 星 ±allyDonePerTenth，限制在 [allyDoneMin, allyDoneMax]。 */
    allyDoneBase: number;
    allyDonePerTenth: number;
    allyDoneMin: number;
    allyDoneMax: number;
  };
  /** 司机留存与招募广告（v46，来自 sim 配置 retention）。 */
  retention: {
    /** 城市平均预期时薪（元/在线小时）。 */
    expectHourly: number;
    /** 能容忍的空驶率。 */
    idleTol: number;
    /** 士气低于这条线算「有离职风险」。 */
    riskMorale: number;
    recruitCost: number;
    recruitNights: number;
    recruitMaxLeft: number;
    /** 投放期间每晚摇几次；每次来人概率 = recruitBaseP × 车队时薪 ÷ 预期，最高 recruitPMax。 */
    recruitTries: number;
    recruitBaseP: number;
    recruitPMax: number;
  };
  /** 调度页签（规格 2026-11-21）：策略、溢价上限选项、偏远单公里线、干坐惩罚口径。 */
  dispatch: {
    strategies: { key: "nearest" | "quality" | "idle"; n: string; d: string }[];
    surgeCapOptions: number[];
    surgeCapDefault: number;
    remoteKm: number;
    starveMinHours: number;
    starveTrips: number;
  };
  metrics: Record<string, { n: string; d: string }>;
  /** 人力成本：司管开岗 + 雇人 + 每晚工资、管理半径；客服按事项量雇人（DS-288）。 */
  staff: StaffCfg;
  /** 系统服务费：按近 N 晚完成单数分档按单收，热区预测另加每单费（DS-288）。 */
  system: SystemCfg;
}

export interface StaffCfg {
  /** 开设司管岗位的一次性费用（含第 1 名司管）。 */
  managerSetupCost: number;
  /** 岗位已开后再雇一名司管的招聘费。 */
  managerHireCost: number;
  /** 每名司管每晚的工资。 */
  managerWage: number;
  /** 管理半径：每名司管覆盖几个司机。 */
  managerSpan: number;
  /** 老板自己每晚顺手处理几件事项。 */
  bossCases: number;
  csHireCost: number;
  csWage: number;
  /** 每名客服每晚处理几件。 */
  csCases: number;
  /** 积压超过几晚后升级。 */
  escalateNights: number;
  /** 各类事项每起算几件工作量。 */
  caseWeight: { complaint: number; incident: number; lightAccident: number; heavyAccident: number };
}

export interface SystemCfg {
  /** 分档的统计窗口（晚数）。 */
  feeWindowNights: number;
  /** [近 N 晚完成单数起点, 每单费]。 */
  feeTiers: [number, number][];
  heatPerOrder: number;
}

export const DOW = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];

/** 计算司机当前等级定义。 */
export function driverTierOf(
  stars: number,
  orders: number,
  tiers: TierDef[],
): TierDef {
  for (let i = tiers.length - 1; i >= 0; i--) {
    const t = tiers[i]!;
    if (stars + 1e-9 >= t.minStars && orders >= t.minOrders) {
      return t;
    }
  }
  return tiers[0]!;
}

/** 距下一级还差什么（满级返回“已满级”）。 */
export function nextTierGap(
  stars: number,
  orders: number,
  tiers: TierDef[],
): string {
  const cur = driverTierOf(stars, orders, tiers);
  const idx = tiers.findIndex((t) => t.tier === cur.tier);
  const next = idx >= 0 && idx + 1 < tiers.length ? tiers[idx + 1]! : null;
  if (!next) return "已满级";
  const parts: string[] = [];
  if (stars + 1e-9 < next.minStars) {
    parts.push(`★差 ${(next.minStars - stars).toFixed(2)}`);
  }
  if (orders < next.minOrders) {
    parts.push(`差 ${next.minOrders - orders} 单`);
  }
  return `距${next.name}：${parts.join(" · ")}`;
}

/** 按等级统计人数，并合并新手（青铜+白银）/ 老手（黄金+王者）。 */
export function summarizeTiers(drivers: Pick<Driver, "stars" | "orders">[], tiers: TierDef[]) {
  const counts = { bronze: 0, silver: 0, gold: 0, king: 0 };
  for (const d of drivers) {
    const t = driverTierOf(d.stars, d.orders ?? 0, tiers);
    counts[t.key] += 1;
  }
  const novice = counts.bronze + counts.silver;
  const veteran = counts.gold + counts.king;
  const summary = `新手 ${novice}（青铜 ${counts.bronze} · 白银 ${counts.silver}） · 老手 ${veteran}（黄金 ${counts.gold} · 王者 ${counts.king}）`;
  return { ...counts, novice, veteran, summary };
}

/** 里程碑门槛（超过表长后按原型 2.5 倍递增）。 */
export function milestoneAt(tables: Tables, i: number): number {
  return i < tables.milestones.length
    ? tables.milestones[i]
    : 100000 * Math.pow(2.5, i - tables.milestones.length + 1);
}

/** 晨间卡 / 特殊卡的文案（显示层；效果在 sim 的 command 层）。 */
export const CARD_TEXT: Record<string, { t: string; d: (st: CardCtx) => string; a: [string, string] }> = {
  coupon: { t: "市场部提案：新人券", d: () => "市场部想做「新客首单立减 ¥15」，拉一波从没叫过代驾的人。", a: ["开始做", "先不做"] },
  ground: { t: "地推公司报价", d: () => "可以派 3 个地推晚上在酒吧街、餐饮街门口扫码送券，¥45 一晚。", a: ["雇", "不雇"] },
  referral: { t: "运营提案：老带新", d: () => "让老客户邀请朋友，双方各得 ¥10 券。用户越多，拉来的人越多。", a: ["上线", "不上"] },
  partner_food: { t: "餐饮街老板上门", d: () => "老板想合作：店员帮喝了酒的客人叫你家代驾，每单返他 ¥3。签下来整条餐饮街都会跟进。", a: ["签约", "婉拒"] },
  partner_night: { t: "酒吧街经理来谈", d: () => "经理说可以让服务员给客人推你家代驾，每单返他 ¥3。", a: ["签约", "婉拒"] },
  enterprise: { t: "企业想签月结", d: () => "环球大厦几家公司想签月结，晚上应酬完直接记账。口碑要一直保持在 ★4.6 以上。", a: ["签", "不签"] },
  member: { t: "推出会员储值卡？", d: () => "充 300 送 50，把老客户绑住。会员系统运营成本 ¥40/晚。", a: ["推出", "不推"] },
  recall: { t: "数据报告：老客户在流失", d: (c) => `上周大约有 ${Math.round(c.users * 0.035 * 7)} 个老客户没再下单。发召回券吗？¥30/晚。`, a: ["发", "不发"] },
  surge: { t: "要不要恶劣天气加价？", d: () => "同行雨雪天都加价。车费 ×1.3，但会有客人嫌贵。", a: ["跟着加价", "不加"] },
  rush: { t: "司机想要冲单奖", d: () => "司机们说别家有「一晚跑满 8 单奖 ¥30」。", a: ["也搞冲单奖", "不搞"] },
  peak: { t: "高峰补贴提案", d: () => "晚上 10 点到凌晨 1 点最缺人。每单补司机 ¥3，大家更愿意出来跑。", a: ["补", "不补"] },
  shuttle: { t: "租一辆接驳面包车？", d: () => "司机送完客人要自己骑车回城。租辆面包车沿主路接他们，回程快一倍，¥75/晚。", a: ["租", "不租"] },
  complainTake: { t: "司机联名提意见", d: (c) => `司机们说 ${c.takeName} 的抽成太高，想降一档。`, a: ["降一档", "维持（全员士气 -12）"] },
  license: { t: "交管部门新规", d: (c) => `代驾司机要持证上岗，培训考证每人 ¥100，一共 ¥${c.driverCount * 100}。`, a: ["统一办证", "先拖着（可能被罚 ¥800）"] },
  media: { t: "本地电视台想拍专题", d: () => "电视台想拍一期「深夜代驾人」，要跟拍你的司机一晚。", a: ["配合拍摄", "婉拒"] },
};

export interface CardCtx {
  users: number;
  takeName: string;
  driverCount: number;
}

export const OPENING_TEXT = {
  t: "开业：司机怎么抽成？",
  d: (c: { infoFee: number; hireFree: number; hireCost: number; freeDays: number }) =>
    `开业期可以对司机免佣：司机每单只交 ¥${c.infoFee} 信息费，招人只要 ¥${c.hireFree}、士气高，但公司几乎不赚车费钱。也可以一开始就按 15% 抽成，招人 ¥${c.hireCost}。免佣最多用到第 ${c.freeDays} 晚。`,
  a: ["开业免佣，先把司机招起来", "正常抽成 15%"] as [string, string],
};

/** 收益倍率（原型 incomeMult，显示用）。 */
export function incomeMult(
  st: { buffs: Record<string, number>; ops: Record<string, boolean>; adsLeft: number },
  owlShare: number,
): number {
  const b = (k: string) => st.buffs[k] || 0;
  const fare = 1 + 0.1 * b("brand");
  const vol =
    (1 + 0.15 * b("owl") * owlShare) *
    (st.ops.member ? 1.08 : 1) *
    (st.adsLeft > 0 ? 1.22 : 1);
  return fare * vol;
}

/** 司管 + 客服每晚工资（不看当晚有没有出工，DS-284/285 照付）。 */
export function staffWage(
  staff: { managers: number; cs: number } | undefined,
  tables: Pick<Tables, "staff">,
): number {
  if (!staff) return 0;
  return staff.managers * tables.staff.managerWage + staff.cs * tables.staff.csWage;
}

/** 今晚收工至少要付多少（运营固定成本 + 司管/客服工资；DS-171 保险按完成单数扣，不计入）。
 *  系统服务费按昨晚单量另估（`systemFeeEstimate`），标「约」，不并进这个数。 */
export function nightFixedCost(
  st: {
    drivers: { shiftOff?: boolean }[];
    ops: Record<string, boolean>;
    staff?: { managers: number; cs: number };
  },
  tables: Tables,
): number {
  let c = 0;
  for (const op of tables.ops) {
    if (st.ops[op.key] && op.fixed) c += op.fixed;
  }
  return c + staffWage(st.staff, tables);
}

/** 司管管理半径：覆盖几名司机。 */
export function managerCover(tables: Pick<Tables, "staff">, managers: number): number {
  return Math.max(0, managers) * tables.staff.managerSpan;
}

/** 客服每晚能办几件（老板 + 客服）。 */
export function caseCapacity(
  tables: Pick<Tables, "staff">,
  cs: number,
): number {
  return tables.staff.bossCases + Math.max(0, cs) * tables.staff.csCases;
}

/** 还没办完的事项件数（客服积压）。 */
export function caseBacklog(st: { cases?: { weight: number }[] }): number {
  return (st.cases ?? []).reduce((a, c) => a + c.weight, 0);
}

/** 近 N 晚窗口里按单量算的每单系统费（与 sim::rules::system::rate_for 同一口径）。 */
export function systemRate(
  tables: Pick<Tables, "system">,
  windowOrders: number,
): number {
  let rate = tables.system.feeTiers[0]?.[1] ?? 0;
  for (const [from, yen] of tables.system.feeTiers) {
    if (windowOrders + 1e-9 >= from) rate = yen;
  }
  return rate;
}

/** 下一晚系统服务费的估算（「约」）：按近 N 晚窗口合计定档、按昨晚完成单数收，含热区预测附加费。 */
export function systemFeeEstimate(
  st: { orders30?: number[]; up?: Record<string, boolean> },
  tables: Pick<Tables, "system">,
): number {
  const win = st.orders30 ?? [];
  const last = win.length > 0 ? win[win.length - 1]! : 0;
  const rate = systemRate(tables, win.reduce((a, b) => a + b, 0));
  const per = rate + (st.up?.heat ? tables.system.heatPerOrder : 0);
  return Math.round(last * per);
}

/** 招人费用（免佣期用 hireCostFreeTake，原型 hireCost）。 */
export function hireCostOf(take: number, tables: Pick<Tables, "hireCost" | "hireCostFreeTake">): number {
  return take === 0 ? tables.hireCostFreeTake : tables.hireCost;
}

/** 指标格式化（原型 METRIC.f + 第 4–7 章新增指标）。 */
export function metricFmt(key: string, v: number): string {
  switch (key) {
    case "lostRate": return Math.round(v * 100) + "%";
    case "cac": return "¥" + v.toFixed(1);
    case "keep": return (v * 100).toFixed(1) + "%";
    case "pickup": return v.toFixed(1) + " 分钟";
    case "idleRide": return Math.round(v * 100) + "%";
    case "marginPerOrder": return "¥" + v.toFixed(1);
    case "cashRunway": return v.toFixed(1) + " 晚";
    case "rating": return "★" + v.toFixed(2);
    case "ownShare": return Math.round(v * 100) + "%";
    case "driverPay": return "¥" + Math.round(v);
    case "quitRate": return (v * 100).toFixed(1) + "%";
    case "managerCoverage": return Math.round(v * 100) + "%";
    case "caseBacklog": return Math.round(v) + " 件";
    case "laborShare": return (v * 100).toFixed(1) + "%";
    case "sysFeePerOrder": return "¥" + v.toFixed(2);
    default: return String(Math.round(v));
  }
}

/** 当前生效的价格方案（DS-183）。 */
export function effectiveFarePlan(st: State, tables: Pick<Tables, "farePlans">): FarePlanDef {
  const list = tables.farePlans;
  const idx = Math.max(0, Math.min(list.length - 1, st.farePlan ?? 1));
  return list[idx]!;
}

/** 按价格方案算一单车费（与 sim::compute_fare 一致）。tMin 是下单时刻（游戏分钟）。 */
export function computeFare(
  plan: FarePlanDef,
  tierFromMin: readonly number[],
  km: number,
  tMin: number,
  isLong: boolean,
  waitMin = 0,
): { base: number; extraKm: number; waitFee: number; returnFee: number; total: number } {
  const base = plan.base[fareTierOf(tMin, tierFromMin)] ?? plan.base[0] ?? 0;
  const over = Math.max(0, km - plan.baseKm);
  const blocks = over > 1e-9 ? Math.ceil(over / plan.blockKm - 1e-9) : 0;
  const extraKm = blocks * plan.blockFee;
  const waitFee = Math.max(0, waitMin - plan.waitFreeMin) * plan.waitPerMin;
  const returnFee = isLong ? (base + extraKm) * plan.returnPct : 0;
  return { base, extraKm, waitFee, returnFee, total: base + extraKm + waitFee + returnFee };
}

/** 价格方案的示例车费文案：23 点高峰的短途和长途。 */
export function farePlanExamples(
  plan: FarePlanDef,
  tables: Pick<Tables, "fareTierFromMin">,
): { shortText: string; longText: string } {
  const peak = 23 * 60 + 30;
  const shortFare = Math.round(computeFare(plan, tables.fareTierFromMin, 3, peak, false, 0).total);
  const longFare = Math.round(computeFare(plan, tables.fareTierFromMin, 40, peak, true, 0).total);
  return {
    shortText: `23点短途3km ¥${shortFare}`,
    longText: `长途40km ¥${longFare}(含返程)`,
  };
}

/** 起步价价目表一行：「¥39 / 59 / 79 / 99（22 点前 / 22 点 / 23 点 / 0 点后）」。 */
export function fareTierText(plan: FarePlanDef, tables: Pick<Tables, "fareTierLabels">): string {
  return `起步 ¥${plan.base.join(" / ")}（${tables.fareTierLabels.join(" / ")}）`;
}

type RunwayTables = Pick<Tables, "runwayMinBurn" | "runwayHorizonNights" | "receivableDays"> &
  Partial<Pick<Tables, "staff" | "system">>;

function systemNightFeeEst(st: State, system: SystemCfg): number {
  const arr = st.orders30 ?? [];
  if (!arr.length) return 0;
  const done = arr[arr.length - 1] ?? 0;
  if (done === 0) return 0;
  const total = arr.reduce((a, b) => a + b, 0);
  let rate = 0;
  for (const [minOrders, fee] of system.feeTiers) {
    if (total >= minOrders) rate = fee;
  }
  const heatRate = st.up?.heat ? system.heatPerOrder : 0;
  return done * (rate + heatRate);
}

/** 结合现金、应收账款、固定人工与系统服务费估算「现金能撑几晚」（与 sim::cash_runway 一致）。 */
export function cashRunway(st: State, tables: RunwayTables): number {
  if (st.cash <= 0) return 0;
  const stat = st.stat;
  const minBurn = tables.runwayMinBurn;
  const staffExtra = tables.staff
    ? (st.staff?.managers ?? 0) * tables.staff.managerWage + (st.staff?.cs ?? 0) * tables.staff.csWage
    : 0;
  const systemExtra = tables.system ? systemNightFeeEst(st, tables.system) : 0;
  const extraBurn = staffExtra + systemExtra;
  const baseBurn =
    (stat.nights > 0 && stat.marginSum < 0 ? Math.max(minBurn, -stat.marginSum / stat.nights) : minBurn) + extraBurn;
  let c = st.cash;
  let nights = 0;
  const ars = st.receivables ?? [];
  let remainingAr = ars.reduce((acc, r) => acc + r.amount, 0);
  for (let k = 1; k <= tables.runwayHorizonNights; k++) {
    if (remainingAr <= 0) return nights + c / baseBurn;
    const effBurn = baseBurn + remainingAr / tables.receivableDays;
    if (c < effBurn) return nights + c / effBurn;
    c -= effBurn;
    nights += 1;
    const checkDay = st.day + k;
    let collected = 0;
    for (const r of ars) {
      if (r.dueDay > st.day + k - 1 && r.dueDay <= checkDay) collected += r.amount;
    }
    if (collected > 0) {
      c += collected;
      remainingAr = Math.max(0, remainingAr - collected);
    }
  }
  return nights;
}

/** 兼职司机单晚预计上线概率（与 sim::driver_online_prob 一致，参数来自 sim 配置）。 */
export function driverOnlineProb(hourlyYuan: number, badWx: boolean, online: Tables["online"]): number {
  const base = Math.max(online.base, Math.min(online.cap, online.base + Math.max(0, hourlyYuan) * online.perYuan));
  const wxMult = badWx ? online.badWxMult : 1.0;
  return Math.max(online.floor, Math.min(online.cap, base * wxMult));
}

/** 今晚预计上线人数（与 sim::expected_online_drivers 一致）。`tonightWeather` 是今晚的天气 key（城市事实，来自 day_info_json）。 */
export function expectedOnlineDrivers(
  st: State,
  tables: Pick<Tables, "farePlans" | "takes" | "tiers" | "online" | "shiftHours">,
  tonightWeather: string | null,
): number {
  const badWx = tonightWeather ? ["rain", "storm", "snow"].includes(tonightWeather) : false;
  const plan = effectiveFarePlan(st, tables);
  const { takes, tiers, online } = tables;
  let sum = 0;
  for (const d of st.drivers) {
    if (d.shiftOff || d.training) continue;
    let hourly: number;
    if (d.nights > 0) {
      hourly = Math.max(0, d.lastEarn / tables.shiftHours);
    } else {
      const tier = driverTierOf(d.stars, d.orders, tiers);
      const idx = tier.tier === "bronze" ? 0 : tier.tier === "silver" ? 1 : tier.tier === "gold" ? 2 : 3;
      const takeIdx = st.tierTakes?.[idx] ?? st.take;
      const takeV = takes[takeIdx]?.v ?? online.takeFallback;
      hourly = online.newcomerHourlyBase * plan.mult * (1 - takeV);
    }
    sum += driverOnlineProb(hourly, badWx, online);
  }
  return Math.round(sum);
}
