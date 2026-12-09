import { describe, expect, it } from "vitest";
import { TextCache } from "../../../platform/web/src/ui/draw";
import { canvasRasterizer } from "../../../platform/web/src/ui/text";

interface FakeCv {
  id: number;
  width: number;
  height: number;
  text: string;
  getContext(t: "2d"): unknown;
}

function setup() {
  let created = 0;
  const factory = (): FakeCv => {
    const cv: FakeCv = {
      id: ++created,
      width: 0,
      height: 0,
      text: "",
      getContext: () => ({
        font: "",
        textBaseline: "",
        fillStyle: "",
        measureText: (t: string) => ({ width: [...t].length * 10 }),
        fillText: (t: string) => void (cv.text = t),
      }),
    };
    return cv;
  };
  const r = canvasRasterizer(factory as never, 1);
  return { r, created: () => created };
}

describe("文字画布回收复用", () => {
  it("一晚上不停出现新文字（时钟、收入）也只会新建有限个画布", () => {
    const { r, created } = setup();
    const released: unknown[] = [];
    const cache = new TextCache(r, 8, (b) => {
      released.push(b.canvas); // 先释放 GL 纹理
      r.recycle?.(b); // 再回收画布
    });
    for (let i = 0; i < 2000; i++) cache.get(`${String(i % 24).padStart(2, "0")}:${String(i % 60).padStart(2, "0")}#${i}`, 20, "x", "#fff");
    expect(cache.size).toBe(8);
    // 探针 1 个 + 缓存容量 8 个 + 淘汰时刻的余量：和 2000 条文字无关
    expect(created()).toBeLessThanOrEqual(1 + 8 + 1);
    expect(released.length).toBe(2000 - 8);
  });

  it("复用的画布内容是新文字，尺寸按新文字重设；缓存命中不重复光栅化", () => {
    const { r } = setup();
    const cache = new TextCache(r, 2, (b) => r.recycle?.(b));
    const a = cache.get("AAAA", 10, "x", "#fff");
    cache.get("BB", 10, "x", "#fff");
    expect(cache.get("AAAA", 10, "x", "#fff")).toBe(a); // 命中，同一个对象
    cache.get("CCCCCCCC", 10, "x", "#fff"); // 淘汰最久没用的 BB，回收它的画布
    const c = cache.get("DDD", 10, "x", "#fff"); // 淘汰 AAAA，回收；然后…
    const reused = cache.get("EEEEEEEEEE", 10, "x", "#fff");
    const cv = reused.canvas as FakeCv;
    expect(cv.text).toBe("EEEEEEEEEE");
    expect(cv.width).toBe(10 * 10 + 2);
    expect(c.canvas).not.toBe(reused.canvas);
  });
});
