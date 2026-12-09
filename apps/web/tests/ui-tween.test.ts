import { describe, expect, it } from "vitest";
import { NumberTween } from "../../../platform/web/src/ui/tween";

describe("NumberTween", () => {
  it("从旧值滚到新值，到时间落在整数目标上", () => {
    const t = new NumberTween(100);
    expect(t.value).toBe(100);
    t.to(500, 0);
    t.step(150, 300); // 一半时间
    expect(t.value).toBeGreaterThan(100);
    expect(t.value).toBeLessThan(500);
    t.step(300, 300);
    expect(t.value).toBe(500);
    expect(t.active).toBe(false);
  });
  it("中途改目标从当前值接着滚；目标没变不重置", () => {
    const t = new NumberTween(0);
    t.to(100, 0);
    t.step(100, 200);
    const mid = t.value;
    t.to(100, 100); // 同一个目标
    expect(t.value).toBe(mid);
    t.to(0, 100);
    expect(t.value).toBe(mid);
    t.step(300, 400); // 起点 100，经过 200ms，k=0.5，还在路上
    expect(t.value).toBeGreaterThan(0);
    expect(t.value).toBeLessThan(mid);
    expect(t.active).toBe(true);
    t.step(500, 400); // 经过 400ms，k=1，落在目标
    expect(t.value).toBe(0);
    expect(t.active).toBe(false);
  });
});
