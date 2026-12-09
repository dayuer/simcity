import { retentionView, type RetentionView } from "../core/day/retention";
import type { DriverTier, State } from "../core/api/gen";
import { el } from "../../../../platform/web/src/ui/sheet";
import { lockStageTxt } from "../core/day/unlock";
import { procureView, VETERAN_STARS, type ProcureItem, type ProcureView, type DriverGroup } from "../core/day/procureView";
export { procureView, VETERAN_STARS };
export type { ProcureItem, ProcureView, DriverGroup };
import {
  caseBacklog,
  caseCapacity,
  expectedOnlineDrivers,
  hireCostOf,
  managerCover,
  summarizeTiers,
  type Tables,
} from "../core/day/tables";

const fmt = (n: number) => (n < 0 ? "-¥" : "¥") + Math.abs(Math.round(n)).toLocaleString("en-US");

/**
 * 司机页：只数人头，不列名单——新手几人、老手几人、今晚休息几人。
 * 培训一次挑星最低的新手；休息「+」让士气最低的出工司机歇，「−」叫士气最高的休息司机回来。
 */
export function renderDriverGroups(
  doc: Document,
  v: ProcureView,
  h: {
    onTrain: (driverId: number) => void;
    onSetShift: (driverId: number, off: boolean) => void;
    onSetNoRemote: (driverId: number, on: boolean) => void;
  },
): HTMLElement {
  const wrap = doc.createElement("div");
  wrap.className = "drv-groups";
  const row = (label: string, g: DriverGroup | null, extra: HTMLElement[]) => {
    const r = doc.createElement("div");
    r.className = "px-panel drv-group";
    const lb = doc.createElement("span");
    lb.className = "drv-label";
    lb.textContent = label;
    r.append(lb);
    if (g) {
      const cnt = doc.createElement("span");
      cnt.className = "drv-count";
      const b = doc.createElement("b");
      b.className = "num";
      b.textContent = String(g.count);
      cnt.append(b, doc.createTextNode(" 人"));
      const avg = doc.createElement("span");
      avg.className = "drv-avg num";
      avg.textContent = g.avgStars;
      r.append(cnt, avg);
    }
    const sp = doc.createElement("span");
    sp.className = "drv-spacer";
    r.append(sp, ...extra);
    return r;
  };
  const btn = (cls: string, text: string, action: string, disabled: boolean, onClick: () => void, aria?: string) => {
    const b = doc.createElement("button");
    b.type = "button";
    b.className = cls;
    b.textContent = text;
    b.dataset.action = action;
    b.disabled = disabled;
    if (aria) b.setAttribute("aria-label", aria);
    b.addEventListener("click", onClick);
    return b;
  };
  const train = btn("px-btn-sec drv-btn", "培训一个 ¥300", "train-one", !v.canTrain, () => {
    if (v.trainTargetId !== null) h.onTrain(v.trainTargetId);
  }, "培训一个新手（★+0.15，到 ★4.85 就成老手）");
  wrap.append(row("新手", v.novices, [train]));
  wrap.append(row("老手", v.veterans, []));

  const less = btn("px-btn-sec drv-step", "−", "rest-less", v.backNextId === null, () => {
    if (v.backNextId !== null) h.onSetShift(v.backNextId, false);
  }, "少休息一个人");
  const restNum = doc.createElement("span");
  restNum.className = "drv-count";
  const rb = doc.createElement("b");
  rb.className = "num";
  rb.textContent = String(v.restCount);
  restNum.append(rb, doc.createTextNode(" 人"));
  const more = btn("px-btn-sec drv-step", "+", "rest-more", v.restNextId === null, () => {
    if (v.restNextId !== null) h.onSetShift(v.restNextId, true);
  }, "多休息一个人（士气最低的先歇）");
  wrap.append(row("今晚休息", null, [less, restNum, more]));

  const rLess = btn("px-btn-sec drv-step", "−", "remote-less", v.remoteBackId === null, () => {
    if (v.remoteBackId !== null) h.onSetNoRemote(v.remoteBackId, false);
  }, "少一个不接偏远单的人");
  const rNum = doc.createElement("span");
  rNum.className = "drv-count";
  const rnb = doc.createElement("b");
  rnb.className = "num";
  rnb.textContent = String(v.noRemoteCount);
  rNum.append(rnb, doc.createTextNode(" 人"));
  const rMore = btn("px-btn-sec drv-step", "+", "remote-more", v.noRemoteNextId === null, () => {
    if (v.noRemoteNextId !== null) h.onSetNoRemote(v.noRemoteNextId, true);
  }, "多一个不接偏远单的人（星最低的先）");
  wrap.append(row("不接偏远单", null, [rLess, rNum, rMore]));

  const note = doc.createElement("p");
  note.className = "sub drv-note";
  note.textContent = `士气太低的司机会离职；歇一晚士气 +8（保险按单从司机收入扣，不出工就不扣）。老手 = ★4.85 以上，能接 VIP。偏远单 = 长途或 ${v.remoteKm} 公里以上；不接的人回城快，但长途高价单可能没人跑。`;
  wrap.append(note);
  return wrap;
}

export interface StaffHandlers {
  /** 开司管岗位（一次性付费，含第 1 名）。 */
  onOpenManagerPost?: () => void;
  onHireManager?: () => void;
  onFireManager?: () => void;
  /** 客服人数直接设成 n（加人扣招聘费，减人不退）。 */
  onSetCs?: (n: number) => void;
}

/**
 * 车行「系统」页的两张人力卡（DS-288）：
 * 司管卡报「管几人 / 车队几人」，超出覆盖时标黄，带「再雇一名」「辞退一名」；
 * 客服卡报「每晚能办几件 / 近 7 晚日均 / 积压几件」，用步进器加减人。
 */
export function renderStaffCards(doc: Document, v: ProcureView, h: StaffHandlers): HTMLElement {
  const wrap = doc.createElement("div");
  wrap.className = "staff-cards";
  const fmtY = (x: number) => "¥" + Math.round(x).toLocaleString("en-US");
  const btn = (cls: string, text: string, action: string, disabled: boolean, onClick: () => void) => {
    const b = doc.createElement("button");
    b.type = "button";
    b.className = cls;
    b.dataset.action = action;
    b.disabled = disabled;
    b.textContent = text;
    b.addEventListener("click", onClick);
    return b;
  };

  // ── 司管卡 ──
  const m = v.staff;
  const mCard = doc.createElement("div");
  mCard.dataset.card = "manager";
  mCard.className = "px-panel staff-card" + (m.uncovered > 0 ? " warn" : "");
  mCard.append(el("b", "staff-title", "司管"));
  const mLine = doc.createElement("div");
  mLine.className = "staff-line";
  const mSub = doc.createElement("div");
  mSub.className = "staff-sub";
  const mBtns = doc.createElement("div");
  mBtns.className = "staff-btns";
  if (m.lockedDay !== null) {
    mLine.textContent = `第 ${m.lockedDay} 天开放`;
    mSub.textContent = `开岗一次性 ${fmtY(m.setupCost)}（含第 1 名司管），之后每名每晚 ${fmtY(m.wage)}。`;
  } else if (m.lockedStage !== null) {
    mLine.textContent = lockStageTxt(m.lockedStage);
    mSub.textContent = `开岗一次性 ${fmtY(m.setupCost)}（含第 1 名司管）；每名司管管 ${m.span} 人，每晚 ${fmtY(m.wage)}。`;
  } else if (!m.post) {
    mLine.textContent = "还没开岗";
    mSub.textContent = `开岗一次性 ${fmtY(m.setupCost)}（含第 1 名司管）；每名司管管 ${m.span} 人，每晚 ${fmtY(m.wage)}。`;
    mBtns.append(
      btn("px-btn staff-btn", `开岗 ${fmtY(m.setupCost)}`, "open-manager-post", !m.canOpen, () => h.onOpenManagerPost?.()),
    );
  } else {
    mLine.textContent =
      `司管 ${m.managers} 人 · 管 ${m.cover} 人 / 车队 ${m.fleet} 人` +
      (m.uncovered > 0 ? `（${m.uncovered} 人没人管）` : "");
    mSub.textContent = `再雇一名 ${fmtY(m.hireCost)} · 每晚 ${fmtY(m.wage)}/人（每名管 ${m.span} 人）。`;
    mBtns.append(
      btn("px-btn staff-btn", `再雇一名 ${fmtY(m.hireCost)}`, "hire-manager", !m.canHire, () => h.onHireManager?.()),
      btn("px-btn-sec staff-btn", "辞退一名", "fire-manager", !m.canFire, () => h.onFireManager?.()),
    );
  }
  mCard.append(mLine, mSub, mBtns);

  // ── 客服卡 ──
  const c = v.cs;
  const cCard = doc.createElement("div");
  cCard.dataset.card = "cs";
  cCard.className = "px-panel staff-card" + (c.backlog > 0 ? " alert" : "");
  cCard.append(el("b", "staff-title", "客服"));
  const cLine = doc.createElement("div");
  cLine.className = "staff-line";
  cLine.textContent =
    `客服 ${c.count} 人 · 每晚能办 ${c.capacity} 件 · 近 7 晚日均 ${c.avg7.toFixed(1)} 件 · 积压 ${c.backlog} 件`;
  const cSub = doc.createElement("div");
  cSub.className = "staff-sub";
  cSub.textContent = `老板自己办 ${c.bossCases} 件/晚 · 每名客服每晚 ${fmtY(c.wage)}（招聘费 ${fmtY(c.hireCost)}）。`;
  const cBtns = doc.createElement("div");
  cBtns.className = "staff-btns";
  const minus = btn("px-btn-sec staff-step", "−", "cs-less", !c.canRemove, () => h.onSetCs?.(c.count - 1));
  const num = doc.createElement("span");
  num.className = "staff-count num";
  num.textContent = String(c.count);
  const plus = btn("px-btn staff-step", "+", "cs-more", !c.canAdd, () => h.onSetCs?.(c.count + 1));
  cBtns.append(minus, num, plus);
  cCard.append(cLine, cSub, cBtns);

  wrap.append(mCard, cCard);
  return wrap;
}

export interface ProcureHandlers extends StaffHandlers {
  onBuyUpgrade: (key: string) => void;
  onHire: () => void;
  /** 招熟手（¥1,500，★4.85 即战力；rw-spec §4）。 */
  onHireSenior: () => void;
  onTrain: (driverId: number) => void;
  /** 今晚休息拨杆（Command::SetShift）。 */
  onSetShift: (driverId: number, off: boolean) => void;
  /** 不接偏远单拨杆（Command::SetDriverNoRemote，规格 2026-11-21 §3.2）。 */
  onSetNoRemote: (driverId: number, on: boolean) => void;
}

export class ProcureDom {
  private trainOpen = false;

  constructor(private handlers: ProcureHandlers) {}

  render(root: HTMLElement, v: ProcureView): void {
    root.replaceChildren();

    const head = el("div", "board-hd");
    head.append(el("h2", "", "采购"), el("span", "num pos", v.cash));
    root.append(head);

    const renderGroup = (title: string, items: ProcureItem[]) => {
      const sec = el("section", "board-sec");
      sec.append(el("h3", "", title));
      const grid = el("div", "ups");
      for (const item of items) {
        const cls = "up" + (item.owned ? " own" : "") + (!item.owned && (item.lockedDay !== null || !item.affordable) ? " cant" : "");
        const card = el("button", cls);
        card.type = "button";
        const label = item.recommended ? `${item.n}（推荐）` : item.n;
        const status = item.owned
          ? "✓ 已有"
          : item.lockedDay !== null
            ? item.freeNote ?? `第 ${item.lockedDay} 天开放`
            : fmt(item.cost);
        card.append(el("b", "", label), el("span", "", item.d), el("em", "", status));
        card.disabled = item.owned || item.lockedDay !== null || !item.affordable;
        card.addEventListener("click", () => this.handlers.onBuyUpgrade(item.key));
        grid.append(card);
      }
      sec.append(grid);
      root.append(sec);
    };

    renderGroup("车队系统", v.systems);

    // 人力（司管 / 客服）单独一组：不是买断的商品，是每晚要养的岗位（DS-288）
    const staffSec = el("section", "board-sec");
    staffSec.append(el("h3", "", "人力"));
    staffSec.append(renderStaffCards(root.ownerDocument, v, this.handlers));
    root.append(staffSec);


    renderGroup("装备", v.equipment);

    // 司机区
    const drvSec = el("section", "board-sec");
    const drvHd = el("div", "board-hd");
    drvHd.append(el("h3", "", "司机"), el("span", "sub", v.driverSummary));
    drvSec.append(drvHd, el("p", "sub", v.staffHint));

    const drvBtns = el("div", "row2");
    const hireBtn = el("button", "btn procure-hire", `招一个司机（${fmt(v.hireCost)}）`);
    hireBtn.type = "button";
    hireBtn.dataset.action = "hire-driver";
    hireBtn.disabled = !v.canHire;
    hireBtn.addEventListener("click", () => this.handlers.onHire());

    // 熟手招聘：★4.85 即战力，贵但省了培训（rw-spec §4）
    const seniorBtn = el("button", "btn procure-hire-senior", `招熟手 ★4.85（${fmt(v.seniorCost)}）`);
    seniorBtn.type = "button";
    seniorBtn.dataset.action = "hire-senior";
    seniorBtn.disabled = !v.canHireSenior;
    seniorBtn.addEventListener("click", () => this.handlers.onHireSenior());

    const trainToggle = el("button", "ghost procure-train-toggle", this.trainOpen ? "收起管理" : "管司机");
    trainToggle.type = "button";
    trainToggle.addEventListener("click", () => {
      this.trainOpen = !this.trainOpen;
      this.render(root, v);
    });
    drvBtns.append(hireBtn, seniorBtn, trainToggle);
    drvSec.append(drvBtns);

    if (this.trainOpen) {
      drvSec.append(renderDriverGroups(root.ownerDocument, v, this.handlers));
    }

    root.append(drvSec);
    root.append(el("p", "sub", "买完账上不够今晚开销时会先确认一次。"));
  }
}
