import { afterEach, describe, expect, it, vi } from "vitest";
import { packPremul, parseColor } from "../../../platform/web/src/gfx/color";

afterEach(() => vi.restoreAllMocks());

describe("parseColor", () => {
  it("解析 #rgb、#rrggbb、#rrggbbaa", () => {
    expect(parseColor("#f80")).toEqual([255, 136, 0, 1]);
    expect(parseColor("#ffb02e")).toEqual([255, 176, 46, 1]);
    const c = parseColor("#ffb02e80");
    expect(c.slice(0, 3)).toEqual([255, 176, 46]);
    expect(c[3]).toBeCloseTo(128 / 255, 5);
  });

  it("解析 rgb()/rgba()，透明度可以写 .65 或科学计数法", () => {
    expect(parseColor("rgb(10, 20, 30)")).toEqual([10, 20, 30, 1]);
    expect(parseColor("rgba(9,12,40,0.37)")).toEqual([9, 12, 40, 0.37]);
    expect(parseColor("rgba(10,8,20,.65)")).toEqual([10, 8, 20, 0.65]);
    expect(parseColor("rgba(255,255,255,1e-7)")[3]).toBeCloseTo(1e-7, 12);
  });

  it("越界的分量被夹住", () => {
    expect(parseColor("rgba(300,-5,0,2)")).toEqual([255, 0, 0, 1]);
  });

  it("不认识的颜色按品红处理，只警告一次", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    expect(parseColor("blue")).toEqual([255, 0, 255, 1]);
    expect(parseColor("whatever")).toEqual([255, 0, 255, 1]);
    expect(warn).toHaveBeenCalledTimes(1);
  });

  it("缓存有上限：塞很多不同的字符串后仍然能正确解析", () => {
    for (let i = 0; i < 2000; i++) parseColor(`rgba(1,2,3,${i / 2000})`);
    expect(parseColor("#010203")).toEqual([1, 2, 3, 1]);
  });
});

describe("packPremul", () => {
  const unpack = (u: number) => [u & 255, (u >>> 8) & 255, (u >>> 16) & 255, u >>> 24];

  it("按预乘 alpha 打包成 r,g,b,a 四个字节", () => {
    // A = 0.25：r=round(10·.25)=3，g=round(20·.25)=5，b=round(30·.25)=8，a=round(.25·255)=64
    expect(unpack(packPremul(10, 20, 30, 0.25))).toEqual([3, 5, 8, 64]);
  });

  it("不透明白色是 0xFFFFFFFF", () => {
    expect(packPremul(255, 255, 255, 1)).toBe(0xffffffff);
  });

  it("alpha 为 0 时全是 0", () => {
    expect(packPremul(255, 255, 255, 0)).toBe(0);
  });
});
