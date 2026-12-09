// 性能分段计时与调试帧率 HUD。

import { getPlatform } from "../../web/src/platform";
import { log, report } from "./wxEnv";

/** 记录最近一帧和峰值耗时（前 WARMUP 帧不计入峰值）。 */
export class Perf {
  last: Record<string, number> = {};
  max: Record<string, number> = {};
  frameNo = 0;
  static readonly WARMUP = 5;

  set(k: string, v: number): void {
    this.last[k] = v;
    if (this.frameNo > Perf.WARMUP && v > (this.max[k] ?? 0)) this.max[k] = v;
  }

  fmt(k: string, digits = 0): string {
    return `${(this.last[k] ?? 0).toFixed(digits)}/${(this.max[k] ?? 0).toFixed(digits)}`;
  }
}

/** 调试模式下左上角的帧率与管线统计画布。 */
export class StatsHud {
  private text = getPlatform().createCanvas();
  private tctx = this.text.getContext("2d") as CanvasRenderingContext2D;
  private frames = 0;
  private since = getPlatform().now();
  private worst = 0;
  private lastFrame = this.since;
  private head = "FPS …";
  x = 0;
  y = 0;
  private dirty = true;
  private body: string[] = [];
  private reported = 0;
  fps = 0;
  readonly w = 250;
  readonly h = 196;

  constructor(private dpr: number) {
    this.text.width = Math.ceil(this.w * dpr);
    this.text.height = Math.ceil(this.h * dpr);
  }

  frame(detail: string, extra: object): boolean {
    const now = getPlatform().now();
    this.worst = Math.max(this.worst, now - this.lastFrame);
    this.lastFrame = now;
    this.frames++;
    const span = now - this.since;
    if (span < 500) return false;
    this.fps = (this.frames * 1000) / span;
    this.head = `FPS ${this.fps.toFixed(1)}  最慢帧间隔 ${this.worst.toFixed(0)}ms`;
    this.dirty = true;
    this.frames = 0;
    this.worst = 0;
    this.since = now;
    if (now - this.reported >= 2000) {
      this.reported = now;
      log(`FPS ${this.fps.toFixed(1)} | ${detail}`);
      report({ type: "fps", fps: Number(this.fps.toFixed(1)), detail, t: Math.round(now), ...extra });
    }
    return true;
  }

  setBody(lines: string[]): void {
    if (lines.join("\n") !== this.body.join("\n")) {
      this.body = lines;
      this.dirty = true;
    }
  }

  paint(): boolean {
    if (!this.dirty) return false;
    this.dirty = false;
    const c = this.tctx;
    const d = this.dpr;
    c.setTransform(d, 0, 0, d, 0, 0);
    c.clearRect(0, 0, this.w, this.h);
    c.fillStyle = "rgba(0,0,0,0.6)";
    c.fillRect(0, 0, this.w, this.h);
    c.fillStyle = "#7ee787";
    c.font = "11px sans-serif";
    c.textBaseline = "top";
    [this.head, ...this.body].forEach((l, i) => c.fillText(l, 6, 4 + i * 14));
    return true;
  }

  get canvas() {
    return this.text;
  }
}
