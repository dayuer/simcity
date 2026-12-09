// 一个滚动容器的位置和惯性：包装地图用的 HScroll，位置单位是像素。
import { HScroll } from "./scroll";

export class ListScroll {
  private s = new HScroll(0, 0, 0);

  get y(): number {
    return this.s.x;
  }

  get moving(): boolean {
    return this.s.isDragging || this.s.v !== 0;
  }

  /** 内容总高度和容器高度变了：更新边界，位置夹回范围内。 */
  setContent(contentH: number, viewH: number): void {
    this.s.setBounds(0, Math.max(0, contentH - viewH));
  }

  down(): void {
    this.s.down();
  }

  /** dy：手指的纵向位移（向上拖为负）。内容跟手，所以偏移加 -dy。 */
  drag(dy: number, nowMs: number): void {
    this.s.drag(-dy, nowMs);
  }

  up(nowMs: number): void {
    this.s.up(nowMs);
  }

  step(dtMs: number): void {
    this.s.step(dtMs);
  }
}
