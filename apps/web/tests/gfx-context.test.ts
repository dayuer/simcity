import { describe, expect, it, vi } from "vitest";
import { BLEND_ADD, BLEND_NORMAL, FLOATS_PER_VERTEX, SpriteBatch } from "../../../platform/web/src/gfx/batch";
import { GLContext2D, type FlushSink, type TexturePool } from "../../../platform/web/src/gfx/context";

const WHITE = 1;
const DISC = 2;
const BEAM = 3;

function make() {
  const pool: TexturePool = {
    white: WHITE,
    disc: DISC,
    beam: BEAM,
    textureOf: (src) => (src as { id: number }).id,
  };
  const flushed: { quads: number; calls: number }[] = [];
  const sink = { cleared: 0, flush: (b: SpriteBatch) => void flushed.push({ quads: b.quads, calls: b.calls.length }), clear() { sink.cleared++; } };
  const batch = new SpriteBatch();
  const cv = { width: 400, height: 300, dataset: {} as Record<string, string> };
  const ctx = new GLContext2D(batch, pool, sink as unknown as FlushSink, cv);
  return { ctx, batch, flushed, sink, cv };
}
const pos = (b: SpriteBatch, i: number) => {
  const v = b.vertexView();
  return [v[i * FLOATS_PER_VERTEX]!, v[i * FLOATS_PER_VERTEX + 1]!];
};
const uv = (b: SpriteBatch, i: number) => {
  const v = b.vertexView();
  return [v[i * FLOATS_PER_VERTEX + 2]!, v[i * FLOATS_PER_VERTEX + 3]!];
};

describe("GLContext2D.fillRect", () => {
  it("按当前变换把矩形变成画布像素坐标", () => {
    const { ctx, batch } = make();
    ctx.setTransform(4, 0, 0, 4, -8, -8);
    ctx.fillStyle = "#ff0000";
    ctx.fillRect(3, 5, 2, 1); // x: 4·3−8=4 … 4·5−8=12；y: 4·5−8=12 … 4·6−8=16
    expect(pos(batch, 0)).toEqual([4, 12]);
    expect(pos(batch, 2)).toEqual([12, 16]);
    expect(pos(batch, 5)).toEqual([4, 16]);
  });

  it("颜色按预乘打包：fillStyle 的透明度 × globalAlpha", () => {
    const { ctx, batch } = make();
    ctx.fillStyle = "rgba(10,20,30,0.5)";
    ctx.globalAlpha = 0.5; // A = 0.25 → r=3 g=5 b=8 a=64
    ctx.fillRect(0, 0, 1, 1);
    expect(batch.colorAt(0)).toBe(((64 << 24) | (8 << 16) | (5 << 8) | 3) >>> 0);
  });

  it("完全透明的矩形不入缓冲", () => {
    const { ctx, batch } = make();
    ctx.globalAlpha = 0;
    ctx.fillRect(0, 0, 5, 5);
    expect(batch.quads).toBe(0);
  });

  it("矩形用白色纹理；换成 lighter 混合会新开一个批次", () => {
    const { ctx, batch } = make();
    ctx.fillRect(0, 0, 1, 1);
    ctx.fillRect(1, 0, 1, 1);
    ctx.globalCompositeOperation = "lighter";
    ctx.fillRect(2, 0, 1, 1);
    expect(batch.calls).toEqual([
      { tex: WHITE, blend: BLEND_NORMAL, firstQuad: 0, quads: 2 },
      { tex: WHITE, blend: BLEND_ADD, firstQuad: 2, quads: 1 },
    ]);
  });
});

describe("GLContext2D.drawImage", () => {
  const img = { id: 7, width: 100, height: 50 };

  it("三参数：按图片原尺寸画，纹理坐标铺满", () => {
    const { ctx, batch } = make();
    ctx.drawImage(img as never, 10, 20);
    expect(batch.calls[0]!.tex).toBe(7);
    expect(pos(batch, 0)).toEqual([10, 20]);
    expect(pos(batch, 2)).toEqual([110, 70]);
    expect(uv(batch, 0)).toEqual([0, 0]);
    expect(uv(batch, 2)).toEqual([1, 1]);
    expect(batch.colorAt(0)).toBe(0xffffffff);
  });

  it("五参数：缩放到目标矩形；globalAlpha 作用在整张图上", () => {
    const { ctx, batch } = make();
    ctx.globalAlpha = 0.5;
    ctx.drawImage(img as never, 0, 0, 200, 100);
    expect(pos(batch, 2)).toEqual([200, 100]);
    expect(batch.colorAt(0)).toBe(packHalf());
  });

  it("九参数：只取源矩形的一块", () => {
    const { ctx, batch } = make();
    ctx.drawImage(img as never, 5, 5, 20, 10, 0, 0, 40, 20);
    const u0 = uv(batch, 0);
    expect(u0[0]).toBeCloseTo(0.05, 6);
    expect(u0[1]).toBeCloseTo(0.1, 6);
    const u2 = uv(batch, 2);
    expect(u2[0]).toBeCloseTo(0.25, 6);
    expect(u2[1]).toBeCloseTo(0.3, 6);
    expect(pos(batch, 2)).toEqual([40, 20]);
  });
});

function packHalf() {
  // 白色 × A=0.5 → 每个字节 round(255·.5)=128
  return ((128 << 24) | (128 << 16) | (128 << 8) | 128) >>> 0;
}

describe("GLContext2D 变换栈", () => {
  it("save/restore 同时恢复变换、透明度、颜色、混合模式", () => {
    const { ctx, batch } = make();
    ctx.setTransform(2, 0, 0, 2, 0, 0);
    ctx.globalAlpha = 0.5;
    ctx.save();
    ctx.scale(0.25, 0.25);
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = "lighter";
    ctx.restore();
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(1, 1, 1, 1);
    expect(pos(batch, 0)).toEqual([2, 2]); // 还是 2 倍
    expect(batch.calls[0]!.blend).toBe(BLEND_NORMAL);
    expect(batch.colorAt(0)).toBe(packHalf());
  });

  it("scale 和 translate 按 Canvas 的语义叠加（局部坐标系）", () => {
    const { ctx, batch } = make();
    ctx.setTransform(4, 0, 0, 4, 100, 100);
    ctx.translate(2, 3); // e = 100 + 4·2, f = 100 + 4·3
    ctx.scale(0.5, 0.5); // 缩放系数 4 → 2
    ctx.fillRect(1, 1, 1, 1); // x = 2·1 + 108 = 110, y = 2·1 + 112 = 114
    expect(pos(batch, 0)).toEqual([110, 114]);
  });

  it("带旋转/斜切的 setTransform 直接报错（渲染代码没有用到）", () => {
    const { ctx } = make();
    expect(() => ctx.setTransform(1, 0.5, 0, 1, 0, 0)).toThrow(/旋转/);
  });
});

describe("GLContext2D 其它", () => {
  it("渐变和路径接口直接报错，提示改用 softDisc / headBeam", () => {
    const { ctx } = make();
    expect(() => ctx.createRadialGradient()).toThrow(/softDisc/);
    expect(() => ctx.createLinearGradient()).toThrow(/headBeam/);
    expect(() => ctx.beginPath()).toThrow();
  });

  it("clearRect 丢弃还没提交的内容并清屏", () => {
    const { ctx, batch, sink } = make();
    ctx.fillRect(0, 0, 1, 1);
    ctx.clearRect(0, 0, 400, 300);
    expect(batch.quads).toBe(0);
    expect(sink.cleared).toBe(1);
  });

  it("softDisc 用柔边圆贴图，颜色是 rgb × 透明度 × globalAlpha", () => {
    const { ctx, batch } = make();
    ctx.softDisc(10, 10, 4, [255, 0, 0], 0.5);
    expect(batch.calls[0]!.tex).toBe(DISC);
    expect(pos(batch, 0)).toEqual([6, 6]);
    expect(pos(batch, 2)).toEqual([14, 14]);
    // 255·.5=127.5 → 128；a=round(.5·255)=128
    expect(batch.colorAt(0)).toBe(((128 << 24) | (0 << 16) | (0 << 8) | 128) >>> 0);
  });

  it("headBeam 用光束贴图，四个角点原样传入，纹理坐标沿长度方向 0→1", () => {
    const { ctx, batch } = make();
    ctx.headBeam([0, -1, 16, -3, 16, 3, 0, 1], 0.55);
    expect(batch.calls[0]!.tex).toBe(BEAM);
    expect(pos(batch, 0)).toEqual([0, -1]);
    expect(pos(batch, 1)).toEqual([16, -3]);
    expect(pos(batch, 2)).toEqual([16, 3]);
    expect(uv(batch, 0)[0]).toBe(0);
    expect(uv(batch, 1)[0]).toBe(1);
  });

  it("flush 提交给 sink，写统计到 canvas.dataset，然后清空批次", () => {
    const { ctx, batch, flushed, cv } = make();
    ctx.fillRect(0, 0, 1, 1);
    ctx.globalCompositeOperation = "lighter";
    ctx.fillRect(1, 0, 1, 1);
    ctx.flush();
    expect(flushed).toEqual([{ quads: 2, calls: 2 }]);
    expect(cv.dataset).toMatchObject({ quads: "2", calls: "2" });
    expect(batch.quads).toBe(0);
  });

  it("不认识的混合模式按普通处理，只警告一次", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const { ctx, batch } = make();
    ctx.globalCompositeOperation = "multiply";
    ctx.fillRect(0, 0, 1, 1);
    ctx.fillRect(1, 0, 1, 1);
    expect(batch.calls[0]!.blend).toBe(BLEND_NORMAL);
    expect(warn).toHaveBeenCalledTimes(1);
    warn.mockRestore();
  });
});
