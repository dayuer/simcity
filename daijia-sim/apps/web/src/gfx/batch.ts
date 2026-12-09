// 一帧的顶点缓冲和绘制批次。纯数据，不碰 GL，所以能在 Node 里测。
// 每个顶点 20 字节：x、y、u、v 四个 float，加一个打包好的预乘 RGBA（Uint32，按 r,g,b,a 字节读）。
// 一个四边形 = 两个三角形 = 6 个顶点，不用索引缓冲（16 位索引有上限，没必要为它分页）。

export const BLEND_NORMAL = 0;
export const BLEND_ADD = 1;

export const FLOATS_PER_VERTEX = 5;
export const VERTS_PER_QUAD = 6;
const QUAD_FLOATS = FLOATS_PER_VERTEX * VERTS_PER_QUAD;

export interface DrawCall {
  tex: number;
  blend: number;
  /** 这个批次的第一个四边形在整帧里的序号。 */
  firstQuad: number;
  quads: number;
}

export class SpriteBatch {
  private f32: Float32Array;
  private u32: Uint32Array;
  private cap: number;
  quads = 0;
  readonly calls: DrawCall[] = [];

  constructor(capQuads = 2048) {
    this.cap = capQuads;
    const ab = new ArrayBuffer(capQuads * QUAD_FLOATS * 4);
    this.f32 = new Float32Array(ab);
    this.u32 = new Uint32Array(ab);
  }

  reset(): void {
    this.quads = 0;
    this.calls.length = 0;
  }

  private grow(): void {
    const cap = this.cap * 2;
    const ab = new ArrayBuffer(cap * QUAD_FLOATS * 4);
    const f32 = new Float32Array(ab);
    f32.set(this.f32);
    this.f32 = f32;
    this.u32 = new Uint32Array(ab);
    this.cap = cap;
  }

  /**
   * 追加一个四边形。四个角（x0,y0）…（x3,y3）依次是 左上、右上、右下、左下，
   * 纹理坐标 (u0,v0)–(u1,v1) 按同样的角顺序铺上去；rgba 是 packPremul 的结果。
   */
  quad(
    tex: number, blend: number,
    x0: number, y0: number, x1: number, y1: number, x2: number, y2: number, x3: number, y3: number,
    u0: number, v0: number, u1: number, v1: number,
    rgba: number,
  ): void {
    if (this.quads === this.cap) this.grow();
    const last = this.calls[this.calls.length - 1];
    if (last && last.tex === tex && last.blend === blend) last.quads++;
    else this.calls.push({ tex, blend, firstQuad: this.quads, quads: 1 });

    const f = this.f32;
    const u = this.u32;
    let o = this.quads * QUAD_FLOATS;
    const put = (x: number, y: number, uu: number, vv: number) => {
      f[o] = x;
      f[o + 1] = y;
      f[o + 2] = uu;
      f[o + 3] = vv;
      u[o + 4] = rgba;
      o += FLOATS_PER_VERTEX;
    };
    put(x0, y0, u0, v0);
    put(x1, y1, u1, v0);
    put(x2, y2, u1, v1);
    put(x0, y0, u0, v0);
    put(x2, y2, u1, v1);
    put(x3, y3, u0, v1);
    this.quads++;
  }

  /** 本帧已写入的顶点数据（给 gl.bufferData 用）。 */
  vertexView(): Float32Array {
    return this.f32.subarray(0, this.quads * QUAD_FLOATS);
  }

  /** 第 i 个顶点的打包颜色（测试用）。 */
  colorAt(vertex: number): number {
    return this.u32[vertex * FLOATS_PER_VERTEX + 4]!;
  }
}
