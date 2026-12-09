import { describe, expect, it } from "vitest";
import { babbleSyllables, driverSpeaker, syllableCount, type Speaker } from "../../../games/daijia/web/audio/babble";

const avg = (xs: number[]) => xs.reduce((a, b) => a + b, 0) / xs.length;

describe("音节数规则", () => {
  it("min(ceil(文字长度 / 3), 14)", () => {
    expect(syllableCount("")).toBe(0);
    expect(syllableCount("好")).toBe(1);
    expect(syllableCount("好的好")).toBe(1);
    expect(syllableCount("好的好的")).toBe(2);
    expect(syllableCount("a".repeat(42))).toBe(14);
    expect(syllableCount("a".repeat(43))).toBe(14);
    expect(syllableCount("a".repeat(300))).toBe(14);
  });

  it("空白不算字", () => {
    expect(syllableCount("好 的 好 的")).toBe(2);
    expect(syllableCount("  \n ")).toBe(0);
  });
});

describe("babbleSyllables", () => {
  const speakers: Speaker[] = ["xiaozhou", "xiaozhou_urgent", "driver_a", "driver_b", "driver_c", "customer"];
  const text = "老板，有个客人迟到了很久，司机想问问你要不要先安抚一下他。";

  it.each(speakers)("%s：每个音节 60–90ms，总长不超过 1.2 秒", (sp) => {
    const s = babbleSyllables(sp, text);
    expect(s.length).toBe(syllableCount(text));
    for (const x of s) {
      expect(x.dur).toBeGreaterThanOrEqual(0.06);
      expect(x.dur).toBeLessThanOrEqual(0.09 + 1e-9);
    }
    const last = s.at(-1)!;
    expect(last.at + last.dur).toBeLessThanOrEqual(1.2 + 1e-9);
  });

  it("最长的文字（14 个音节）也不超过 1.2 秒", () => {
    for (const sp of speakers) {
      const s = babbleSyllables(sp, "字".repeat(100));
      expect(s.length).toBe(14);
      const last = s.at(-1)!;
      expect(last.at + last.dur).toBeLessThanOrEqual(1.2 + 1e-9);
    }
  });

  it("同一个角色同一段文字，每次听起来一样（确定性）", () => {
    expect(babbleSyllables("xiaozhou", text)).toEqual(babbleSyllables("xiaozhou", text));
  });

  it("不同文字听起来不一样", () => {
    expect(babbleSyllables("xiaozhou", text)).not.toEqual(babbleSyllables("xiaozhou", text + "好吗"));
  });

  it("小周偏高、客人偏低；紧急版比平常版更快、音调略升", () => {
    const f = (sp: Speaker) => avg(babbleSyllables(sp, text).map((x) => x.freq));
    const d = (sp: Speaker) => avg(babbleSyllables(sp, text).map((x) => x.dur));
    expect(f("xiaozhou")).toBeGreaterThan(f("customer"));
    expect(f("xiaozhou_urgent")).toBeGreaterThan(f("xiaozhou"));
    expect(d("xiaozhou_urgent")).toBeLessThan(d("xiaozhou"));
    expect(d("customer")).toBeGreaterThan(d("xiaozhou"));
  });

  it("三个司机音色互不相同", () => {
    const f = (sp: Speaker) => avg(babbleSyllables(sp, text).map((x) => x.freq));
    expect(new Set([f("driver_a"), f("driver_b"), f("driver_c")]).size).toBe(3);
  });

  it("句末是“？”：最后两个音节上扬", () => {
    const plain = babbleSyllables("xiaozhou", "你们先到哪个商圈去接人好呢");
    const ask = babbleSyllables("xiaozhou", "你们先到哪个商圈去接人好呢？");
    expect(ask.length).toBe(plain.length); // “？”本身不占音节
    const n = ask.length;
    expect(ask[n - 1]!.freq).toBeGreaterThan(plain[plain.length - 1]!.freq * 1.1);
    expect(ask[n - 2]!.freq).toBeGreaterThan(plain[plain.length - 2]!.freq * 1.05);
    expect(ask[0]!.freq).toBeCloseTo(plain[0]!.freq, 5);
  });

  it("句末是“！”：整体音量 +3dB", () => {
    const plain = babbleSyllables("xiaozhou", "快来看看这个单子吧");
    const shout = babbleSyllables("xiaozhou", "快来看看这个单子吧！");
    const ratio = shout[0]!.gain / plain[0]!.gain;
    expect(ratio).toBeCloseTo(10 ** (3 / 20), 2);
    expect(shout.every((x, i) => Math.abs(x.gain / plain[i]!.gain - ratio) < 1e-9)).toBe(true);
  });

  it("全角和半角的问号感叹号都认", () => {
    const a = babbleSyllables("xiaozhou", "好不好呀?");
    const b = babbleSyllables("xiaozhou", "好不好呀？");
    expect(a.at(-1)!.freq).toBeCloseTo(b.at(-1)!.freq, 5);
  });
});

describe("driverSpeaker", () => {
  it("按司机 id 取模固定分配三套音色", () => {
    expect(driverSpeaker(0)).toBe("driver_a");
    expect(driverSpeaker(1)).toBe("driver_b");
    expect(driverSpeaker(2)).toBe("driver_c");
    expect(driverSpeaker(3)).toBe("driver_a");
    expect(driverSpeaker(7)).toBe("driver_b");
    expect(driverSpeaker(7)).toBe(driverSpeaker(7));
  });

  it("没有主角司机时回落到 driver_a", () => {
    expect(driverSpeaker(null)).toBe("driver_a");
    expect(driverSpeaker(undefined)).toBe("driver_a");
  });
});
