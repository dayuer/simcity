// 数字跳动：从当前显示值缓出到目标值（现金、营收这类数字变化时用）。纯逻辑，时间由调用方传（毫秒）。

export const TWEEN_MS = 400;

export class NumberTween {
  private from: number;
  private target: number;
  private startAt = 0;
  private cur: number;

  constructor(v: number) {
    this.from = this.target = this.cur = v;
  }

  get value(): number {
    return Math.round(this.cur);
  }

  get active(): boolean {
    return this.cur !== this.target;
  }

  /** 设新目标；和当前目标一样就不动，否则从当前显示值重新出发。 */
  to(v: number, nowMs: number): void {
    if (v === this.target) return;
    this.from = this.cur;
    this.target = v;
    this.startAt = nowMs;
  }

  /** 推进到 nowMs。缓出：先快后慢。 */
  step(nowMs: number, durationMs = TWEEN_MS): void {
    if (!this.active) return;
    const k = Math.min(1, Math.max(0, (nowMs - this.startAt) / durationMs));
    const e = 1 - (1 - k) * (1 - k);
    this.cur = k >= 1 ? this.target : this.from + (this.target - this.from) * e;
  }
}
