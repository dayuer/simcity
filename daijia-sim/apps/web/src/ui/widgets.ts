// apps/web/src/ui/widgets.ts
// 常用控件的节点构建函数：只产出 UiNode，样式沿用 theme；不碰画布。

import { COLOR, FONT } from "./theme";
import { LINE_HEIGHT, SHADOW, type UiNode } from "./layout";

export interface ButtonOpts {
  id?: string;
  text: string;
  onTap: () => void;
  primary?: boolean;
  disabled?: boolean;
  w?: UiNode["w"];
  h?: number;
  grow?: number;
  /** 字号，缺省 18。 */
  size?: number;
}

/** 立体像素按钮（主色 / 次色）。以 minH 兜底保持最小高度，文字折行时自动撑高而不溢出边框。 */
export function button(o: ButtonOpts): UiNode {
  const h = o.h ?? 52;
  const size = o.size ?? 18;
  return {
    id: o.id,
    text: o.text,
    w: o.w,
    minH: h,
    grow: o.grow,
    pad: Math.min(10, Math.max(6, Math.round((h - SHADOW - size * LINE_HEIGHT) / 2))),
    onTap: o.onTap,
    disabled: o.disabled,
    style: {
      look: o.primary ? "primary" : "secondary",
      color: o.primary ? COLOR.onAmber : COLOR.text,
      size,
      font: FONT.disp,
      textAlign: "center",
    },
  };
}

export interface TabBarOpts {
  id: string;
  labels: string[];
  active: number;
  onPick: (i: number) => void;
}

/** 底部页签：等分宽度，选中的是主色按钮。子节点 id 是 `${id}-${下标}`。 */
export function tabBar(o: TabBarOpts): UiNode {
  return {
    id: o.id,
    dir: "row",
    w: "fill",
    h: 56,
    gap: 4,
    children: o.labels.map((label, i) => ({
      id: `${o.id}-${i}`,
      text: label,
      w: 0, // 自然宽度记 0，剩余空间按 grow 均分，页签宽度才与文字长短无关
      grow: 1,
      pad: 12,
      onTap: () => o.onPick(i),
      style: {
        look: i === o.active ? ("primary" as const) : ("secondary" as const),
        color: i === o.active ? COLOR.onAmber : COLOR.text,
        size: 18,
        font: FONT.disp,
        textAlign: "center" as const,
      },
    })),
  };
}

export interface StepperOpts {
  id: string;
  value: number;
  min: number;
  max: number;
  onChange: (v: number) => void;
  /** 中间显示的文字，缺省显示数值。 */
  label?: string;
}

/** 拨杆：「− 数值 +」，现有的「今晚休息 +/−」用它。子节点 id 是 `${id}-dec` / `${id}-inc`。 */
export function stepper(o: StepperOpts): UiNode {
  const side = (suffix: "dec" | "inc", text: string, next: number, off: boolean): UiNode => ({
    id: `${o.id}-${suffix}`,
    text,
    w: 52,
    h: 48,
    pad: 10,
    disabled: off,
    onTap: () => o.onChange(next),
    style: { look: "secondary", color: COLOR.text, size: 22, font: FONT.disp, textAlign: "center" },
  });
  return {
    id: o.id,
    dir: "row",
    h: 48,
    gap: 8,
    align: "center",
    children: [
      side("dec", "−", o.value - 1, o.value <= o.min),
      { id: `${o.id}-val`, text: o.label ?? String(o.value), grow: 1, h: 48, pad: 12, style: { color: COLOR.text, size: 18, font: FONT.num, textAlign: "center" } },
      side("inc", "+", o.value + 1, o.value >= o.max),
    ],
  };
}

export interface DialogOpts {
  title: string;
  body: string;
  buttons: { id: string; text: string; onTap: () => void; primary?: boolean; disabled?: boolean }[];
}

/** 对话框：整屏半透明遮罩（吞掉点击）+ 居中面板。overlay 节点，放在页面树的最后一个子节点即可叠在上面。 */
export function dialog(o: DialogOpts): UiNode {
  const stack = shouldStackButtons(
    o.buttons.map((b) => b.text),
    { maxSingle: 6, maxTotal: 10 },
  );
  const btnRow: UiNode = stack
    ? {
        dir: "col",
        gap: 8,
        children: o.buttons.map((b) =>
          button({ id: b.id, text: b.text, onTap: b.onTap, primary: b.primary, disabled: b.disabled, w: "fill", h: 44, size: 14 }),
        ),
      }
    : {
        dir: "row",
        gap: 10,
        align: "stretch",
        children: o.buttons.map((b) =>
          button({ id: b.id, text: b.text, onTap: b.onTap, primary: b.primary, disabled: b.disabled, grow: 1, h: 48, size: 16 }),
        ),
      };
  return {
    id: "dialog",
    overlay: true,
    dir: "col",
    w: "fill",
    h: "fill",
    align: "center",
    justify: "center",
    pad: 24,
    style: { fill: "rgba(5,6,12,0.72)" },
    onTap: () => {},
    children: [
      {
        id: "dialog-panel",
        dir: "col",
        w: "fill",
        pad: 18,
        gap: 12,
        onTap: () => {},
        style: { look: "panel" },
        children: [
          { text: o.title, style: { color: COLOR.amber, size: 20, font: FONT.disp } },
          { text: o.body, maxLines: 8, style: { color: COLOR.text, size: 15 } },
          btnRow,
        ],
      },
    ],
  };
}

/** 提示条：overlay 节点，贴在底部居中，不响应点击。显示多久由调用方控制（到时间就不再把它放进树里）。 */
export function toast(text: string): UiNode {
  return {
    id: "toast",
    overlay: true,
    dir: "col",
    w: "fill",
    h: "fill",
    align: "center",
    justify: "end",
    pad: 96,
    children: [
      { id: "toast-bubble", text, pad: 12, maxLines: 2, style: { fill: "rgba(5,6,12,0.88)", color: COLOR.text, size: 15, textAlign: "center" } },
    ],
  };
}

export interface ToggleRowOpts {
  id: string;
  title: string;
  desc: string;
  on: boolean;
  /** 有值表示还没解锁：不放开关，说明换成这段文字，整行灰显。 */
  lockedText?: string;
  onTap: () => void;
}

/** 开关行：左边标题 + 说明，右边「开 / 关」按钮（id 是 `${id}-sw`）。运营手段用它。 */
export function toggleRow(o: ToggleRowOpts): UiNode {
  const locked = o.lockedText !== undefined;
  const kids: UiNode[] = [
    {
      dir: "col",
      grow: 1,
      gap: 2,
      children: [
        { text: o.title, style: { color: locked ? COLOR.dim : COLOR.text, size: 15, font: FONT.disp } },
        { text: locked ? o.lockedText! : o.desc, maxLines: 4, style: { color: COLOR.dim, size: 12 } },
      ],
    },
  ];
  if (!locked) {
    kids.push({
      id: `${o.id}-sw`,
      text: o.on ? "开" : "关",
      w: 60,
      h: 40,
      pad: 8,
      onTap: o.onTap,
      style: { look: o.on ? "primary" : "secondary", color: o.on ? COLOR.onAmber : COLOR.text, size: 15, font: FONT.disp, textAlign: "center" },
    });
  }
  return { id: o.id, dir: "row", gap: 10, pad: 12, align: "center", style: { look: "panel" }, children: kids };
}

export interface ChoiceCardOpts {
  id: string;
  title: string;
  desc: string;
  active: boolean;
  onTap: () => void;
}

/** 选项卡：整张卡可点，当前项主色。策略、方案这类单选用它。 */
export function choiceCard(o: ChoiceCardOpts): UiNode {
  return {
    id: o.id,
    dir: "col",
    gap: 3,
    pad: 12,
    onTap: o.onTap,
    style: { look: o.active ? "primary" : "secondary" },
    children: [
      { text: o.active ? `${o.title}（当前）` : o.title, maxLines: 2, style: { color: o.active ? COLOR.onAmber : COLOR.text, size: 15, font: FONT.disp } },
      { text: o.desc, maxLines: 4, style: { color: o.active ? COLOR.onAmber : COLOR.dim, size: 12 } },
    ],
  };
}

export interface SegmentedOpts {
  id: string;
  options: { label: string; active: boolean; disabled?: boolean }[];
  onPick: (i: number) => void;
}

/** 分段按钮：一行等分，当前项主色，禁用项灰且不响应。子节点 id 是 `${id}-${下标}`。 */
export function segmented(o: SegmentedOpts): UiNode {
  return {
    id: o.id,
    dir: "row",
    gap: 4,
    h: 48,
    children: o.options.map((op, i) => ({
      id: `${o.id}-${i}`,
      text: op.label,
      grow: 1,
      w: 0,
      h: 48,
      pad: 8,
      disabled: op.disabled,
      onTap: () => o.onPick(i),
      style: { look: op.active ? ("primary" as const) : ("secondary" as const), color: op.active ? COLOR.onAmber : COLOR.text, size: 14, font: FONT.disp, textAlign: "center" as const },
    })),
  };
}

export interface ShopCardOpts {
  id: string;
  title: string;
  desc: string;
  state: "buy" | "owned" | "locked" | "poor";
  priceText: string;
  lockText?: string;
  recommended?: boolean;
  onBuy: () => void;
}

/** 商品卡：标题、说明，底部是价格按钮（id `${id}-buy`）/ 已拥有 / 锁定文字。 */
export function shopCard(o: ShopCardOpts): UiNode {
  const bottom: UiNode =
    o.state === "owned"
      ? { text: "已拥有", style: { color: COLOR.teal, size: 14, font: FONT.disp } }
      : o.state === "locked"
        ? { text: o.lockText ?? "未开放", style: { color: COLOR.dim, size: 13 } }
        : button({ id: `${o.id}-buy`, text: o.priceText, primary: true, disabled: o.state === "poor", onTap: o.onBuy, h: 48 });
  return {
    id: o.id,
    dir: "col",
    gap: 6,
    pad: 12,
    style: { look: "panel" },
    children: [
      { text: (o.recommended && o.state !== "owned" && o.state !== "locked" ? "推荐 " : "") + o.title, style: { color: o.state === "locked" ? COLOR.dim : COLOR.amber, size: 16, font: FONT.disp } },
      { text: o.desc, maxLines: 4, style: { color: COLOR.text, size: 13 } },
      bottom,
    ],
  };
}

/** 按钮行纵向堆叠判定阈值配置。 */
export interface StackThreshold {
  /** 同行最多容纳的按钮数量（超过则竖排，默认 2）。 */
  maxRowCount?: number;
  /** 单个按钮文案最大字符数（按 Unicode 码点计，超过则竖排，默认 7）。 */
  maxSingle?: number;
  /** 多按钮总字符数上限（按 Unicode 码点计，超过则竖排，默认 12）。 */
  maxTotal?: number;
}

/**
 * 判定按钮行行是否应改为纵向堆叠，避免窄屏或长文案导致文字溢出按钮框。
 * 满足任一条件即堆叠：按钮数超过 `maxRowCount`、存在单按钮字数超过 `maxSingle`、或（多按钮时）总字数超过 `maxTotal`。
 */
export function shouldStackButtons(
  labels: readonly string[],
  threshold: StackThreshold = {},
): boolean {
  const { maxRowCount = 2, maxSingle = 7, maxTotal = 12 } = threshold;
  if (labels.length > maxRowCount) return true;
  let total = 0;
  for (const label of labels) {
    const len = [...label].length;
    if (len > maxSingle) return true;
    total += len;
  }
  return labels.length > 1 && total > maxTotal;
}
