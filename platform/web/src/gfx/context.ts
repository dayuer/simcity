// GLContext2D：实现 CanvasRenderingContext2D 里夜晚场景每帧实际用到的那一小部分，
// 往 SpriteBatch 里写四边形，frame.ts 等绘制代码不用改。
// 不实现的（渐变、路径、旋转）直接抛错，宁可当场失败，也不要悄悄画错。

import { BLEND_ADD, BLEND_NORMAL, SpriteBatch } from "./batch";
import { packPremul, parseColor } from "./color";

/** GL 纹理池：把图片/画布变成纹理编号，并提供三张内置纹理。 */
export interface TexturePool {
  /** 1×1 白点：矩形用它。 */
  readonly white: number;
  /** 柔边圆：中心不透明，到边缘线性衰减到 0（白色，预乘）。 */
  readonly disc: number;
  /** 车头灯光束：沿长度方向 1 → 0.4（在 45% 处）→ 0 的透明度剖面（白色，预乘）。 */
  readonly beam: number;
  textureOf(src: object, w: number, h: number): number;
}

export interface FlushSink {
  flush(batch: SpriteBatch, width: number, height: number): void;
  clear(): void;
}

interface CanvasLike {
  width: number;
  height: number;
  dataset?: DOMStringMap;
}

interface Saved {
  a: number; d: number; e: number; f: number;
  alpha: number; fill: string; op: string;
}

/** 车头灯光束的着色（和原来渐变起点 rgba(255,240,190) 到 rgba(255,236,170) 的平均色接近）。 */
const BEAM_RGB: readonly [number, number, number] = [255, 238, 180];

export class GLContext2D {
  fillStyle = "#000000";
  globalAlpha = 1;
  globalCompositeOperation = "source-over";
  /** 总是最近邻（像素风）；属性只是为了让 `ctx.imageSmoothingEnabled = false` 这类赋值不报错。 */
  imageSmoothingEnabled = false;

  // 只支持缩放 + 平移：x' = a·x + e，y' = d·y + f
  private a = 1;
  private d = 1;
  private e = 0;
  private f = 0;
  private stack: Saved[] = [];
  private warnedOp = false;

  constructor(
    readonly batch: SpriteBatch,
    private pool: TexturePool,
    private sink: FlushSink,
    private cv: CanvasLike,
  ) {}

  private blend(): number {
    const op = this.globalCompositeOperation;
    if (op === "lighter") return BLEND_ADD;
    if (op !== "source-over" && !this.warnedOp) {
      this.warnedOp = true;
      console.warn(`gfx: 不支持的混合模式 "${op}"，按普通处理`);
    }
    return BLEND_NORMAL;
  }

  save(): void {
    this.stack.push({ a: this.a, d: this.d, e: this.e, f: this.f, alpha: this.globalAlpha, fill: this.fillStyle, op: this.globalCompositeOperation });
  }

  restore(): void {
    const s = this.stack.pop();
    if (!s) return;
    this.a = s.a; this.d = s.d; this.e = s.e; this.f = s.f;
    this.globalAlpha = s.alpha; this.fillStyle = s.fill; this.globalCompositeOperation = s.op;
  }

  setTransform(a: number, b: number, c: number, d: number, e: number, f: number): void {
    if (b !== 0 || c !== 0) throw new Error("GLContext2D 不支持旋转和斜切");
    this.a = a; this.d = d; this.e = e; this.f = f;
  }

  scale(sx: number, sy: number): void {
    this.a *= sx;
    this.d *= sy;
  }

  translate(tx: number, ty: number): void {
    this.e += this.a * tx;
    this.f += this.d * ty;
  }

  fillRect(x: number, y: number, w: number, h: number): void {
    const [r, g, b, a] = parseColor(this.fillStyle);
    const A = a * this.globalAlpha;
    if (A <= 0) return;
    const x0 = this.a * x + this.e;
    const y0 = this.d * y + this.f;
    const x1 = this.a * (x + w) + this.e;
    const y1 = this.d * (y + h) + this.f;
    this.batch.quad(this.pool.white, this.blend(), x0, y0, x1, y0, x1, y1, x0, y1, 0, 0, 1, 1, packPremul(r, g, b, A));
  }

  /** 只支持整幅清屏（frame.ts 每帧开头清一次）。 */
  clearRect(_x: number, _y: number, _w: number, _h: number): void {
    this.batch.reset();
    this.sink.clear();
  }

  drawImage(img: { width: number; height: number }, ...r: number[]): void {
    let sx = 0, sy = 0, sw = img.width, sh = img.height, dx: number, dy: number, dw: number, dh: number;
    if (r.length === 2) {
      [dx, dy] = r as [number, number];
      dw = img.width;
      dh = img.height;
    } else if (r.length === 4) {
      [dx, dy, dw, dh] = r as [number, number, number, number];
    } else if (r.length === 8) {
      [sx, sy, sw, sh, dx, dy, dw, dh] = r as [number, number, number, number, number, number, number, number];
    } else {
      throw new Error(`GLContext2D.drawImage 不支持 ${r.length + 1} 个参数`);
    }
    if (this.globalAlpha <= 0) return;
    const tex = this.pool.textureOf(img, img.width, img.height);
    const x0 = this.a * dx + this.e;
    const y0 = this.d * dy + this.f;
    const x1 = this.a * (dx + dw) + this.e;
    const y1 = this.d * (dy + dh) + this.f;
    this.batch.quad(
      tex, this.blend(), x0, y0, x1, y0, x1, y1, x0, y1,
      sx / img.width, sy / img.height, (sx + sw) / img.width, (sy + sh) / img.height,
      packPremul(255, 255, 255, this.globalAlpha),
    );
  }

  /** 柔边圆光斑：中心不透明度 a，到半径 r 线性衰减到 0。 */
  softDisc(x: number, y: number, r: number, rgb: readonly [number, number, number], a: number): void {
    const A = a * this.globalAlpha;
    if (A <= 0) return;
    const x0 = this.a * (x - r) + this.e;
    const y0 = this.d * (y - r) + this.f;
    const x1 = this.a * (x + r) + this.e;
    const y1 = this.d * (y + r) + this.f;
    this.batch.quad(this.pool.disc, this.blend(), x0, y0, x1, y0, x1, y1, x0, y1, 0, 0, 1, 1, packPremul(rgb[0], rgb[1], rgb[2], A));
  }

  /**
   * 车头灯光束：corners 是四个角点（x0,y0,…,x3,y3），前两个角在车头、后两个在光束末端，
   * 纹理坐标沿长度方向 0（车头）→ 1（末端），透明度剖面烘焙在光束纹理里。
   */
  headBeam(corners: readonly number[], a: number): void {
    const A = a * this.globalAlpha;
    if (A <= 0) return;
    const p = (i: number) => [this.a * corners[i * 2]! + this.e, this.d * corners[i * 2 + 1]! + this.f] as const;
    const [x0, y0] = p(0);
    const [x1, y1] = p(1);
    const [x2, y2] = p(2);
    const [x3, y3] = p(3);
    this.batch.quad(this.pool.beam, this.blend(), x0, y0, x1, y1, x2, y2, x3, y3, 0, 0, 1, 1, packPremul(BEAM_RGB[0], BEAM_RGB[1], BEAM_RGB[2], A));
  }

  /** 提交本帧、写统计、清空批次。NightRenderer.render 末尾调用。 */
  flush(): void {
    const quads = this.batch.quads;
    const calls = this.batch.calls.length;
    this.sink.flush(this.batch, this.cv.width, this.cv.height);
    if (this.cv.dataset) {
      this.cv.dataset.quads = String(quads);
      this.cv.dataset.calls = String(calls);
    }
    this.batch.reset();
  }

  // 渐变和路径：渲染代码已全部改成 softDisc / headBeam，剩下的调用一律当场失败。
  createRadialGradient(..._a: number[]): never {
    throw new Error("GLContext2D 不支持径向渐变：请改用 softDisc");
  }
  createLinearGradient(..._a: number[]): never {
    throw new Error("GLContext2D 不支持线性渐变：请改用 headBeam");
  }
  beginPath(): never {
    throw new Error("GLContext2D 不支持路径");
  }
}
