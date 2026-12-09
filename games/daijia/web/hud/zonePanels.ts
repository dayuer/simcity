// 商圈小面板：白天「设/取消重点商圈」（Command::SetFocus）、夜里「调人过去」（Input::CallZone）。
// 视图是纯函数（测试直接喂状态），render* 画到 sheet 上。

import { el } from "../../../../platform/web/src/ui/sheet";
import { CALL_CD_MIN, FOCUS_MAX } from "./zones";

export interface FocusPanelView {
  title: string;
  /** focused: 已是重点（可取消）；free: 可设为重点；full: 已满，先取消一个。 */
  mode: "focused" | "free" | "full";
  actionLabel: string;
  note: string;
  /** 点「设为重点」后要发给 sim 的完整槽位列表（setFocus 的 slots）。 */
  nextSlots: number[];
}

/** 白天商圈面板该显示什么（纯函数）。 */
export function focusPanelView(
  zone: { slot: number; name: string },
  focusSlots: number[],
): FocusPanelView {
  const focused = focusSlots.includes(zone.slot);
  if (focused) {
    return {
      title: zone.name,
      mode: "focused",
      actionLabel: "取消重点",
      note: `空闲司机会优先去重点商圈蹲单。最多同时设 ${FOCUS_MAX} 个。`,
      nextSlots: focusSlots.filter((s) => s !== zone.slot),
    };
  }
  if (focusSlots.length >= FOCUS_MAX) {
    return {
      title: zone.name,
      mode: "full",
      actionLabel: `已有 ${FOCUS_MAX} 个重点`,
      note: "先取消一个，再设新的重点商圈。",
      nextSlots: focusSlots,
    };
  }
  return {
    title: zone.name,
    mode: "free",
    actionLabel: "设为重点商圈",
    note: `空闲司机选蹲守点时，重点商圈的场所加分。最多同时设 ${FOCUS_MAX} 个。`,
    nextSlots: [...focusSlots, zone.slot],
  };
}

export function renderZoneFocusPanel(
  root: HTMLElement,
  v: FocusPanelView,
  cb: { onSetFocus: (slots: number[]) => void; onClose: () => void },
): void {
  const act = el("div", "choice");
  const btn = el("button", "px-btn", v.actionLabel) as HTMLButtonElement;
  btn.dataset.action = "set-focus";
  if (v.mode === "full") btn.disabled = true;
  btn.addEventListener("click", () => cb.onSetFocus(v.nextSlots));
  const close = el("button", "px-btn-sec", "关闭");
  close.addEventListener("click", cb.onClose);
  act.append(btn, close);

  root.append(el("h2", "", v.title), el("p", "sub", v.note), act);
}

export interface CallPanelView {
  title: string;
  actionLabel: string;
  disabled: boolean;
  note: string;
  cdLeftMin: number;
}

/** 夜里商圈面板该显示什么（纯函数）。 */
export function callPanelView(zone: { name: string }, cdLeftMin: number): CallPanelView {
  if (cdLeftMin > 0) {
    return {
      title: zone.name,
      actionLabel: `冷却中 · 还剩 ${cdLeftMin} 分钟`,
      disabled: true,
      note: `这个商圈刚叫过人，${CALL_CD_MIN} 游戏分钟内不能重复点名。别的商圈不受影响。`,
      cdLeftMin,
    };
  }
  return {
    title: zone.name,
    actionLabel: "调人过去",
    disabled: false,
    note: `把最近的空闲司机叫到这个商圈门口蹲单。同一个商圈 ${CALL_CD_MIN} 游戏分钟冷却，免费。`,
    cdLeftMin: 0,
  };
}

export function renderZoneCallPanel(
  root: HTMLElement,
  v: CallPanelView,
  cb: { onCall: () => void; onClose: () => void },
): void {
  const act = el("div", "choice");
  const btn = el("button", "px-btn", v.actionLabel) as HTMLButtonElement;
  btn.dataset.action = "call-zone";
  btn.disabled = v.disabled;
  btn.addEventListener("click", () => {
    if (!v.disabled) cb.onCall();
  });
  const close = el("button", "px-btn-sec", "关闭");
  close.addEventListener("click", cb.onClose);
  act.append(btn, close);

  root.append(el("h2", "", v.title), el("p", "sub", v.note), act);
}
