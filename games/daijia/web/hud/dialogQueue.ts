import type { State } from "../core/api/gen";
import { cashRunway, type Tables } from "../core/day/tables";
import { svgIcon } from "../../../../platform/web/src/ui/icons";
import { shouldStackButtons } from "../../../../platform/web/src/ui/widgets";
import type { DialogItem, DialogKind } from "../core/dialog";
export type { DialogItem, DialogKind };

/** 现金能撑几晚低于预警线时，生成调度员对话框预警条目（DS-185）。 */
export function buildCashRunwayWarningItem(
  st: State,
  tables: Pick<Tables, "cashRunwayWarnNights" | "runwayMinBurn" | "runwayHorizonNights" | "receivableDays"> &
    Partial<Pick<Tables, "staff" | "system">>,
  onPrimary?: () => void,
): DialogItem | null {
  const runway = cashRunway(st, tables);
  if (runway >= tables.cashRunwayWarnNights) return null;
  const totalAr = (st.receivables ?? []).reduce((s, r) => s + r.amount, 0);
  const arPart = totalAr > 0 ? `，另有 ¥${Math.round(totalAr).toLocaleString("en-US")} 企业应收尚未回款` : "";
  return {
    id: `cash-runway-warn-${st.day}`,
    kind: "cashWarning",
    urgent: true,
    text: `现金流预警：账上现金 ¥${Math.round(st.cash).toLocaleString("en-US")}${arPart}，现金只能撑 ${runway.toFixed(1)} 晚（低于 ${tables.cashRunwayWarnNights} 晚警戒线），注意控制垫资与开销！`,
    primaryLabel: "查看运营",
    secondaryLabel: "知道了",
    onPrimary: () => onPrimary?.(),
  };
}

/**
 * 调度员对话框队列：
 * - 按入队顺序依次展示（地盘被抢、突发事件、早上的经营卡片、人手不足提醒等）
 * - 处理完一件自动切换下一件，全部处理完收起
 * - 可随时关掉不答，关掉不阻塞「开始今晚」
 */
export class DialogQueue {
  private items: DialogItem[] = [];
  private batchTotal = 0;
  private batchDone = 0;
  private dismissed = false;
  /** 已处理过的条目 id。 */
  private handled = new Set<string>();
  /** 已经通知过 onShow 的条目 id（每个 id 只通知一次）。 */
  private announced = new Set<string>();
  /** 条目第一次出现（入队）时调用（用来放音效）。 */
  onShow?: (item: DialogItem) => void;
  /** 条目第一次成为屏幕上正在显示的那一个时调用（用来放语音；排在后面的不会抢着出声）。 */
  onHead?: (item: DialogItem) => void;
  private headSeen = new Set<string>();

  /** 渲染时调用：这个条目现在是屏幕上的那一个。每个 id 只通知一次。 */
  markHead(item: DialogItem): void {
    if (this.headSeen.has(item.id)) return;
    this.headSeen.add(item.id);
    this.onHead?.(item);
  }

  private announce(item: DialogItem): void {
    if (this.announced.has(item.id)) return;
    this.announced.add(item.id);
    this.onShow?.(item);
  }

  enqueue(item: DialogItem): void {
    const existing = this.items.findIndex((x) => x.id === item.id);
    if (existing >= 0) {
      this.items[existing] = item;
      return;
    }
    this.announce(item);
    this.items.push(item);
    this.batchTotal += 1;
    this.dismissed = false;
  }

  /** 按给定列表重置当前队列（保留用户主动关掉的状态，除非列表中有新事件）。 */
  sync(incoming: DialogItem[]): void {
    // 已经答过的（点了任一按钮）不再回来：这些条目是按条件每次重新生成的，
    // 比如「司机不够」，点了「先这样」后条件仍然成立
    const nextItems = incoming.filter((x) => !this.handled.has(x.id));
    const prevIds = new Set(this.items.map((x) => x.id));
    const hasNew = nextItems.some((x) => !prevIds.has(x.id));
    this.items = [...nextItems];
    for (const x of nextItems) this.announce(x);
    if (nextItems.length === 0) {
      this.batchTotal = 0;
      this.batchDone = 0;
      this.dismissed = false;
      return;
    }
    if (hasNew || this.batchTotal < nextItems.length) {
      this.batchTotal = nextItems.length;
      this.batchDone = 0;
      this.dismissed = false;
    }
  }

  /** 把指定条目置顶并重新打开对话框（例如点击地图上的黄色「?」）。 */
  prioritize(id: string): boolean {
    const idx = this.items.findIndex((x) => x.id === id);
    if (idx < 0) return false;
    const [item] = this.items.splice(idx, 1);
    this.items.unshift(item!);
    this.dismissed = false;
    return true;
  }

  reopen(): void {
    if (this.items.length > 0) {
      this.dismissed = false;
    }
  }

  current(): DialogItem | null {
    if (this.dismissed || this.items.length === 0) return null;
    return this.items[0] ?? null;
  }

  isOpen(): boolean {
    return this.current() !== null;
  }

  isDismissed(): boolean {
    return this.dismissed;
  }

  length(): number {
    return this.items.length;
  }

  /** 右上角进度 "n/m"。 */
  progressLabel(): string {
    if (this.items.length === 0) return "";
    const total = Math.max(this.batchTotal, this.batchDone + this.items.length);
    const currentIndex = Math.min(total, this.batchDone + 1);
    return `${currentIndex}/${total}`;
  }

  /** 处理当前条目并自动推进到下一件。 */
  resolve(choice: "primary" | "secondary" | "tertiary"): DialogItem | null {
    const head = this.items.shift();
    if (!head) return null;
    this.handled.add(head.id);
    this.batchDone += 1;
    if (choice === "primary") {
      head.onPrimary();
    } else if (choice === "secondary" && head.onSecondary) {
      head.onSecondary();
    } else if (choice === "tertiary" && head.onTertiary) {
      head.onTertiary();
    }
    if (this.items.length === 0) {
      this.batchTotal = 0;
      this.batchDone = 0;
      this.dismissed = false;
    }
    return this.current();
  }

  /** 关掉不答，不阻塞开工。 */
  dismiss(): void {
    this.dismissed = true;
  }

  /** 关掉不答永远不阻塞开始今晚。 */
  canStartNight(charges: number): boolean {
    return charges > 0;
  }
}

export function renderDispatcherDialog(
  root: HTMLElement,
  queue: DialogQueue,
  onChange: () => void,
): void {
  const item = queue.current();
  if (!item) {
    root.hidden = true;
    root.replaceChildren();
    return;
  }

  queue.markHead(item);
  root.hidden = false;
  const doc = root.ownerDocument;
  root.replaceChildren();

  const box = doc.createElement("div");
  box.className = "px-panel hud-dialog" + (item.urgent ? " urgent" : "");

  // 左上角伸出的 68x68 像素头像框 + 名牌
  const portraitWrap = doc.createElement("div");
  portraitWrap.className = "hud-dialog-portrait";
  const nameplate = doc.createElement("span");
  nameplate.className = "hud-dialog-name" + (item.urgent ? " urgent" : "");
  nameplate.textContent = item.speaker ?? "调度员 小周";
  const frame = doc.createElement("div");
  frame.className = "hud-dialog-avatar";
  frame.append(svgIcon("xiaozhou", 56));
  portraitWrap.append(nameplate, frame);
  box.append(portraitWrap);

  // 右上角：进度 n/m 或倒计时 + 关闭按钮
  const topRight = doc.createElement("div");
  topRight.className = "hud-dialog-top";
  if (item.countdownText) {
    const cd = doc.createElement("span");
    cd.className = "hud-dialog-count num urgent";
    cd.textContent = item.countdownText;
    topRight.append(cd);
  } else {
    const count = doc.createElement("span");
    count.className = "hud-dialog-count num";
    count.textContent = queue.progressLabel();
    topRight.append(count);
  }
  const closeBtn = doc.createElement("button");
  closeBtn.type = "button";
  closeBtn.className = "hud-dialog-close";
  closeBtn.setAttribute("aria-label", "关闭对话框");
  closeBtn.textContent = "×";
  closeBtn.addEventListener("click", () => {
    queue.dismiss();
    onChange();
  });
  topRight.append(closeBtn);
  box.append(topRight);

  // 正文（纯 textContent）
  const body = doc.createElement("p");
  body.className = "hud-dialog-text";
  body.textContent = item.text;
  box.append(body);

  if (typeof item.countdownPct === "number") {
    const bar = doc.createElement("div");
    bar.className = "hud-dialog-bar";
    bar.setAttribute("role", "progressbar");
    bar.setAttribute("aria-valuenow", String(Math.round(item.countdownPct)));
    bar.setAttribute("aria-valuemin", "0");
    bar.setAttribute("aria-valuemax", "100");
    if (item.defaultHint) {
      bar.setAttribute("aria-label", item.defaultHint);
    }
    const fill = doc.createElement("i");
    fill.style.width = `${Math.max(0, Math.min(100, item.countdownPct))}%`;
    bar.append(fill);
    box.append(bar);
  }

  if (item.defaultHint) {
    const hint = doc.createElement("p");
    hint.className = "hud-dialog-hint";
    hint.textContent = item.defaultHint;
    box.append(hint);
  }

  // 操作按钮行：长文案或三选项自动纵向堆叠，防止文字溢出按钮框
  const labels = [item.primaryLabel, item.secondaryLabel, item.tertiaryLabel].filter((x): x is string => Boolean(x));
  const actions = doc.createElement("div");
  actions.className = "hud-dialog-actions" + (shouldStackButtons(labels, { maxSingle: 7, maxTotal: 12 }) ? " stacked" : "");
  const primary = doc.createElement("button");
  primary.type = "button";
  primary.className = "px-btn hud-dialog-btn";
  primary.textContent = item.primaryLabel;
  primary.addEventListener("click", () => {
    queue.resolve("primary");
    onChange();
  });
  actions.append(primary);

  if (item.secondaryLabel) {
    const secondary = doc.createElement("button");
    secondary.type = "button";
    secondary.className = "px-btn-sec hud-dialog-btn";
    secondary.textContent = item.secondaryLabel;
    secondary.addEventListener("click", () => {
      queue.resolve("secondary");
      onChange();
    });
    actions.append(secondary);
  }

  if (item.tertiaryLabel) {
    const tertiary = doc.createElement("button");
    tertiary.type = "button";
    tertiary.className = "px-btn-sec hud-dialog-btn";
    tertiary.textContent = item.tertiaryLabel;
    tertiary.dataset.decide = "2";
    tertiary.addEventListener("click", () => {
      queue.resolve("tertiary");
      onChange();
    });
    actions.append(tertiary);
  }
  box.append(actions);

  root.append(box);
}
