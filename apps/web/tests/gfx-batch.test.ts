import { describe, expect, it } from "vitest";
import { BLEND_ADD, BLEND_NORMAL, FLOATS_PER_VERTEX, SpriteBatch } from "../../../platform/web/src/gfx/batch";

const vert = (b: SpriteBatch, i: number) => {
  const v = b.vertexView();
  const o = i * FLOATS_PER_VERTEX;
  return { x: v[o]!, y: v[o + 1]!, u: v[o + 2]!, v: v[o + 3]!, col: b.colorAt(i) };
};

describe("SpriteBatch", () => {
  it("一个四边形写成两个三角形（6 个顶点），角点顺序是 左上、右上、右下、左下", () => {
    const b = new SpriteBatch();
    b.quad(1, BLEND_NORMAL, 0, 0, 10, 0, 10, 5, 0, 5, 0, 0, 1, 1, 0xff112233);
    expect(b.quads).toBe(1);
    // 三角形 (p0,p1,p2) 和 (p0,p2,p3)
    expect([0, 1, 2, 3, 4, 5].map((i) => [vert(b, i).x, vert(b, i).y])).toEqual([
      [0, 0], [10, 0], [10, 5], [0, 0], [10, 5], [0, 5],
    ]);
    expect(vert(b, 1)).toMatchObject({ u: 1, v: 0, col: 0xff112233 });
    expect(vert(b, 2)).toMatchObject({ u: 1, v: 1 });
    expect(vert(b, 5)).toMatchObject({ u: 0, v: 1 });
  });

  it("相邻的同纹理同混合模式合并成一个批次，换纹理或换混合模式才新开", () => {
    const b = new SpriteBatch();
    const q = (tex: number, blend: number) => b.quad(tex, blend, 0, 0, 1, 0, 1, 1, 0, 1, 0, 0, 1, 1, 0xffffffff);
    q(1, BLEND_NORMAL);
    q(1, BLEND_NORMAL);
    q(1, BLEND_ADD);
    q(2, BLEND_ADD);
    q(2, BLEND_ADD);
    expect(b.calls).toEqual([
      { tex: 1, blend: BLEND_NORMAL, firstQuad: 0, quads: 2 },
      { tex: 1, blend: BLEND_ADD, firstQuad: 2, quads: 1 },
      { tex: 2, blend: BLEND_ADD, firstQuad: 3, quads: 2 },
    ]);
  });

  it("超过初始容量会自动扩容，之前的数据不丢", () => {
    const b = new SpriteBatch(2);
    for (let i = 0; i < 9; i++) b.quad(1, BLEND_NORMAL, i, 0, i + 1, 0, i + 1, 1, i, 1, 0, 0, 1, 1, i + 1);
    expect(b.quads).toBe(9);
    expect(vert(b, 0).x).toBe(0);
    expect(vert(b, 8 * 6).x).toBe(8);
    expect(vert(b, 8 * 6).col).toBe(9);
    expect(b.vertexView().length).toBe(9 * 6 * FLOATS_PER_VERTEX);
  });

  it("reset 清空计数和批次，容量保留", () => {
    const b = new SpriteBatch();
    b.quad(1, BLEND_NORMAL, 0, 0, 1, 0, 1, 1, 0, 1, 0, 0, 1, 1, 1);
    b.reset();
    expect(b.quads).toBe(0);
    expect(b.calls).toEqual([]);
    expect(b.vertexView().length).toBe(0);
  });
});
