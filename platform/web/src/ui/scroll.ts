// 地图横向滚动：拖动 + 松手惯性（纯逻辑，位置单位是世界格，不碰平台 API）。
// 选择：到边界硬停（速度清零），不做回弹——实现简单，地图两侧各有 margin 格外延，硬停时不会露出空白。

/** 惯性衰减时间常数（毫秒）：速度每过 TAU 衰减到 1/e。 */
export const INERTIA_TAU_MS = 325;
/** 速度低于它（格/毫秒，约 0.6 格/秒）就算停下。 */
export const INERTIA_MIN_V = 0.0006;
/** 松手时若最后一次移动已经过去这么久（毫秒），说明手指停住了，不给惯性。 */
export const FLING_STALE_MS = 80;
/** 速度平滑系数：新样本占的比例。 */
export const VELOCITY_BLEND = 0.35;
/** 点提示滚到街区时的收敛时间常数（毫秒）：每过 TAU 剩余距离缩到 1/e；剩余不到 0.01 格就直接到位。 */
export const SCROLL_TO_TAU_MS = 120;

/** 惯性推进 dt 毫秒：指数衰减，位移取精确积分；碰到边界硬停。返回新位置和速度（格/毫秒）。 */
export function inertiaStep(x: number, v: number, dtMs: number, min: number, max: number): { x: number; v: number } {
  if (Math.abs(v) < INERTIA_MIN_V) return { x: Math.min(max, Math.max(min, x)), v: 0 };
  const decay = Math.exp(-dtMs / INERTIA_TAU_MS);
  const nx = x + v * INERTIA_TAU_MS * (1 - decay);
  const nv = v * decay;
  if (nx <= min) return { x: min, v: 0 };
  if (nx >= max) return { x: max, v: 0 };
  return { x: nx, v: Math.abs(nv) < INERTIA_MIN_V ? 0 : nv };
}

export class HScroll {
  /** 当前位置（屏幕中心对着的世界 x，格）。 */
  x: number;
  /** 当前速度（格/毫秒）。 */
  v = 0;
  private dragging = false;
  private lastMoveAt = 0;
  /** 动画目标（点边缘提示时用）：没在拖的时候朝它收敛；手指按下就取消。 */
  private goal: number | null = null;

  constructor(x: number, private min: number, private max: number) {
    this.x = Math.min(max, Math.max(min, x));
  }

  setBounds(min: number, max: number): void {
    this.min = min;
    this.max = max;
    this.x = Math.min(max, Math.max(min, this.x));
  }

  get isDragging(): boolean {
    return this.dragging;
  }

  down(): void {
    this.dragging = true;
    this.v = 0;
    this.goal = null;
  }

  /** 平滑滚到 x（世界格，夹进边界）。竖向不动；手指按下会取消。 */
  animateTo(x: number): void {
    this.goal = Math.min(this.max, Math.max(this.min, x));
    this.v = 0;
  }

  /** 手指移动：dxTiles 是内容跟手移动的反方向（手指往右拖 → 屏幕中心往左 → 为负）。nowMs 是单调时间。 */
  drag(dxTiles: number, nowMs: number): void {
    if (!this.dragging) return;
    const dt = nowMs - this.lastMoveAt;
    this.x = Math.min(this.max, Math.max(this.min, this.x + dxTiles));
    if (this.lastMoveAt > 0 && dt > 0 && dt < 200) {
      const inst = dxTiles / dt;
      this.v = this.v === 0 ? inst : this.v * (1 - VELOCITY_BLEND) + inst * VELOCITY_BLEND;
    }
    this.lastMoveAt = nowMs;
  }

  up(nowMs: number): void {
    this.dragging = false;
    if (nowMs - this.lastMoveAt > FLING_STALE_MS) this.v = 0;
    this.lastMoveAt = 0;
  }

  /** 每帧调用：没在拖的时候按惯性推进。 */
  step(dtMs: number): void {
    if (this.dragging) return;
    if (this.goal !== null) {
      const d = this.goal - this.x;
      if (Math.abs(d) < 0.01) {
        this.x = this.goal;
        this.goal = null;
      } else {
        this.x += d * (1 - Math.exp(-dtMs / SCROLL_TO_TAU_MS));
      }
      return;
    }
    if (this.v === 0) return;
    const r = inertiaStep(this.x, this.v, dtMs, this.min, this.max);
    this.x = r.x;
    this.v = r.v;
  }
}
