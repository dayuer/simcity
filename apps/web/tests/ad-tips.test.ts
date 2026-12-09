import { describe, expect, it } from "vitest";
import { AD_TIPS, pickAdTips } from "../../../games/daijia/web/day/adTips";

function seeded(seed: number): () => number {
  let s = seed >>> 0;
  return () => {
    s = (Math.imul(s, 1664525) + 1013904223) >>> 0;
    return s / 4294967296;
  };
}

describe("广告位小知识", () => {
  it("每条一句话、不超过 40 个字、没有重复", () => {
    expect(AD_TIPS.length).toBeGreaterThanOrEqual(5);
    for (const t of AD_TIPS) expect([...t].length).toBeLessThanOrEqual(40);
    expect(new Set(AD_TIPS).size).toBe(AD_TIPS.length);
  });

  it("文案里没有真实品牌", () => {
    const banned = ["滴滴", "高德", "新桔", "e代驾", "花小猪", "瓜子", "支付宝", "腾讯"];
    for (const t of AD_TIPS) for (const b of banned) expect(t).not.toContain(b);
  });

  it("抽 5 条不重复，且都来自 AD_TIPS", () => {
    const out = pickAdTips(5, seeded(1));
    expect(out).toHaveLength(5);
    expect(new Set(out).size).toBe(5);
    for (const t of out) expect(AD_TIPS).toContain(t);
  });

  it("同一个种子结果相同，不同种子一般不同", () => {
    expect(pickAdTips(5, seeded(7))).toEqual(pickAdTips(5, seeded(7)));
    expect(pickAdTips(5, seeded(7))).not.toEqual(pickAdTips(5, seeded(8)));
  });

  it("第一条尽量不和上次一样", () => {
    for (let k = 1; k < 30; k++) {
      const first = pickAdTips(5, seeded(k))[0]!;
      expect(pickAdTips(5, seeded(k), first)[0]).not.toBe(first);
    }
  });

  it("n 比总数大时返回全部；rand 恒为 0.9999 也不越界", () => {
    expect(pickAdTips(999, seeded(3))).toHaveLength(AD_TIPS.length);
    expect(pickAdTips(5, () => 0.9999999)).toHaveLength(5);
  });
});
