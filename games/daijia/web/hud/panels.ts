import type { DriverTier, RivalCompany, State } from "../core/api/gen";
import { lockStageTxt, unlockCh } from "../day/manage";
import { renderDriverGroups, renderStaffCards } from "../day/procure";
import type { ProcureItem, ProcureView } from "../day/procure";
import {
  effectiveFarePlan,
  fareTierText,
  nightFixedCost,
  systemFeeEstimate,
  type Tables,
} from "../core/day/tables";
import type { DistrictResp, ReportView, TurfView } from "../core/district/types";
import { svgIcon, type PixelIconName } from "../../../../platform/web/src/ui/icons";

export type ShopTab = "sys" | "equip" | "driver";

const fmtY = (n: number) => (n < 0 ? "-¥" : "¥") + Math.abs(Math.round(n)).toLocaleString("en-US");

export function createRibbonHeader(doc: Document, title: string, onClose: () => void): HTMLElement {
  const head = doc.createElement("div");
  head.className = "hud-panel-head";

  const ribbon = doc.createElement("div");
  ribbon.className = "hud-ribbon";
  ribbon.textContent = title;

  const closeBtn = doc.createElement("button");
  closeBtn.type = "button";
  closeBtn.className = "px-btn-sec hud-panel-close";
  closeBtn.setAttribute("aria-label", "关闭面板");
  closeBtn.textContent = "×";
  closeBtn.addEventListener("click", onClose);

  head.append(ribbon, closeBtn);
  return head;
}

export interface PanelTab {
  key: string;
  label: string;
}

/** 面板顶部的页签条：一个面板里并几块内容（经营：看板/活动/价格方案；战报：战报/排行）。 */
export function createPanelTabs(
  doc: Document,
  tabs: PanelTab[],
  active: string,
  onPick: (key: string) => void,
): HTMLElement {
  const bar = doc.createElement("div");
  bar.className = "hud-tabs";
  bar.setAttribute("role", "tablist");
  for (const t of tabs) {
    const b = doc.createElement("button");
    b.type = "button";
    b.className = (t.key === active ? "px-btn" : "px-btn-sec") + " hud-tab";
    b.dataset.tab = t.key;
    b.setAttribute("role", "tab");
    b.setAttribute("aria-selected", t.key === active ? "true" : "false");
    b.textContent = t.label;
    b.addEventListener("click", () => {
      if (t.key !== active) onPick(t.key);
    });
    bar.append(b);
  }
  return bar;
}

const ITEM_ICON: Record<string, PixelIconName> = {
  heat: "radar",
  manager: "xiaozhou",
  ebike: "ebike",
  station: "station",
};

export function renderShopPanel(
  sheet: HTMLElement,
  v: ProcureView,
  st: State,
  activeTab: ShopTab,
  cb: {
    onTab: (tab: ShopTab) => void;
    onBuyUpgrade: (key: string) => void;
    onHire: (opts: { deposit: boolean; training: boolean }) => void;
    onHireSenior: (opts: { deposit: boolean; training: boolean }) => void;
    onTrain: (driverId: number) => void;
    onSetShift: (driverId: number, off: boolean) => void;
    onSetNoRemote: (driverId: number, on: boolean) => void;
    onSetTierTake?: (tier: DriverTier, i: number) => void;
    onRecommendEbike?: () => void;
    onRecruitAd?: () => void;
    /** 人力（DS-288）：开司管岗位、再雇/辞退司管、客服人数。 */
    onOpenManagerPost?: () => void;
    onHireManager?: () => void;
    onFireManager?: () => void;
    onSetCs?: (n: number) => void;
    onClose: () => void;
  },
): void {
  const doc = sheet.ownerDocument;
  sheet.className = "sheet px-panel hud-overlay-panel";
  sheet.replaceChildren();

  sheet.append(createRibbonHeader(doc, "车 行", cb.onClose));

  // 现金胶囊
  const cashRow = doc.createElement("div");
  cashRow.className = "hud-panel-cash-row";
  const cashPill = doc.createElement("div");
  cashPill.className = "px-panel hud-pill " + (st.cash < 0 ? "neg" : "pos");
  cashPill.append(svgIcon("coin", 16));
  const cashVal = doc.createElement("span");
  cashVal.className = "hud-pill-val num";
  cashVal.textContent = v.cash;
  cashPill.append(cashVal);
  cashRow.append(cashPill);
  sheet.append(cashRow);

  // 三个页签：系统 / 装备 / 司机
  const tabs = doc.createElement("div");
  tabs.className = "shop-tabs";
  const tabDefs: { id: ShopTab; label: string }[] = [
    { id: "sys", label: "系统" },
    { id: "equip", label: "装备" },
    { id: "driver", label: "司机" },
  ];
  for (const td of tabDefs) {
    const btn = doc.createElement("button");
    btn.type = "button";
    btn.dataset.shopTab = td.id;
    btn.className = (activeTab === td.id ? "px-btn" : "px-btn-sec") + " shop-tab-btn";
    btn.textContent = td.label;
    btn.addEventListener("click", () => cb.onTab(td.id));
    tabs.append(btn);
  }
  sheet.append(tabs);

  // 中间内容区
  const body = doc.createElement("div");
  body.className = "hud-panel-body";

  if (activeTab === "sys" || activeTab === "equip") {
    const items = activeTab === "sys" ? v.systems : v.equipment;
    const grid = doc.createElement("div");
    grid.className = "shop-grid";

    for (const item of items) {
      const card = renderShopCard(doc, item, () => cb.onBuyUpgrade(item.key));
      grid.append(card);
    }
    body.append(grid);
    // 系统页：热区预测下面跟司管卡和客服卡（DS-288）
    if (activeTab === "sys") {
      const staffHd = doc.createElement("div");
      staffHd.className = "shop-staff-hd";
      staffHd.textContent = "人力（每晚都要养）";
      body.append(staffHd, renderStaffCards(doc, v, cb));
    }
  } else {
    const summary = doc.createElement("div");
    summary.className = "shop-driver-sum";
    summary.textContent = v.driverSummary;
    body.append(summary);

    // 只数人头（新手 / 老手 / 今晚休息），不列名单
    body.append(renderDriverGroups(doc, v, { onTrain: cb.onTrain, onSetShift: cb.onSetShift, onSetNoRemote: cb.onSetNoRemote }));

    // 等级只数人头（青铜 / 白银 / 黄金 / 王者），同样不列名单
    const tierSum = doc.createElement("div");
    tierSum.className = "shop-tier-sum";
    tierSum.textContent = v.tierSummary;
    body.append(tierSum);

    // 按等级设抽成档位（Command::SetTierTake）
    const takeBox = doc.createElement("div");
    takeBox.className = "px-panel shop-tier-take-box";
    const takeTitle = doc.createElement("div");
    takeTitle.className = "shop-tier-take-title";
    takeTitle.textContent = "按等级抽成（低等级可高抽成，高等级可降抽留人）";
    takeBox.append(takeTitle);
    const takeGrid = doc.createElement("div");
    takeGrid.className = "shop-tier-take-grid";
    for (const tt of v.tierTakes) {
      const row = doc.createElement("div");
      row.className = "shop-tier-take-row";
      const badge = doc.createElement("span");
      badge.className = `shop-tier-badge tier-${tt.key}`;
      badge.textContent = tt.name;
      const btns = doc.createElement("div");
      btns.className = "shop-tier-take-btns";
      for (const tk of v.takes) {
        const b = doc.createElement("button");
        b.type = "button";
        b.className = (tt.takeIdx === tk.i ? "px-btn" : "px-btn-sec") + " shop-tier-take-btn";
        b.dataset.action = "set-tier-take";
        b.dataset.tier = tt.tier;
        b.dataset.take = String(tk.i);
        b.disabled = tk.disabled;
        b.textContent = tk.n;
        b.addEventListener("click", () => cb.onSetTierTake?.(tt.tier, tk.i));
        btns.append(b);
      }
      row.append(badge, btns);
      takeGrid.append(row);
    }
    takeBox.append(takeGrid);
    body.append(takeBox);

    // DS-172：车行司机页加「推荐电动车」（不做强制配车按钮）
    const ebikeBar = doc.createElement("div");
    ebikeBar.className = "px-panel shop-ebike-bar";
    ebikeBar.append(svgIcon("ebike", 28));
    const ebikeInfo = doc.createElement("div");
    ebikeInfo.className = "shop-ebike-info";
    const ebikeTitle = doc.createElement("div");
    ebikeTitle.className = "shop-ebike-title";
    ebikeTitle.textContent = `电动车（${v.ebikeCount}/${v.driverCount} 人已有）`;
    const ebikeSub = doc.createElement("div");
    ebikeSub.className = "shop-ebike-sub";
    ebikeSub.textContent = `车价 ¥${v.ebikePrice}，司机自购后公司抽佣 ¥${v.ebikeComm}/台（骑行 +35%）`;
    ebikeInfo.append(ebikeTitle, ebikeSub);
    const ebikeBtn = doc.createElement("button");
    ebikeBtn.type = "button";
    ebikeBtn.className = "px-btn shop-ebike-btn";
    ebikeBtn.dataset.action = "recommend-ebike";
    ebikeBtn.disabled = !v.canRecommendEbike;
    ebikeBtn.textContent = v.canRecommendEbike ? "推荐电动车" : "全员已有车";
    ebikeBtn.addEventListener("click", () => cb.onRecommendEbike?.());
    ebikeBar.append(ebikeInfo, ebikeBtn);
    body.append(ebikeBar);

  }

  sheet.append(body);

  // 招人横幅只放在「司机」页（系统 / 装备页不重复出现）：招新手 / 招老手，不设人数上限
  if (activeTab !== "driver") return;
  const isFull = false;
  const hireBanner = doc.createElement("div");
  hireBanner.className = "px-panel shop-hire-banner";

  const hireTop = doc.createElement("div");
  hireTop.className = "shop-hire-top";
  hireTop.append(svgIcon("xiaozhou", 40));

  const hireInfo = doc.createElement("div");
  hireInfo.className = "shop-hire-info";
  const hireTitle = doc.createElement("div");
  hireTitle.className = "shop-hire-title";
  hireTitle.textContent = `招司机 · 现有 ${st.drivers.length} 人`;
  const hireSub = doc.createElement("div");
  hireSub.className = "shop-hire-sub";
  hireSub.textContent = v.staffHint;
  const fleet = doc.createElement("div");
  fleet.className = `shop-hire-sub shop-fleet tone-${v.retention.tone}`;
  fleet.dataset.retention = "fleet";
  fleet.textContent = v.retention.line;
  hireInfo.append(hireTitle, hireSub, fleet);

  const hireBtns = doc.createElement("div");
  hireBtns.className = "shop-hire-btns";

  const makeHireBtn = (id: string, cost: number, can: boolean, title: string) => {
    const b = doc.createElement("button");
    b.type = "button";
    b.className = "px-btn shop-hire-btn";
    b.dataset.action = id;
    b.disabled = isFull || !can;
    const t = doc.createElement("span");
    t.className = "shop-hire-btn-title";
    t.textContent = title;
    b.append(t);
    if (isFull) {
      const full = doc.createElement("span");
      full.className = "num";
      full.textContent = "满员";
      b.append(full);
    } else {
      b.append(svgIcon("coin", 14));
      const p = doc.createElement("span");
      p.className = "num";
      p.textContent = String(cost);
      b.append(p);
    }
    return b;
  };

  // DS-194：招人可选「收押金 ¥300 / 免押」和「培训一晚 +0.1 星」
  const hireOpts = doc.createElement("div");
  hireOpts.className = "shop-hire-opts";
  const makeOpt = (key: string, label: string, hint: string, checked: boolean) => {
    const row = doc.createElement("label");
    row.className = "shop-hire-opt";
    const cbInput = doc.createElement("input");
    cbInput.type = "checkbox";
    cbInput.checked = checked;
    cbInput.dataset.hireOpt = key;
    const body = doc.createElement("span");
    body.className = "shop-hire-opt-body";
    const tEl = doc.createElement("span");
    tEl.className = "shop-hire-opt-title";
    tEl.textContent = label;
    const hEl = doc.createElement("span");
    hEl.className = "shop-hire-opt-hint";
    hEl.textContent = hint;
    body.append(tEl, hEl);
    row.append(cbInput, body);
    return { row, cbInput };
  };
  const depOpt = makeOpt(
    "deposit",
    "收押金 ¥300 / 免押",
    "收押金离职少（进负债，离职退还），不勾选则免押。",
    true,
  );
  const trainOpt = makeOpt(
    "training",
    "培训一晚 +0.1 星",
    "招人慢：该司机第一晚不上线，服务星 +0.1。",
    false,
  );
  hireOpts.append(depOpt.row, trainOpt.row);

  const readOpts = () => ({ deposit: depOpt.cbInput.checked, training: trainOpt.cbInput.checked });
  const hireBtn = makeHireBtn("hire-driver", v.hireCost, v.canHire, "招新手");
  hireBtn.addEventListener("click", () => cb.onHire(readOpts()));
  const seniorBtn = makeHireBtn("hire-senior", v.seniorCost, v.canHireSenior, "招老手 ★4.85");
  seniorBtn.addEventListener("click", () => cb.onHireSenior(readOpts()));

  hireBtns.append(hireBtn, seniorBtn);
  hireTop.append(hireInfo, hireBtns);
  // 招募广告（v46）：投几晚，按车队时薪每晚摇来几个新人；车队挣得多，广告比直接招人便宜
  const recruitRow = doc.createElement("div");
  recruitRow.className = "shop-recruit";
  const recruitInfo = doc.createElement("div");
  recruitInfo.className = "shop-hire-info";
  const recruitTitle = doc.createElement("div");
  recruitTitle.className = "shop-hire-opt-title";
  recruitTitle.textContent = "招募广告";
  const recruitHint = doc.createElement("div");
  recruitHint.className = "shop-hire-opt-hint";
  recruitHint.dataset.retention = "recruit-hint";
  recruitHint.textContent = v.retention.recruitHint;
  recruitInfo.append(recruitTitle, recruitHint);
  const recruitBtn = makeHireBtn("recruit-ad", v.retention.recruitCost, v.retention.canRecruit, `投 ${v.retention.recruitNights} 晚`);
  recruitBtn.addEventListener("click", () => cb.onRecruitAd?.());
  recruitRow.append(recruitInfo, recruitBtn);

  hireBanner.append(hireTop, hireOpts, recruitRow);
  sheet.append(hireBanner);
}

function renderShopCard(doc: Document, item: ProcureItem, onBuy: () => void): HTMLElement {
  const locked = item.lockedDay !== null && !item.owned;
  const card = doc.createElement("div");
  card.className =
    "px-panel shop-card" +
    (item.owned ? " owned" : "") +
    (locked ? " locked" : "");

  if (item.recommended && !item.owned && !locked) {
    const rec = doc.createElement("span");
    rec.className = "shop-rec-badge";
    rec.textContent = "推荐";
    card.append(rec);
  }

  const iconWrap = doc.createElement("div");
  iconWrap.className = "shop-card-icon";
  iconWrap.append(svgIcon(locked ? "lock" : (ITEM_ICON[item.key] ?? "gear"), 32));
  card.append(iconWrap);

  const title = doc.createElement("div");
  title.className = "shop-card-title";
  title.textContent = item.n;
  card.append(title);

  const desc = doc.createElement("div");
  desc.className = "shop-card-desc";
  desc.textContent = item.d;
  card.append(desc);

  if (item.owned) {
    const stamp = doc.createElement("span");
    stamp.className = "shop-owned-stamp";
    stamp.textContent = "已拥有";
    card.append(stamp);
  } else if (locked) {
    const lockNote = doc.createElement("div");
    lockNote.className = "shop-lock-note";
    lockNote.textContent = `第 ${item.lockedDay} 天开放`;
    card.append(lockNote);
  } else {
    const priceBtn = doc.createElement("button");
    priceBtn.type = "button";
    priceBtn.className = "px-btn shop-price-btn";
    priceBtn.disabled = !item.affordable || item.cost <= 0;
    priceBtn.append(svgIcon("coin", 14));
    const num = doc.createElement("span");
    num.className = "num";
    num.textContent = item.freeNote ?? String(item.cost);
    priceBtn.append(num);
    priceBtn.addEventListener("click", onBuy);
    card.append(priceBtn);
  }

  return card;
}

export function renderOpsPanel(
  sheet: HTMLElement,
  st: State,
  tables: Tables,
  cb: {
    onToggleOp: (key: string) => void;
    onSetPartnerRebate?: (partner: "food" | "night", i: number) => void;
    onClose: () => void;
    /** 并进「经营」面板时：标题和页签条。 */
    title?: string;
    tabBar?: HTMLElement;
  },
): void {
  const doc = sheet.ownerDocument;
  sheet.className = "sheet px-panel hud-overlay-panel";
  sheet.replaceChildren();
  sheet.append(createRibbonHeader(doc, cb.title ?? "运 营", cb.onClose));
  if (cb.tabBar) sheet.append(cb.tabBar);

  const body = doc.createElement("div");
  body.className = "hud-panel-body";
  const plan = effectiveFarePlan(st, tables);
  const fareCard = doc.createElement("div");
  fareCard.className = "px-panel ops-card";
  const fareInfo = doc.createElement("div");
  fareInfo.className = "ops-info";
  const fareTitle = doc.createElement("div");
  fareTitle.className = "ops-name";
  fareTitle.textContent = `当前价格方案：${plan.n}`;
  const fareDesc = doc.createElement("div");
  fareDesc.className = "ops-desc";
  fareDesc.textContent = `${fareTierText(plan, tables)} · 含 ${plan.baseKm}km，超程每 ${plan.blockKm}km +¥${plan.blockFee}`;
  fareInfo.append(fareTitle, fareDesc);
  fareCard.append(fareInfo);
  body.append(fareCard);

  const list = doc.createElement("div");
  list.className = "ops-list";

  const sortedOps = [...tables.ops].sort(
    (a, b) => unlockCh(tables, "ops", a.key) - unlockCh(tables, "ops", b.key),
  );
  for (const op of sortedOps) {
    const reqCh = unlockCh(tables, "ops", op.key);
    const on = !!st.ops[op.key];
    const unlocked = st.ch + 1 >= reqCh || on;

    const row = doc.createElement("div");
    row.className = "px-panel ops-card" + (unlocked ? "" : " locked");
    row.append(svgIcon(unlocked ? "horn" : "lock", 24));

    const info = doc.createElement("div");
    info.className = "ops-info";
    const name = doc.createElement("div");
    name.className = "ops-name";
    name.textContent = op.n;
    const desc = doc.createElement("div");
    desc.className = "ops-desc";
    const isPartner = op.key === "partner_food" || op.key === "partner_night";
    // 签约商户的返佣是两家共用的一个档位，说明里写当前档位，不写死 ¥3
    const partner: "food" | "night" = op.key === "partner_night" ? "night" : "food";
    // 餐饮和酒吧的返佣各设各的：旧档没有酒吧档位时沿用原来共用的那个
    const rebateIdx = partner === "night" ? (st.partnerRebateNight ?? st.partnerRebate ?? 0) : (st.partnerRebate ?? 0);
    const feeText = isPartner
      ? `每单返店家 ¥${tables.partnerRebates[rebateIdx] ?? tables.partnerRebates[0]}`
      : op.fixed
        ? `¥${op.fixed}/晚`
        : op.cost ?? "按单计费";
    desc.textContent = unlocked ? `${op.d} · ${feeText}` : lockStageTxt(reqCh);
    info.append(name, desc);
    row.append(info);

    if (unlocked) {
      const toggle = doc.createElement("button");
      toggle.type = "button";
      toggle.className = "px-toggle" + (on ? " on" : "");
      toggle.setAttribute("role", "switch");
      toggle.setAttribute("aria-checked", on ? "true" : "false");
      toggle.setAttribute("aria-label", `${op.n}开关`);
      const knob = doc.createElement("span");
      knob.className = "px-toggle-knob";
      const lbl = doc.createElement("span");
      lbl.className = "px-toggle-lbl";
      lbl.textContent = on ? "开" : "关";
      toggle.append(knob, lbl);
      toggle.addEventListener("click", () => cb.onToggleOp(op.key));
      row.append(toggle);
    }

    list.append(row);

    // 返佣档位：餐饮和酒吧各一行，紧跟在各自的签约卡下面，签了才出现
    if (unlocked && isPartner && on) {
      const rebateRow = doc.createElement("div");
      rebateRow.className = "px-panel ops-rebate-row";
      rebateRow.dataset.partner = partner;
      const rLbl = doc.createElement("span");
      rLbl.className = "ops-desc";
      rLbl.textContent = `${partner === "night" ? "酒吧KTV" : "餐饮酒楼"}每单返佣：返得多，店家叫单多，每单毛利薄`;
      const rBtns = doc.createElement("div");
      rBtns.className = "ops-rebate-btns";
      tables.partnerRebates.forEach((yen, idx) => {
        const b = doc.createElement("button");
        b.type = "button";
        b.className = (rebateIdx === idx ? "px-btn" : "px-btn-sec") + " ops-rebate-btn";
        b.dataset.action = "set-partner-rebate";
        b.dataset.partner = partner;
        b.dataset.rebate = String(idx);
        b.textContent = `¥${yen}/单`;
        b.addEventListener("click", () => cb.onSetPartnerRebate?.(partner, idx));
        rBtns.append(b);
      });
      rebateRow.append(rLbl, rBtns);
      list.append(rebateRow);
    }
  }
  body.append(list);
  sheet.append(body);

  const foot = doc.createElement("div");
  foot.className = "px-panel ops-foot";
  // 固定开销含司管 / 客服工资（DS-288）；系统服务费按昨晚单量估，标「约」
  foot.textContent = `今晚固定开销 ${fmtY(nightFixedCost(st, tables))} · 系统服务费 约${fmtY(systemFeeEstimate(st, tables))}`;
  sheet.append(foot);
}

export function renderRankPanel(
  sheet: HTMLElement,
  opts: {
    data: DistrictResp | null;
    myPlayerId: number | null;
    onClose: () => void;
    /** 并进「战报」面板时：标题和页签条。 */
    title?: string;
    tabBar?: HTMLElement;
    /** 同城竞争对手（后期战役与对手卡片，DS-298）。 */
    rivals?: RivalCompany[];
    playerShare?: number;
  },
): void {
  const doc = sheet.ownerDocument;
  sheet.className = "sheet px-panel hud-overlay-panel";
  sheet.replaceChildren();
  sheet.append(createRibbonHeader(doc, opts.title ?? "排 行", opts.onClose));
  if (opts.tabBar) sheet.append(opts.tabBar);

  const body = doc.createElement("div");
  body.className = "hud-panel-body";

  // 同城竞争对手卡片（DS-298）
  if (opts.rivals && opts.rivals.length > 0) {
    const sec = doc.createElement("div");
    sec.className = "rank-sec rival-sec";
    const h = doc.createElement("h3");
    const myShare = opts.playerShare !== undefined ? `（我司份额 ${(opts.playerShare * 100).toFixed(1)}%）` : "";
    h.textContent = `同城代驾竞争对手 ${myShare}`;
    sec.append(h);

    for (const r of opts.rivals) {
      const card = doc.createElement("div");
      card.className = "px-panel rival-card";
      card.dataset.rivalId = r.id;

      const header = doc.createElement("div");
      header.className = "rival-card-header";
      const name = doc.createElement("span");
      name.className = "rival-card-name";
      name.textContent = r.name;
      const styleTag = doc.createElement("span");
      styleTag.className = "rival-card-style";
      const styleName = r.style === "price" ? "价格屠夫" : r.style === "merchant" ? "商户关系户" : "服务口碑派";
      styleTag.textContent = styleName;
      header.append(name, styleTag);

      const grid = doc.createElement("div");
      grid.className = "rival-card-grid";

      // 份额
      const shareEl = doc.createElement("div");
      shareEl.innerHTML = `单量份额: <b class="num">${(r.share * 100).toFixed(1)}%</b>`;
      // 司机数
      const driverEl = doc.createElement("div");
      driverEl.innerHTML = `车队规模: <b class="num">${r.drivers} 人</b>`;

      // 现金三档（充足 / 吃紧 / 快撑不住）
      const cashEl = doc.createElement("div");
      let cashClass = "good";
      let cashTier = "充足";
      if (r.cash < 5000) {
        cashClass = "danger";
        cashTier = "快撑不住";
      } else if (r.cash <= 15000) {
        cashClass = "tight";
        cashTier = "吃紧";
      }
      cashEl.innerHTML = `现金储备: <span class="rival-card-cash ${cashClass}">${cashTier}</span>`;

      // 是否在价格战、冷却晚数
      const statusEl = doc.createElement("div");
      if (r.acquired) {
        statusEl.innerHTML = `<span class="rival-card-status normal">已被我司收购</span>`;
      } else if (r.retired) {
        statusEl.innerHTML = `<span class="rival-card-status normal">打崩退出市场</span>`;
      } else if (r.inPriceWar) {
        statusEl.innerHTML = `<span class="rival-card-status war">🔥 正在价格战 (${r.priceWarDays}晚)</span>`;
      } else if (r.priceWarCooldown > 0) {
        statusEl.innerHTML = `<span class="rival-card-status cooldown">冷却中 (剩${r.priceWarCooldown}晚)</span>`;
      } else {
        statusEl.innerHTML = `<span class="rival-card-status normal">未开战</span>`;
      }

      grid.append(shareEl, driverEl, cashEl, statusEl);
      card.append(header, grid);
      sec.append(card);
    }
    body.append(sec);
  }

  if (!opts.data) {
    const empty = doc.createElement("p");
    empty.className = "sub";
    empty.textContent = "加载片区排行中…";
    body.append(empty);
    sheet.append(body);
    return;
  }

  const medals: PixelIconName[] = ["medalGold", "medalSilver", "medalBronze"];
  const renderBoard = (title: string, entries: DistrictResp["earnedRank"], unit: string) => {
    const sec = doc.createElement("div");
    sec.className = "rank-sec";
    const h = doc.createElement("h3");
    h.textContent = title;
    sec.append(h);

    for (const e of entries.slice(0, 10)) {
      const row = doc.createElement("div");
      const isMe = opts.myPlayerId !== null && e.playerId === opts.myPlayerId;
      row.className = "px-panel rank-row" + (isMe ? " me" : "");
      if (e.rank >= 1 && e.rank <= 3) {
        row.append(svgIcon(medals[e.rank - 1]!, 18));
      } else {
        const rk = doc.createElement("span");
        rk.className = "rank-num num";
        rk.textContent = `#${e.rank}`;
        row.append(rk);
      }
      const nm = doc.createElement("span");
      nm.className = "rank-name";
      nm.textContent = e.companyName;
      const sc = doc.createElement("span");
      sc.className = "rank-score num";
      sc.textContent = unit === "¥" ? fmtY(e.score) : `${e.score} 分`;
      row.append(nm, sc);
      sec.append(row);
    }
    return sec;
  };

  body.append(
    renderBoard("身家榜", opts.data.earnedRank, "¥"),
    renderBoard("本周积分榜", opts.data.seasonRank, "分"),
  );
  sheet.append(body);
}

export function renderReportsPanel(
  sheet: HTMLElement,
  opts: {
    reports: ReportView[];
    onCounterAttack: (rep: ReportView) => void;
    onMarkAllRead: () => void;
    onClose: () => void;
    title?: string;
    tabBar?: HTMLElement;
  },
): void {
  const doc = sheet.ownerDocument;
  sheet.className = "sheet px-panel hud-overlay-panel";
  sheet.replaceChildren();
  sheet.append(createRibbonHeader(doc, opts.title ?? "战 报", opts.onClose));
  if (opts.tabBar) sheet.append(opts.tabBar);

  const body = doc.createElement("div");
  body.className = "hud-panel-body";

  const sorted = [...opts.reports].sort((a, b) => b.createdAt - a.createdAt);
  if (sorted.length === 0) {
    const empty = doc.createElement("p");
    empty.className = "sub";
    empty.textContent = "暂无战报，片区太平。";
    body.append(empty);
  } else {
    for (const r of sorted) {
      const row = doc.createElement("div");
      row.className = "px-panel report-row" + (r.won ? " stolen" : "");
      const info = doc.createElement("div");
      info.className = "report-info";
      const title = doc.createElement("div");
      title.className = "report-title";
      title.textContent = r.won
        ? `${r.slotName} 被 ${r.attackerName} 抢走了`
        : `${r.attackerName} 挑战 ${r.slotName} 未成功`;
      info.append(title);
      row.append(info);

      if (r.won) {
        const btn = doc.createElement("button");
        btn.type = "button";
        btn.className = "px-btn report-counter-btn";
        btn.textContent = "抢回来";
        btn.addEventListener("click", () => opts.onCounterAttack(r));
        row.append(btn);
      }
      body.append(row);
    }
  }
  sheet.append(body);

  if (sorted.length > 0) {
    const markBtn = doc.createElement("button");
    markBtn.type = "button";
    markBtn.className = "px-btn-sec";
    markBtn.textContent = "全部标为已读";
    markBtn.addEventListener("click", opts.onMarkAllRead);
    sheet.append(markBtn);
  }
}

export function renderTurfPanel(
  sheet: HTMLElement,
  opts: {
    turf: TurfView;
    myPlayerId: number | null;
    tokens: number;
    online: boolean;
    onChallenge: (slot: number) => void;
    onClose: () => void;
  },
): void {
  const doc = sheet.ownerDocument;
  sheet.className = "sheet px-panel hud-overlay-panel";
  sheet.replaceChildren();
  sheet.append(createRibbonHeader(doc, "商圈详情", opts.onClose));

  const body = doc.createElement("div");
  body.className = "hud-panel-body";

  const isMine = opts.myPlayerId !== null && opts.turf.ownerId === opts.myPlayerId;
  const owner = isMine ? "我的地盘" : opts.turf.ownerName ?? "没人占";
  const nowSec = Math.floor(Date.now() / 1000);
  const shieldLeftMin =
    opts.turf.shieldUntil && opts.turf.shieldUntil > nowSec
      ? Math.ceil((opts.turf.shieldUntil - nowSec) / 60)
      : 0;

  const title = doc.createElement("h2");
  title.textContent = opts.turf.name;
  const ownerP = doc.createElement("p");
  ownerP.textContent = `当前地盘主：${owner}`;
  const shieldP = doc.createElement("p");
  shieldP.className = "sub";
  shieldP.textContent = shieldLeftMin > 0 ? `保护期剩余：约 ${shieldLeftMin} 分钟` : "当前无保护期，可挑战";
  body.append(title, ownerP, shieldP);
  sheet.append(body);

  if (!isMine && opts.online) {
    const btn = doc.createElement("button");
    btn.type = "button";
    btn.className = "px-btn";
    btn.disabled = opts.tokens <= 0 || shieldLeftMin > 0;
    btn.textContent =
      shieldLeftMin > 0
        ? `保护期中（${shieldLeftMin}分钟）`
        : `发起挑战（出车令 ${opts.tokens}）`;
    btn.addEventListener("click", () => opts.onChallenge(opts.turf.slot));
    sheet.append(btn);
  }
}
