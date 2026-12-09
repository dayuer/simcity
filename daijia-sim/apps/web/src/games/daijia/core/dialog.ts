// 调度员对话框的条目类型。纯类型：产生条目的逻辑在 core/day，渲染它们的 DOM 在 hud/dialogQueue。

export type DialogKind =
  | "stolen"
  | "incident"
  | "morningCard"
  | "understaffed"
  | "cashWarning"
  | "decision"
  | "confirm";

export interface DialogItem {
  id: string;
  kind: DialogKind;
  speaker?: string;
  urgent?: boolean;
  /** 夜里拍板事件的种类（`SnapDec.k`），配声音用。 */
  decKind?: string;
  /** 夜里拍板事件的主角司机 id（`SnapDec.dr`），配声音用。 */
  driverId?: number | null;
  text: string;
  primaryLabel: string;
  secondaryLabel?: string;
  /** 第三个选项（改版拍板最多 3 项；rw-spec 2026-11-20 §5）。 */
  tertiaryLabel?: string;
  defaultHint?: string;
  /** 倒计时进度（0-100，夜里拍板使用）。 */
  countdownPct?: number;
  /** 剩余分钟数文字（如 "3分钟"，夜里拍板使用）。 */
  countdownText?: string;
  onPrimary: () => void;
  onSecondary?: () => void;
  onTertiary?: () => void;
}

