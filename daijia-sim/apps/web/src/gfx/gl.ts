// GLRenderer：把 SpriteBatch 画到 WebGL 上。三张内置纹理（白点、柔边圆、车头灯光束）+ 按需上传的画布纹理。
// 上下文丢失（手机切后台常见）时：停止绘制，恢复后重建程序和纹理，并把还活着的画布重新上传。

import { BLEND_ADD, FLOATS_PER_VERTEX, VERTS_PER_QUAD, type SpriteBatch } from "./batch";
import type { FlushSink, TexturePool } from "./context";

const VS = `
attribute vec2 a_pos;
attribute vec2 a_uv;
attribute vec4 a_col;
uniform vec2 u_size;
varying vec2 v_uv;
varying vec4 v_col;
void main() {
  vec2 p = a_pos / u_size * 2.0 - 1.0;
  gl_Position = vec4(p.x, -p.y, 0.0, 1.0);
  v_uv = a_uv;
  v_col = a_col;
}`;

// 底图是 1200×1500 级别的大纹理：纹理坐标必须 highp，否则 mediump 的精度会让 1:1 的像素风错位。
const FS = `
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform sampler2D u_tex;
varying vec2 v_uv;
varying vec4 v_col;
void main() {
  gl_FragColor = texture2D(u_tex, v_uv) * v_col;
}`;

const STRIDE = FLOATS_PER_VERTEX * 4;

type WeakLike = { deref(): object | undefined };
const weak = (o: object): WeakLike => (typeof WeakRef === "function" ? new WeakRef(o) : { deref: () => o });

interface Source {
  ref: WeakLike;
  w: number;
  h: number;
}

/** 透明度剖面：沿长度 0→0.45 从 1 降到 0.4，0.45→1 从 0.4 降到 0（和原渐变 .55 / .22 / 0 三个色标一致）。 */
const beamProfile = (u: number) => (u <= 0.45 ? 1 - 0.6 * (u / 0.45) : 0.4 * (1 - (u - 0.45) / 0.55));

export class GLRenderer implements TexturePool, FlushSink {
  white = 0;
  disc = 0;
  beam = 0;
  lost = false;
  /** 纹理上传统计（排查真机卡顿用）：次数、耗时（毫秒，Date.now 精度）、字节数。 */
  readonly stats = { uploads: 0, uploadMs: 0, uploadBytes: 0 };
  /**
   * 视口覆盖：把「世界画布」（flush 传进来的 width×height）画到真实画布上的这块矩形（左上角原点、真实像素），
   * 可以比真实画布大（超出部分被裁掉）。小游戏里主画布是屏幕大小，地图是另一个尺寸，靠它平移缩放；
   * 为 null 时视口就是 width×height（网页里画布本身就是世界大小）。
   */
  view: { x: number; y: number; w: number; h: number } | null = null;

  private prog!: WebGLProgram;
  private vbo!: WebGLBuffer;
  private aPos = 0;
  private aUv = 0;
  private aCol = 0;
  private uSize: WebGLUniformLocation | null = null;
  private uTex: WebGLUniformLocation | null = null;
  private texs = new Map<number, WebGLTexture>();
  private ids = new WeakMap<object, number>();
  private sources = new Map<number, Source>();
  private next = 1;

  constructor(cv: Pick<HTMLCanvasElement, "addEventListener">, private gl: WebGLRenderingContext) {
    this.init();
    cv.addEventListener("webglcontextlost", (e) => {
      e.preventDefault();
      this.lost = true;
    });
    cv.addEventListener("webglcontextrestored", () => {
      this.init();
      this.reuploadSources();
      this.lost = false;
    });
  }

  private init(): void {
    const gl = this.gl;
    this.texs.clear();
    const compile = (type: number, src: string) => {
      const s = gl.createShader(type)!;
      gl.shaderSource(s, src);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(`着色器编译失败：${gl.getShaderInfoLog(s)}`);
      return s;
    };
    const prog = gl.createProgram()!;
    gl.attachShader(prog, compile(gl.VERTEX_SHADER, VS));
    gl.attachShader(prog, compile(gl.FRAGMENT_SHADER, FS));
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) throw new Error(`着色器链接失败：${gl.getProgramInfoLog(prog)}`);
    this.prog = prog;
    this.aPos = gl.getAttribLocation(prog, "a_pos");
    this.aUv = gl.getAttribLocation(prog, "a_uv");
    this.aCol = gl.getAttribLocation(prog, "a_col");
    this.uSize = gl.getUniformLocation(prog, "u_size");
    this.uTex = gl.getUniformLocation(prog, "u_tex");
    this.vbo = gl.createBuffer()!;

    // 内置纹理的编号固定，恢复上下文后保持不变
    this.white = 1;
    this.disc = 2;
    this.beam = 3;
    this.next = Math.max(this.next, 4);
    this.uploadBytes(this.white, 1, 1, new Uint8Array([255, 255, 255, 255]), false);

    const D = 64;
    const disc = new Uint8Array(D * D * 4);
    for (let y = 0; y < D; y++) {
      for (let x = 0; x < D; x++) {
        const dx = (x + 0.5) / D * 2 - 1;
        const dy = (y + 0.5) / D * 2 - 1;
        const a = Math.max(0, 1 - Math.sqrt(dx * dx + dy * dy));
        const v = Math.round(a * 255);
        disc.set([v, v, v, v], (y * D + x) * 4); // 白色，预乘
      }
    }
    this.uploadBytes(this.disc, D, D, disc, true);

    const BW = 64;
    const BH = 2;
    const beam = new Uint8Array(BW * BH * 4);
    for (let y = 0; y < BH; y++) {
      for (let x = 0; x < BW; x++) {
        const v = Math.round(beamProfile((x + 0.5) / BW) * 255);
        beam.set([v, v, v, v], (y * BW + x) * 4);
      }
    }
    this.uploadBytes(this.beam, BW, BH, beam, true);
  }

  private bindTexture(id: number): WebGLTexture {
    const gl = this.gl;
    let t = this.texs.get(id);
    if (!t) {
      t = gl.createTexture()!;
      this.texs.set(id, t);
    }
    gl.bindTexture(gl.TEXTURE_2D, t);
    return t;
  }

  private setParams(linear: boolean): void {
    const gl = this.gl;
    const f = linear ? gl.LINEAR : gl.NEAREST;
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, f);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, f);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  }

  private uploadBytes(id: number, w: number, h: number, data: Uint8Array, linear: boolean): void {
    const gl = this.gl;
    this.bindTexture(id);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false); // 数据本来就是预乘的
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, data);
    this.setParams(linear);
  }

  private uploadSource(id: number, src: object): void {
    const t0 = Date.now();
    const gl = this.gl;
    this.bindTexture(id);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true); // 画布是非预乘的，上传时预乘，和 Canvas2D 内部一致
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, src as TexImageSource);
    this.setParams(false);
    const sz = src as { width?: number; height?: number };
    this.stats.uploads++;
    this.stats.uploadMs += Date.now() - t0;
    this.stats.uploadBytes += (sz.width ?? 0) * (sz.height ?? 0) * 4;
  }

  /** 等 GPU 把已提交的命令做完（只用来测 GPU 耗时，平时不要调）。 */
  finish(): void {
    if (!this.lost) this.gl.finish();
  }

  /** 把画布/图片变成纹理编号；同一个对象只上传一次，尺寸变了才重传。 */
  textureOf(src: object, w: number, h: number): number {
    let id = this.ids.get(src);
    const known = id === undefined ? undefined : this.sources.get(id);
    if (id !== undefined && known && known.w === w && known.h === h) return id;
    if (id === undefined) {
      id = this.next++;
      this.ids.set(src, id);
      this.purgeDead();
    }
    this.sources.set(id, { ref: weak(src), w, h });
    if (!this.lost) this.uploadSource(id, src);
    return id;
  }

  /** 画布内容变了（比如隔一会儿重画一次的文字叠加层）：按同一个纹理编号重新上传。没上传过的不处理。 */
  refresh(src: object): void {
    const id = this.ids.get(src);
    if (id !== undefined && !this.lost) this.uploadSource(id, src);
  }

  /** 释放一张画布对应的 GPU 纹理（分块的 LRU 淘汰用）；下次再画它会重新上传。 */
  release(src: object): void {
    const id = this.ids.get(src);
    if (id === undefined) return;
    const t = this.texs.get(id);
    if (t) this.gl.deleteTexture(t);
    this.texs.delete(id);
    this.sources.delete(id);
    this.ids.delete(src);
  }

  /** 季节切换会重建底图，旧画布被回收后别让纹理一直占着显存。 */
  private purgeDead(): void {
    if (this.sources.size < 16) return;
    for (const [id, s] of this.sources) {
      if (s.ref.deref() === undefined) {
        const t = this.texs.get(id);
        if (t) this.gl.deleteTexture(t);
        this.texs.delete(id);
        this.sources.delete(id);
      }
    }
  }

  private reuploadSources(): void {
    for (const [id, s] of this.sources) {
      const src = s.ref.deref();
      if (src) this.uploadSource(id, src);
      else this.sources.delete(id);
    }
  }

  clear(): void {
    if (this.lost) return;
    const gl = this.gl;
    gl.viewport(0, 0, gl.drawingBufferWidth, gl.drawingBufferHeight);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
  }

  flush(batch: SpriteBatch, width: number, height: number): void {
    if (this.lost || batch.quads === 0) return;
    const gl = this.gl;
    const v = this.view;
    if (v) gl.viewport(v.x, gl.drawingBufferHeight - v.y - v.h, v.w, v.h);
    else gl.viewport(0, 0, width, height);
    gl.useProgram(this.prog);
    gl.uniform2f(this.uSize, width, height);
    gl.uniform1i(this.uTex, 0);
    gl.activeTexture(gl.TEXTURE0);
    gl.enable(gl.BLEND);

    gl.bindBuffer(gl.ARRAY_BUFFER, this.vbo);
    gl.bufferData(gl.ARRAY_BUFFER, batch.vertexView(), gl.STREAM_DRAW);
    gl.enableVertexAttribArray(this.aPos);
    gl.vertexAttribPointer(this.aPos, 2, gl.FLOAT, false, STRIDE, 0);
    gl.enableVertexAttribArray(this.aUv);
    gl.vertexAttribPointer(this.aUv, 2, gl.FLOAT, false, STRIDE, 8);
    gl.enableVertexAttribArray(this.aCol);
    gl.vertexAttribPointer(this.aCol, 4, gl.UNSIGNED_BYTE, true, STRIDE, 16);

    let blend = -1;
    for (const c of batch.calls) {
      const t = this.texs.get(c.tex);
      if (!t) continue;
      if (c.blend !== blend) {
        blend = c.blend;
        // 预乘 alpha：普通 = ONE, ONE_MINUS_SRC_ALPHA；Canvas 的 lighter = ONE, ONE
        gl.blendFunc(gl.ONE, blend === BLEND_ADD ? gl.ONE : gl.ONE_MINUS_SRC_ALPHA);
      }
      gl.bindTexture(gl.TEXTURE_2D, t);
      gl.drawArrays(gl.TRIANGLES, c.firstQuad * VERTS_PER_QUAD, c.quads * VERTS_PER_QUAD);
    }
  }
}
