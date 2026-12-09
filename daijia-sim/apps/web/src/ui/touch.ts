// 点击识别：按下记住命中的节点，移动超过阈值就当拖动（不触发点击），抬起时仍在同一节点上才触发 onTap。
// 纯逻辑，坐标单位和 hitTest 一致（逻辑像素）。

import { hitTest, type UiNode } from "./layout";

export const TAP_SLOP = 10;

export class TapTracker {
  /** 当前按下的节点，用来画按下效果。 */
  pressed: UiNode | null = null;
  private sx = 0;
  private sy = 0;
  private moved = false;
  /** 上一次移动的位置，滚动用。 */
  private lx = 0;
  private ly = 0;

  constructor(private root: () => UiNode | null) {}

  /** 已经超过点击阈值，变成拖动。 */
  get dragging(): boolean {
    return this.moved;
  }

  down(x: number, y: number): void {
    const r = this.root();
    this.pressed = r ? hitTest(r, x, y) : null;
    this.sx = x;
    this.sy = y;
    this.lx = x;
    this.ly = y;
    this.moved = false;
  }

  /** 返回相对上一次移动的纵向增量。 */
  move(x: number, y: number): number {
    const dy = y - this.ly;
    this.lx = x;
    this.ly = y;
    if (Math.hypot(x - this.sx, y - this.sy) > TAP_SLOP) {
      this.moved = true;
      this.pressed = null;
    }
    return dy;
  }

  /** 返回被点中的节点（已调用它的 onTap），没有则 null。 */
  up(x: number, y: number): UiNode | null {
    const target = this.pressed;
    const dragged = this.moved || Math.hypot(x - this.sx, y - this.sy) > TAP_SLOP;
    this.pressed = null;
    const r = this.root();
    if (!target || dragged || !r) return null;
    if (hitTest(r, x, y) !== target) return null;
    target.onTap?.();
    return target;
  }

  cancel(): void {
    this.pressed = null;
  }
}
