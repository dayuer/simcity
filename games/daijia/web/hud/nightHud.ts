import type { Snapshot } from "../core/api/gen";
import type { Tables } from "../core/day/tables";
import { DEC_TEXT } from "../core/night/decisions";
import { MW, TS } from "../../../../platform/web/src/city/city";
import { DialogQueue, renderDispatcherDialog, type DialogItem } from "./dialogQueue";
import { svgIcon } from "../../../../platform/web/src/ui/icons";
import { mapToScreen } from "./viewport";

import { hhmm, fmtSignedY, nightStatus, type NightStatus } from "../core/night/hudView";

export interface NightHudView extends NightStatus {
  longestWaitingMapPos: { x: number; y: number } | null;
}

/** 夜晚 HUD 视图：核心的 nightStatus + 等得最久的单在地图上的像素坐标（网页版 DOM 用）。 */
export function nightHudView(snap: Snapshot, day: number, tables: Tables, nightStartCash: number, speed: number): NightHudView {
  const v = nightStatus(snap, day, nightStartCash, speed);
  const ent = v.longestWaitingEnt;
  return {
    ...v,
    longestWaitingMapPos: ent === null ? null : { x: ((ent % MW) + 0.5) * TS, y: (Math.floor(ent / MW) + 0.5) * TS },
  };
}

/** 拍板对话框最多挂多久（真实毫秒），没人点就自动收起，不挡画面也不卡接单。 */
export const DEC_AUTO_HIDE_MS = 30_000;

export interface NightHudCallbacks {
  onSetSpeed: (s: number) => void;
  onFocusWaiting: (mapPos: { x: number; y: number }) => void;
  onSkipToEnd: () => void;
  onDecide: (choice: number) => void;
}

export class NightHudController {
  private prevBoost: number | null = null;
  /** 今晚已画过的事故数（W4：新事故飘一条横幅）。 */
  private prevAccidents = 0;
  private prevClosedLen = 0;
  private barRushShown = false;
  private peakShown = false;
  private bannerHideAt = 0;
  private bannerText = "";
  private prevDriverEarn = new Map<number, number>();
  private decTotalMin = 15;
  private lastDecKey = "";
  private dialogQueue = new DialogQueue();
  /** 拍板对话框第一次显示在屏幕上时的回调（用来配声音）。 */
  setDialogHeadListener(cb: (item: DialogItem) => void): void {
    this.dialogQueue.onHead = cb;
  }
  /** 这件事的对话框是什么时候弹出来的（performance.now，自动收起用）。 */
  private decShownAt = 0;
  /** 关掉拍板对话框后的「待你拍板 · 点开」浮标。 */
  private decPill: HTMLButtonElement | null = null;

  reset(): void {
    this.prevBoost = null;
    this.prevAccidents = 0;
    this.prevClosedLen = 0;
    this.barRushShown = false;
    this.peakShown = false;
    this.bannerHideAt = 0;
    this.bannerText = "";
    this.prevDriverEarn.clear();
    this.lastDecKey = "";
  }

  private maybeTriggerBanner(snap: Snapshot): void {
    const now = performance.now();
    if (!this.peakShown && snap.t >= 1320 && snap.t < 1360) {
      this.peakShown = true;
      this.bannerText = "22:00 晚高峰开始 · 单量要涨了";
      this.bannerHideAt = now + 3000;
    } else if (!this.barRushShown && snap.t >= 1410 && snap.t < 1450) {
      this.barRushShown = true;
      this.bannerText = "23:30 酒吧街散场 · 单量要涨了";
      this.bannerHideAt = now + 3000;
    } else if (snap.boostUntil && snap.boostUntil !== this.prevBoost) {
      // 交警查酒驾（120 分钟，地图上同时开进警车）和博主直播带火（240 分钟）都会让单量上涨
      this.bannerText = snap.boostUntil - snap.t <= 150 ? `${hhmm(snap.t)} 交警查酒驾 · 代驾单暴涨` : `${hhmm(snap.t)} 博主直播带火 · 单量上涨`;
      this.bannerHideAt = now + 3000;
    } else if (snap.closed.length > this.prevClosedLen) {
      this.bannerText = `${hhmm(snap.t)} 跨江大桥临时封闭`;
      this.bannerHideAt = now + 3000;
    } else if ((snap.accidents?.length ?? 0) > this.prevAccidents) {
      const a = snap.accidents[snap.accidents.length - 1]!;
      const what = a.heavy ? "伤人事故" : "剐蹭事故";
      this.bannerText = `${hhmm(snap.t)} ${what} · 已报案，定损 ¥${Math.round(a.claim).toLocaleString("en-US")}`;
      this.bannerHideAt = now + 4000;
    }
    this.prevBoost = snap.boostUntil;
    this.prevAccidents = snap.accidents?.length ?? 0;
    this.prevClosedLen = snap.closed.length;
  }

  /** 检测司机收入增长并在地图上飘出 +¥ 像素字（金额越大字越大）。 */
  emitIncomeFloats(
    snap: Snapshot,
    floatLayer: HTMLElement,
    driverPos: (d: Snapshot["drivers"][number]) => { x: number; y: number },
    offsetX: number,
    offsetY: number,
    scale: number,
    scaleY = scale,
  ): void {
    const doc = floatLayer.ownerDocument;
    for (const d of snap.drivers) {
      const prev = this.prevDriverEarn.get(d.id);
      this.prevDriverEarn.set(d.id, d.earn);
      if (prev !== undefined && d.earn > prev) {
        const delta = Math.round(d.earn - prev);
        if (delta <= 0) continue;
        const mPos = driverPos(d);
        const sPos = mapToScreen(mPos.x, mPos.y - 6, offsetX, offsetY, scale, scaleY);
        const elPop = doc.createElement("span");
        elPop.className = "night-float num";
        elPop.textContent = `+¥${delta}`;
        const fontSize = delta >= 150 ? 16 : delta >= 80 ? 13 : 10;
        elPop.style.fontSize = `calc(${fontSize}px + var(--fs-up))`;
        elPop.style.left = `${Math.round(sPos.x)}px`;
        elPop.style.top = `${Math.round(sPos.y)}px`;
        floatLayer.append(elPop);
        window.setTimeout(() => elPop.remove(), 1200);
      }
    }
  }

  /** 夜里 HUD 的固定 DOM：只建一次，之后每 tick 只改文字和样式（按钮不被替换，点击才不会丢）。 */
  private dom: {
    topBar: HTMLElement;
    meta: HTMLElement;
    time: HTMLElement;
    cashPill: HTMLElement;
    cashTxt: HTMLElement;
    speedBtn: HTMLButtonElement;
    bottomWrap: HTMLElement[];
    road: HTMLElement;
    idle: HTMLElement;
    wait: HTMLElement;
  } | null = null;
  private latestView: NightHudView | null = null;
  private latestCb: NightHudCallbacks | null = null;

  private buildDom(doc: Document, roots: { top: HTMLElement; bottom: HTMLElement }) {
    // 1. 看板：时钟 + 今晚收入；操作台：倍速一排
    const topBar = doc.createElement("div");
    topBar.className = "night-top-bar";

    const clock = doc.createElement("div");
    clock.className = "px-panel night-clock";
    const meta = doc.createElement("div");
    meta.className = "night-clock-meta";
    const time = doc.createElement("div");
    time.className = "night-clock-time num";
    clock.append(meta, time);

    const cashPill = doc.createElement("div");
    cashPill.className = "px-panel night-cash";
    cashPill.append(svgIcon("coin", 16));
    const cashTxt = doc.createElement("span");
    cashTxt.className = "num";
    cashPill.append(cashTxt);

    // 倍速：一个按钮循环 1X → 2X → 4X → 1X
    const speedBtn = doc.createElement("button");
    speedBtn.type = "button";
    speedBtn.className = "px-btn-sec night-speed-btn num";
    speedBtn.dataset.action = "cycle-speed";
    speedBtn.addEventListener("click", () => {
      const curSp = this.latestView?.speed ?? 1;
      const next = curSp === 1 ? 2 : curSp === 2 ? 4 : 1;
      this.latestCb?.onSetSpeed(next);
    });
    topBar.append(clock, cashPill);

    // 4. 底部：三个状态胶囊 + 跑完今晚
    const statusRow = doc.createElement("div");
    statusRow.className = "night-status-row";
    // numFirst：数字在前读成一句话（「3 单在等司机」）；否则「在路上 3」
    const makeStatPill = (dotClass: string, label: string, clickable = false, numFirst = false) => {
      const elStat = doc.createElement(clickable ? "button" : "div");
      elStat.className = "px-panel night-stat-pill" + (clickable ? " clickable" : "");
      if (clickable) {
        (elStat as HTMLButtonElement).type = "button";
        elStat.setAttribute("aria-label", "有几单在等司机，点一下定位等得最久的那单");
      }
      const dot = doc.createElement("i");
      dot.className = "night-dot " + dotClass;
      const txt = doc.createElement("span");
      txt.textContent = label;
      const num = doc.createElement("b");
      num.className = "num";
      if (numFirst) elStat.append(dot, num, txt);
      else elStat.append(dot, txt, num);
      return { pill: elStat, num };
    };
    const road = makeStatPill("amber", "在路上");
    const idle = makeStatPill("teal", "空闲");
    const wait = makeStatPill("yellow", "单在等司机", true, true);
    wait.pill.addEventListener("click", () => {
      const pos = this.latestView?.longestWaitingMapPos;
      if (pos) this.latestCb?.onFocusWaiting(pos);
    });
    statusRow.append(road.pill, idle.pill, wait.pill);
    // 上部看板：时钟 + 今晚收入 + 司机状态
    roots.top.replaceChildren(topBar, statusRow);

    const skipBtn = doc.createElement("button");
    skipBtn.type = "button";
    skipBtn.className = "px-btn night-skip-btn";
    skipBtn.dataset.action = "skip-night";
    const sMain = doc.createElement("span");
    sMain.className = "hud-start-main";
    sMain.textContent = "跑完今晚";
    const sSub = doc.createElement("span");
    sSub.className = "hud-start-sub";
    sSub.textContent = "剩下的交给小周，直接收工结算";
    skipBtn.append(sMain, sSub);
    skipBtn.addEventListener("click", () => this.latestCb?.onSkipToEnd());
    // 下部操作台：倍速 + 跑完今晚（同一行）
    const ctrlRow = doc.createElement("div");
    ctrlRow.className = "night-ctrl-row";
    ctrlRow.append(speedBtn, skipBtn);
    roots.bottom.replaceChildren(ctrlRow);

    this.dom = {
      topBar, meta, time, cashPill, cashTxt, speedBtn,
      bottomWrap: [skipBtn],
      road: road.num, idle: idle.num, wait: wait.num,
    };
    return this.dom;
  }

  render(
    roots: {
      top: HTMLElement;
      mid: HTMLElement;
      dialog: HTMLElement;
      bottom: HTMLElement;
    },
    snap: Snapshot,
    day: number,
    tables: Tables,
    nightStartCash: number,
    speed: number,
    cb: NightHudCallbacks,
  ): void {
    const doc = roots.top.ownerDocument;
    const v = nightHudView(snap, day, tables, nightStartCash, speed);
    this.latestView = v;
    this.latestCb = cb;
    this.maybeTriggerBanner(snap);

    let dom = this.dom;
    if (!dom || !roots.top.contains(dom.topBar) || !roots.bottom.contains(dom.bottomWrap[0])) {
      dom = this.buildDom(doc, roots);
    }
    dom.meta.textContent = v.clockMeta;
    dom.time.textContent = v.clockTime;
    dom.cashPill.className = "px-panel night-cash" + (v.nightNetNeg ? " neg" : " pos");
    dom.cashTxt.textContent = v.nightNetText;
    const spLabel = v.speed === 0 ? "1X" : `${v.speed}X`;
    if (dom.speedBtn.textContent !== spLabel) {
      dom.speedBtn.textContent = spLabel;
      const nextLabel = v.speed === 1 ? "2X" : v.speed === 2 ? "4X" : "1X";
      dom.speedBtn.setAttribute("aria-label", `倍速 ${spLabel}，点一下换成 ${nextLabel}`);
    }
    dom.road.textContent = String(v.onRoadCount);
    dom.idle.textContent = String(v.idleCount);
    dom.wait.textContent = String(v.waitingCount);

    // 2. 横幅（中上部）
    const showBanner = !!this.bannerText && performance.now() < this.bannerHideAt;
    const curBanner = roots.mid.querySelector(".night-banner");
    // 夜里中部只放横幅和「待你拍板」浮标：白天留下的任务卡等一律清掉
    for (const ch of Array.from(roots.mid.children)) {
      if (ch !== this.decPill && !(showBanner && ch === curBanner)) ch.remove();
    }
    if (showBanner && curBanner?.textContent !== this.bannerText) {
      curBanner?.remove();
      const banner = doc.createElement("div");
      banner.className = "px-panel night-banner";
      banner.textContent = this.bannerText;
      roots.mid.prepend(banner);
    }

    // 3. 要你拍板对话框（客户/服务问题判断也走这里，最多 3 个选项；超时走事件的默认项）
    //    换了一件事才重建，倒计时原地更新（按钮不被替换，点击才不会丢）
    if (snap.dec) {
      const def = DEC_TEXT[snap.dec.k];
      const dr = snap.dec.dr != null ? snap.drivers.find((d) => d.id === snap.dec!.dr) : null;
      const key = `${snap.dec.k}:${snap.dec.dr ?? ""}`;
      const isNew = key !== this.lastDecKey;
      if (isNew) {
        this.lastDecKey = key;
        this.decTotalMin = Math.max(1, snap.dec.leftMin);
      }
      const leftMin = Math.max(0, Math.ceil(snap.dec.leftMin));
      const pct = Math.max(0, Math.min(100, (snap.dec.leftMin / this.decTotalMin) * 100));
      const opts = def?.a ?? ["同意", "不接"];
      const defIdx = Math.min(def?.def ?? 1, opts.length - 1);
      const defLabel = opts[defIdx] ?? opts[opts.length - 1]!;

      this.dialogQueue.sync([
        {
          id: `dec-${key}`,
          kind: "decision",
          speaker: "要你拍板",
          urgent: true,
          decKind: snap.dec.k,
          driverId: snap.dec.dr,
          text: def ? `老板，${def.d(dr?.name ?? "")}` : snap.dec.k,
          primaryLabel: opts[0]!,
          secondaryLabel: opts[1],
          tertiaryLabel: opts[2],
          countdownText: `${leftMin}分钟`,
          countdownPct: pct,
          defaultHint: `过时按默认：${defLabel}`,
          onPrimary: () => this.latestCb?.onDecide(0),
          onSecondary: () => this.latestCb?.onDecide(1),
          onTertiary: opts[2] ? () => this.latestCb?.onDecide(2) : undefined,
        },
      ]);
      // 换了一件事才重建对话框，倒计时原地更新（按钮不被替换，点击才不会丢）；
      // 关掉对话框不答时挂一个「待你拍板」浮标，点它能再打开（sim 里还在倒计时）
      const syncDialog = () => {
        renderDispatcherDialog(roots.dialog, this.dialogQueue, syncDialog);
        if (!this.dialogQueue.isDismissed()) {
          this.decPill?.remove();
          this.decPill = null;
          return;
        }
        if (!this.decPill) {
          const pill = doc.createElement("button");
          pill.type = "button";
          pill.className = "px-panel night-dec-pill";
          pill.dataset.action = "reopen-decision";
          pill.textContent = "待你拍板 · 点开";
          pill.addEventListener("click", () => {
            this.dialogQueue.reopen();
            syncDialog();
          });
          this.decPill = pill;
          roots.mid.append(pill);
        }
      };
      if (isNew) this.decShownAt = performance.now();
      if (isNew || (!this.dialogQueue.isDismissed() && !roots.dialog.firstChild)) {
        syncDialog();
      } else if (!this.dialogQueue.isDismissed() && performance.now() - this.decShownAt > DEC_AUTO_HIDE_MS) {
        // 30 秒没人点就自动收起（留「待你拍板」浮标，想补点还能点开；sim 到时间自己走默认）
        this.dialogQueue.dismiss();
        syncDialog();
      } else if (!this.dialogQueue.isDismissed()) {
        const cd = roots.dialog.querySelector(".hud-dialog-count");
        if (cd) cd.textContent = `${leftMin}分钟`;
        const bar = roots.dialog.querySelector(".hud-dialog-bar");
        bar?.setAttribute("aria-valuenow", String(Math.round(pct)));
        const fill = bar?.querySelector("i") as HTMLElement | null;
        if (fill) fill.style.width = `${pct}%`;
      }
    } else if (this.lastDecKey || !roots.dialog.hidden || this.decPill) {
      this.decPill?.remove();
      this.decPill = null;
      this.lastDecKey = "";
      this.dialogQueue.sync([]);
      roots.dialog.hidden = true;
      roots.dialog.replaceChildren();
    }
  }
}
