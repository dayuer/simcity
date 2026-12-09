import { describe, expect, it } from "vitest";
import { outlineSprite, sprite, type Ctx2D } from "../../../platform/web/src/gfx/pixel";
import { DRIVER_SCALE, scooterOrigin } from "../../../games/daijia/web/art/scooter";

type Rect = { fill: string; x: number; y: number; w: number; h: number };
function fakeCtx() {
  const rects: Rect[] = [];
  const c = {
    fillStyle: "",
    fillRect(x: number, y: number, w: number, h: number) {
      rects.push({ fill: String(this.fillStyle), x, y, w, h });
    },
  };
  return { c: c as unknown as Ctx2D, rects };
}

const ROWS = ["ab.", ".ba"];
const PAL = { a: "#111", b: "#222" };

describe("sprite 缩放", () => {
  it("不传缩放时和以前完全一样：每个像素 1×1", () => {
    const { c, rects } = fakeCtx();
    sprite(c, ROWS, PAL, 10, 20, false);
    expect(rects).toEqual([
      { fill: "#111", x: 10, y: 20, w: 1, h: 1 },
      { fill: "#222", x: 11, y: 20, w: 1, h: 1 },
      { fill: "#222", x: 11, y: 21, w: 1, h: 1 },
      { fill: "#111", x: 12, y: 21, w: 1, h: 1 },
    ]);
  });

  it("1.25 倍：相邻格无缝，总宽 = 列数 × 1.25 取整", () => {
    const { c, rects } = fakeCtx();
    sprite(c, ["aaaa"], PAL, 0, 0, false, 1.25);
    expect(rects.map((r) => [r.x, r.w])).toEqual([[0, 1], [1, 2], [3, 1], [4, 1]]);
    const last = rects[rects.length - 1]!;
    expect(last.x + last.w).toBe(5);
    // 9 列的小人放大后总宽 11
    const nine = fakeCtx();
    sprite(nine.c, ["aaaaaaaaa"], PAL, 0, 0, false, 1.25);
    const e = nine.rects[nine.rects.length - 1]!;
    expect(e.x + e.w).toBe(11);
    for (let i = 1; i < nine.rects.length; i++) {
      expect(nine.rects[i]!.x).toBe(nine.rects[i - 1]!.x + nine.rects[i - 1]!.w);
    }
  });

  it("镜像时放大后仍然左右翻转", () => {
    const a = fakeCtx();
    const b = fakeCtx();
    sprite(a.c, ["ab."], PAL, 0, 0, false, 1.25);
    sprite(b.c, ["ab."], PAL, 0, 0, true, 1.25);
    expect(a.rects.map((r) => r.fill)).toEqual(["#111", "#222"]);
    expect(b.rects.map((r) => r.fill)).toEqual(["#222", "#111"]);
  });
});

describe("outlineSprite 缩放", () => {
  it("不传缩放时仍是每格四个 1×1 的描边点", () => {
    const { c, rects } = fakeCtx();
    outlineSprite(c, ["a"], 5, 5, false, "#000");
    expect(rects.length).toBe(4);
    expect(rects.every((r) => r.w === 1 && r.h === 1)).toBe(true);
  });

  it("放大后描边向四周各外扩 1 像素", () => {
    const { c, rects } = fakeCtx();
    outlineSprite(c, ["a"], 5, 5, false, "#000", 2);
    const minX = Math.min(...rects.map((r) => r.x));
    const maxX = Math.max(...rects.map((r) => r.x + r.w));
    const minY = Math.min(...rects.map((r) => r.y));
    const maxY = Math.max(...rects.map((r) => r.y + r.h));
    expect([minX, maxX, minY, maxY]).toEqual([4, 8, 4, 8]); // 精灵占 5..7，外扩 1
  });
});

describe("scooterOrigin（脚底中心锚点）", () => {
  it("倍数为 1 时和原来的 (x-4, y-9) 一致", () => {
    expect(scooterOrigin(100, 50, 1)).toEqual({ x: 96, y: 41 });
    expect(scooterOrigin(100.4, 50.6, 1)).toEqual({ x: 96, y: 42 });
  });

  it("放大后脚底线和水平中心不变", () => {
    const k = DRIVER_SCALE;
    const o = scooterOrigin(100, 50, k);
    const bottom = o.y + Math.round(11 * k); // 放大后高 14
    const centerX = o.x + Math.round(9 * k) / 2;
    expect(bottom).toBe(52); // 原来 y-9+11 = 52
    expect(Math.abs(centerX - 100.5)).toBeLessThanOrEqual(0.75);
  });

  it("放大倍数是在 1.25 基础上再放大 19%（1.4875）", () => {
    expect(DRIVER_SCALE).toBeCloseTo(1.25 * 1.19, 6);
  });
});
