import { DISTRICT_LOCKED_TEXT } from "../district/gate";
import type { State } from "../core/api/gen";
import {
  DOW,
  caseBacklog,
  cashRunway,
  effectiveFarePlan,
  expectedOnlineDrivers,
  farePlanExamples,
  fareTierText,
  incomeMult,
  summarizeTiers,
  type Tables,
} from "../core/day/tables";
import { isDistrictUnlocked } from "../district/gate";
import { platformArrived } from "../core/day/platform";
import { dayBundle } from "../core/day/dayInfo";
import { buildEveningNews, renderEveningNewsTicker } from "./eveningNews";
import { svgIcon, type PixelIconName } from "../../../../platform/web/src/ui/icons";

const fmtY = (n: number) => (n < 0 ? "-¥" : "¥") + Math.abs(Math.round(n)).toLocaleString("en-US");

/** 等待时长：不满 1 小时写分钟，否则写几小时几分钟（当天自动补充用完时要等到第二天）。 */
export const waitText = (min: number): string =>
  min < 60 ? `${min} 分钟` : `${Math.floor(min / 60)} 小时${min % 60 ? ` ${min % 60} 分钟` : ""}`;

/** 储备用完时的说明：自动补充的节奏、上限和每日额度。 */
export const chargeRuleText = (r: Tables["charges"]): string =>
  `夜晚储备${r.intervalMin === 60 ? "每小时" : `每 ${r.intervalMin} 分钟`}恢复 1 晚（最多存 ${r.cap} 晚，每天最多自动恢复 ${r.dailyMax} 晚）`;

const DOW_EXPECTATION = [
  "本周最淡，早点收单",
  "平淡过渡，稳住口碑",
  "小幅回升",
  "商务宴请多",
  "本周最忙的一晚",
  "深夜散场最集中",
  "最早收工，零点后单少",
];

export interface PreNightHudView {
  companyName: string;
  subtitle: string;
  cashText: string;
  cashNeg: boolean;
  ratingText: string;
  charges: number;
  chargesMax: number;
  chargeCountdownText: string | null;
  dowText: string;
  weatherText: string;
  chapterTitle: string;
  /** 评级目标（历史线任务 8：指标名 + 门槛），无目标（自由经营）为空数组。 */
  chapterGoals: string[];
  /** 时间轴两端的日期（江城纪年，第 2 步 formatJiangchengDate）与当前进度 0..1。 */
  windowStartText: string;
  windowEndText: string;
  windowProgress: number;
  title: string;
  chapterLastText: string;
  activeOpsCount: number;
  districtUnlocked: boolean;
  /** 万象出行已进城：进城前底栏不出现「联盟」。 */
  platformArrived: boolean;
  unreadReportsCount: number;
  canStart: boolean;
  canBatch: boolean;
  batchCount: number;
  startBtnText: string;
  startSubText: string;
  multText: string;
  ebikeCommText: string;
  insPerOrderText: string;
  costHint: string;
  tierSummary: string;
  tierNote: string;
  receivableText: string;
  receivableNote: string;
  partnerRebateText: string;
  partnerRebateNote: string;
  fareStructText: string;
  fareStructNote: string;
  expectedOnlineText: string;
  expectedOnlineNote: string;
  depositBalanceText: string;
  depositBalanceNote: string;
  cashRunwayText: string;
  cashRunwayWarn: boolean;
  eveningNews: string[];
  /** 客服积压件数：> 0 时白天顶栏出红点（DS-288）。 */
  caseBacklog: number;
  /** 树大招风威胁度（0..1，DS-298）。 */
  threat: number;
  threatLevel: "green" | "yellow" | "red";
  threatLabel: string;
}

export function preNightHudView(
  st: State,
  tables: Tables,
  opts: {
    companyName: string | null;
    charges: number;
    nextChargeMin?: number | null;
    unreadReportsCount: number;
  },
): PreNightHudView {
  const chDef = st.ch < tables.chapters.length ? tables.chapters[st.ch] : null;
  const bundle = dayBundle();
  const day = bundle.view;
  const wxd = tables.weather[day.info.weather] ?? { n: "晴", dem: 1.0, tip: "单量正常", zone: {} };
  const wxN = wxd.n;
  const wxTip = wxd.tip.replace(/。+$/, "");
  const hotLot = "酒吧街";

  // 成长名号（D11）：门槛来自 tables.titles（与 sim 的 title_of 同式）
  const hitTitle = [...tables.titles].reverse().find((t) => st.drivers.length >= t.minDrivers && st.playerShare >= t.minShare);
  const levelTitle = hitTitle?.n ?? tables.titles[0]?.n ?? "个体户";

  const charges = Math.max(0, Math.min(8, opts.charges));
  const waitMin = opts.nextChargeMin ?? null;
  const chargeRule = tables.charges;
  const chargeCountdownText =
    charges < chargeRule.cap && waitMin !== null ? (waitMin < 60 ? `${waitMin}m后+1` : `${Math.ceil(waitMin / 60)}h后+1`) : null;

  // 时间轴（历史线任务 8）：左右两端是本章窗口的首尾日，当前点按日期序号（tables 里带 fromOrd/toOrd）
  const fd = (d: { y: number; m: number; d: number }) => `江城${d.y}年${d.m}月${d.d}日`;
  const windowStartText = chDef ? fd(chDef.from) : "";
  const windowEndText = chDef ? fd(chDef.to) : "";
  const windowProgress = chDef
    ? Math.min(1, Math.max(0, (st.date - chDef.fromOrd + 1) / (chDef.toOrd - chDef.fromOrd + 1)))
    : 1;
  const chapterGoals = (chDef?.goals ?? []).map((g) => `${tables.metrics[g.metric]?.n ?? g.metric} ${g.cmp === "lt" ? "低于" : "高于"} ${g.v}`);

  const lastAvgWait =
    st.stat.nights > 0 && st.stat.waitN > 0
      ? `昨晚 ${Math.round(st.stat.waitSum / st.stat.waitN)} 分钟`
      : `第 ${st.day} 晚待命`;

  // 决定 auto-dispatch-always：跑完 ×N 不再以买了智能派单为条件，仅要求储备 >= 2
  const canBatch = charges >= 2;
  const batchCount = charges;
  const activeOps = Object.values(st.ops).filter(Boolean).length;

  const totalAr = (st.receivables ?? []).reduce((s, r) => s + r.amount, 0);
  const totalDeposit = (st.drivers ?? []).reduce((s, d) => s + (d.deposit ?? 0), 0);
  const partnerSigned = !!(st.ops?.partner_food || st.ops?.partner_night);
  const yenOf = (i: number) => tables.partnerRebates[Math.max(0, Math.min(tables.partnerRebates.length - 1, i))] ?? tables.partnerRebates[0]!;
  const foodYen = yenOf(st.partnerRebate ?? 0);
  const nightYen = yenOf(st.partnerRebateNight ?? st.partnerRebate ?? 0);
  const rebateParts = [
    st.ops?.partner_food ? `餐饮 ¥${foodYen}` : null,
    st.ops?.partner_night ? `酒吧 ¥${nightYen}` : null,
  ].filter(Boolean);
  const plan = effectiveFarePlan(st, tables);
  const ex = farePlanExamples(plan, tables);
  const expectedOnline = expectedOnlineDrivers(st, tables, day.info.weather);
  const runway = cashRunway(st, tables);
  // 玩家可见的日期（D1）+ 当天日子名：「江城二年 五月二日（三月三十）周一 · 劳动节」
  const dowText = day.name ? `${day.date} · ${day.name}` : day.date;

  const threat = st.threat ?? 0;
  let threatLevel: "green" | "yellow" | "red" = "green";
  let threatLabel = "威胁 低";
  if (threat >= 0.6) {
    threatLevel = "red";
    threatLabel = "威胁 高";
  } else if (threat >= 0.25) {
    threatLevel = "yellow";
    threatLabel = "威胁 中";
  }

  return {
    companyName: (opts.companyName ?? "").trim() || "夜鹰代驾",
    subtitle: `${levelTitle} · 第 ${st.day} 晚`,
    cashText: fmtY(st.cash),
    cashNeg: st.cash < 0,
    ratingText: (st.rating / 10).toFixed(2),
    charges,
    chargesMax: chargeRule.cap,
    chargeCountdownText,
    dowText,
    weatherText: `${DOW_EXPECTATION[day.demandDow] ?? ""} · 今晚${wxN} · ${wxTip} · 热点${hotLot}`,
    chapterTitle: chDef ? `第 ${chDef.n} 章 · ${chDef.t}` : "自由经营",
    chapterGoals,
    windowStartText,
    windowEndText,
    windowProgress,
    title: levelTitle,
    chapterLastText: lastAvgWait,
    activeOpsCount: activeOps,
    districtUnlocked: isDistrictUnlocked(st),
    platformArrived: platformArrived(st),
    unreadReportsCount: opts.unreadReportsCount,
    canStart: charges > 0,
    canBatch,
    batchCount,
    startBtnText: charges > 0 ? "开始今晚" : `下一晚还要 ${waitText(Math.max(1, waitMin ?? chargeRule.intervalMin))}`,
    startSubText: charges > 0 ? "消耗 1 晚储备 · 开车不玩，接单不玩" : chargeRuleText(chargeRule),
    multText: `×${incomeMult(st, tables.owlShare).toFixed(2)}`,
    ebikeCommText: fmtY(st.ebikeComm ?? 0),
    insPerOrderText: `¥${tables.insurance.perOrder}/单`,
    costHint: `每单保险 ¥${tables.insurance.perOrder} 从司机这一单的收入里扣（公司不出）；推荐司机买电动车收 30% 佣金。`,
    tierSummary: summarizeTiers(st.drivers, tables.tiers).summary,
    tierNote: "高等级派单优先；黄金以上可接 VIP 与长途单。",
    receivableText: `应收账款 ${fmtY(totalAr)}`,
    receivableNote: "企业月结单满 30 晚回款，不入当晚现金，垫资过多会压低现金能撑几晚。",
    partnerRebateText: partnerSigned ? `商户返佣 ${rebateParts.join(" · ")}/单` : "商户返佣 未签约",
    partnerRebateNote: "签约商户返佣越高商圈单量越多，但每单毛利越薄。",
    fareStructText: `客单价构成：${plan.n}（${ex.shortText} / ${ex.longText}）`,
    fareStructNote: `${fareTierText(plan, tables)}含 ${plan.baseKm}km；超程每 ${plan.blockKm}km +¥${plan.blockFee}（不足一段按一段）；免费等 ${plan.waitFreeMin} 分钟后 ¥${plan.waitPerMin}/分；长途返程 +${Math.round(plan.returnPct * 100)}%。`,
    expectedOnlineText: `今晚预计上线 ${expectedOnline} 人`,
    expectedOnlineNote: "兼职司机按近期时薪与天气决定上线，雨雪天减少，轮休强制不上线。",
    depositBalanceText: `押金余额 ${fmtY(totalDeposit)}`,
    depositBalanceNote: "招人收 ¥300 押金进负债（离职退还），可降低低士气离职率。",
    cashRunwayText: `现金能撑 ${runway.toFixed(1)} 晚`,
    cashRunwayWarn: runway < tables.cashRunwayWarnNights,
    eveningNews: buildEveningNews(st),
    caseBacklog: caseBacklog(st),
    threat,
    threatLevel,
    threatLabel,
  };
}

export interface PreNightHudCallbacks {
  onOpenCompany: () => void;
  /** 顶栏威胁度标：点开展示谁在盯你与最近敌对行动（DS-298）。 */
  onOpenThreat?: () => void;
  onOpenChapter: () => void;
  onOpenShop: () => void;
  /** 顶栏客服积压红点：点开直接进车行的「系统」页（DS-288）。 */
  onOpenStaff?: () => void;
  /** 战报面板（里面还有「排行」页签）。 */
  onOpenReports: () => void;
  /** 经营面板：看板（用户数、司机时薪等核心指标）、活动、价格方案。 */
  onOpenDashboard?: () => void;
  /** 平台与联盟面板（W6/DS-227）。 */
  onOpenPlatform?: () => void;
  onStartNight: () => void;
  onBatchNight: (count: number) => void;
  /** 储备用完时：看 30 秒广告马上开下一晚。 */
  onWatchAd?: () => void;
}

export function renderPreNightHud(
  topRoot: HTMLElement,
  midRoot: HTMLElement,
  bottomRoot: HTMLElement,
  v: PreNightHudView,
  cb: PreNightHudCallbacks,
): void {
  const doc = topRoot.ownerDocument;

  // --- 1. 顶部资源栏 + 天气胶囊 ---
  topRoot.replaceChildren();
  const resBar = doc.createElement("div");
  resBar.className = "hud-res-bar";

  // 公司名只是展示，不再可点；公司信息、价格方案、声音、账号都从右边明显的「设置」按钮进
  const companyBtn = doc.createElement("div");
  companyBtn.className = "px-panel hud-company-btn";
  const emblem = doc.createElement("span");
  emblem.className = "hud-emblem";
  emblem.textContent = "鹰";
  const compMeta = doc.createElement("span");
  compMeta.className = "hud-company-meta";
  const compName = doc.createElement("span");
  compName.className = "hud-company-name";
  compName.textContent = v.companyName;
  const compSub = doc.createElement("span");
  compSub.className = "hud-company-sub";
  compSub.textContent = v.subtitle;
  compMeta.append(compName, compSub);
  companyBtn.append(emblem);
  // 客服积压：公司徽章旁的红点，点开去车行系统页加客服（DS-288）
  if (v.caseBacklog > 0) {
    const alert = doc.createElement("button");
    alert.type = "button";
    alert.className = "hud-staff-alert";
    alert.dataset.hudBtn = "staff-alert";
    alert.setAttribute("aria-label", `客服积压 ${v.caseBacklog} 件，点开去车行加客服`);
    const dot = doc.createElement("i");
    dot.className = "hud-staff-dot";
    const num = doc.createElement("span");
    num.className = "hud-staff-alert-num num";
    num.textContent = v.caseBacklog > 99 ? "99+" : String(v.caseBacklog);
    alert.append(dot, num);
    alert.addEventListener("click", () => cb.onOpenStaff?.());
    companyBtn.append(alert);
  }

  // 树大招风威胁度标：绿/黄/红标，点开展示谁在盯你与上一招（DS-298、DS-312）
  // 挪到第二行（天气条右侧），避免在顶栏挤占/遮挡现金数字
  const threatBadge = doc.createElement("button");
  threatBadge.type = "button";
  threatBadge.className = `px-panel hud-threat-badge threat-${v.threatLevel}`;
  threatBadge.dataset.hudBtn = "threat-badge";
  threatBadge.setAttribute("aria-label", `威胁度：${v.threatLabel} (${Math.round(v.threat * 100)}%)`);
  const threatDot = doc.createElement("span");
  threatDot.className = "threat-dot";
  const threatTxt = doc.createElement("span");
  threatTxt.className = "threat-txt";
  threatTxt.textContent = v.threatLabel;
  threatBadge.append(threatDot, threatTxt);
  threatBadge.addEventListener("click", (e) => {
    e.stopPropagation();
    cb.onOpenThreat?.();
  });

  companyBtn.append(compMeta);

  const settingsBtn = doc.createElement("button");
  settingsBtn.type = "button";
  settingsBtn.className = "px-panel hud-settings-btn";
  settingsBtn.dataset.hudBtn = "settings";
  settingsBtn.setAttribute("aria-label", "设置");
  const settingsLabel = doc.createElement("span");
  settingsLabel.className = "hud-settings-label";
  settingsLabel.textContent = "设置";
  settingsBtn.append(svgIcon("gear", 20), settingsLabel);
  settingsBtn.addEventListener("click", cb.onOpenCompany);

  const pills = doc.createElement("div");
  pills.className = "hud-pills";

  const makePill = (icon: PixelIconName, text: string, extraClass = "", sub?: string | null) => {
    const pill = doc.createElement("div");
    pill.className = "px-panel hud-pill" + (extraClass ? " " + extraClass : "");
    pill.append(svgIcon(icon, 14));
    const col = doc.createElement("span");
    col.className = "hud-pill-col";
    const val = doc.createElement("span");
    val.className = "hud-pill-val num";
    val.textContent = text;
    col.append(val);
    if (sub) {
      const s = doc.createElement("span");
      s.className = "hud-pill-sub num";
      s.textContent = sub;
      col.append(s);
    }
    pill.append(col);
    return pill;
  };

  pills.append(
    makePill("coin", v.cashText, v.cashNeg ? "neg" : "pos"),
    makePill("star", v.ratingText),
    makePill("moon", `${v.charges}/${v.chargesMax}`, "", v.chargeCountdownText),
  );

  resBar.append(companyBtn, pills, settingsBtn);

  const wxRow = doc.createElement("div");
  wxRow.className = "px-panel hud-wx-pill";
  wxRow.append(svgIcon("weather", 14));
  const dowTag = doc.createElement("span");
  dowTag.className = "hud-dow-tag";
  dowTag.textContent = v.dowText;
  const wxText = doc.createElement("span");
  wxText.textContent = v.weatherText;
  wxRow.append(dowTag, wxText);

  const subRow = doc.createElement("div");
  subRow.className = "hud-sub-row";
  subRow.style.cssText = "display:flex;align-items:center;justify-content:space-between;gap:6px;";
  subRow.append(wxRow, threatBadge);

  const ticker = renderEveningNewsTicker(doc, v.eveningNews);
  topRoot.append(resBar, subRow, ticker);

  // --- 2. 看板：任务追踪；操作台：4 个图标按钮（放到底部） ---
  midRoot.replaceChildren();

  const tracker = doc.createElement("button");
  tracker.type = "button";
  tracker.className = "px-panel hud-tracker";
  tracker.setAttribute("aria-label", "查看章节目标");
  const trTitle = doc.createElement("div");
  trTitle.className = "hud-tracker-title";
  trTitle.textContent = v.chapterTitle;
  const trGoal = doc.createElement("div");
  trGoal.className = "hud-tracker-goal";
  trGoal.textContent = v.chapterGoals.length ? v.chapterGoals.join(" · ") : "没有评级目标，走完就走";
  const trLast = doc.createElement("div");
  trLast.className = "hud-tracker-last";
  trLast.textContent = v.chapterLastText;
  // 时间轴（历史线任务 8）：左端本章开始日，右端结束日，当前点按窗口进度
  const trBar = doc.createElement("div");
  trBar.className = "hud-tracker-timeline";
  const bar = doc.createElement("i");
  bar.style.display = "block";
  bar.style.height = "4px";
  bar.style.background = "currentColor";
  bar.style.width = `${Math.round(v.windowProgress * 100)}%`;
  const labels = doc.createElement("div");
  labels.className = "hud-tracker-pips";
  labels.textContent = `${v.windowStartText} → ${v.windowEndText}`;
  trBar.append(bar);
  tracker.append(trTitle, trGoal, trLast, trBar, labels);
  tracker.addEventListener("click", cb.onOpenChapter);

  const rail = doc.createElement("div");
  rail.className = "hud-rail";

  const makeRailBtn = (
    id: string,
    icon: PixelIconName,
    label: string,
    optsBtn: { locked?: boolean; badge?: number; badgeRed?: boolean; onClick: () => void },
  ) => {
    const wrap = doc.createElement("button");
    wrap.type = "button";
    wrap.className = "hud-rail-item" + (optsBtn.locked ? " locked" : "");
    wrap.dataset.hudBtn = id;
    wrap.setAttribute("aria-label", optsBtn.locked ? `${label}（${DISTRICT_LOCKED_TEXT}）` : label);

    const box = doc.createElement("span");
    box.className = "px-panel hud-rail-box";
    box.append(svgIcon(optsBtn.locked ? "lock" : icon, 24));
    if (optsBtn.badge && optsBtn.badge > 0) {
      const b = doc.createElement("span");
      b.className = "hud-rail-badge num" + (optsBtn.badgeRed ? " red" : "");
      b.textContent = optsBtn.badge > 99 ? "99+" : String(optsBtn.badge);
      box.append(b);
    }

    const txt = doc.createElement("span");
    txt.className = "hud-rail-label";
    txt.textContent = label;
    wrap.append(box, txt);
    wrap.addEventListener("click", optsBtn.onClick);
    return wrap;
  };

  rail.append(
    makeRailBtn("dash", "chart", "经营", { onClick: () => cb.onOpenDashboard?.() }),
    makeRailBtn("shop", "shop", "采购", { onClick: cb.onOpenShop }),
    ...(v.platformArrived ? [makeRailBtn("platform", "horn", "联盟", { onClick: () => cb.onOpenPlatform?.() })] : []),
    makeRailBtn("reports", "scroll", "战报", {
      locked: !v.districtUnlocked,
      badge: v.districtUnlocked ? v.unreadReportsCount : 0,
      badgeRed: true,
      onClick: cb.onOpenReports,
    }),
  );
  rail.style.gridTemplateColumns = `repeat(${rail.childElementCount},1fr)`;

  // 上部只放任务追踪；成本、渠道、司机结构这些指标在「看板」面板里看（放在这里会把地图压得很小）

  const midCol = doc.createElement("div");
  midCol.style.cssText = "flex:1;min-width:0;display:flex;flex-direction:column;gap:4px";
  midCol.append(tracker);
  midRoot.append(midCol);

  // --- 3. 底部开始区 ---
  bottomRoot.replaceChildren();
  const startBar = doc.createElement("div");
  startBar.className = "hud-start-bar";

  if (v.canBatch) {
    const batchBtn = doc.createElement("button");
    batchBtn.type = "button";
    batchBtn.className = "px-btn-sec hud-batch-btn";
    batchBtn.dataset.action = "batch-night";
    const bTop = doc.createElement("span");
    bTop.textContent = "跑完";
    const bNum = doc.createElement("span");
    bNum.className = "num";
    bNum.textContent = `×${v.batchCount}`;
    batchBtn.append(bTop, bNum);
    batchBtn.addEventListener("click", () => cb.onBatchNight(v.batchCount));
    startBar.append(batchBtn);
  }

  const startBtn = doc.createElement("button");
  startBtn.type = "button";
  startBtn.className = "px-btn hud-start-btn";
  startBtn.dataset.action = "start-night";
  startBtn.disabled = !v.canStart;
  // 储备用完：开始按钮变成「看 30 秒广告 · 开下一晚」（也可以等它自己恢复）
  const adMode = !v.canStart && !!cb.onWatchAd;
  if (adMode) {
    startBtn.disabled = false;
    startBtn.dataset.action = "watch-ad";
  }
  const sMain = doc.createElement("span");
  sMain.className = "hud-start-main";
  sMain.textContent = adMode ? "看 30 秒广告 · 开下一晚" : v.startBtnText;
  const sSub = doc.createElement("span");
  sSub.className = "hud-start-sub";
  sSub.textContent = adMode ? `或者等${v.startBtnText.replace("下一晚还要", "")}自动恢复 1 晚` : v.startSubText;
  startBtn.append(sMain, sSub);
  startBtn.addEventListener("click", () => (adMode ? cb.onWatchAd!() : cb.onStartNight()));

  startBar.append(startBtn);
  bottomRoot.append(rail, startBar);
}
