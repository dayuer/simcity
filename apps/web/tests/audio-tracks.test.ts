import { describe, expect, it } from "vitest";
import { midi, TRACKS, type TrackId } from "../../../games/daijia/web/audio/tracks";
import { midiHz } from "../../../platform/web/src/audio/voices";

describe("midi / midiHz", () => {
  it("音名转 MIDI 号", () => {
    expect(midi("A4")).toBe(69);
    expect(midi("C4")).toBe(60);
    expect(midi("C#4")).toBe(61);
    expect(midi("Bb3")).toBe(58);
    expect(() => midi("H4")).toThrow();
  });

  it("A4 = 440Hz，高八度翻倍", () => {
    expect(midiHz(69)).toBeCloseTo(440, 5);
    expect(midiHz(81)).toBeCloseTo(880, 5);
  });
});

describe("曲子数据", () => {
  const ids = Object.keys(TRACKS) as TrackId[];

  it.each(ids)("%s：所有音符都落在一圈的步数内，音高在可听范围", (id) => {
    const t = TRACKS[id];
    expect(t.layers.length).toBeGreaterThan(0);
    for (const l of t.layers) {
      expect(l.events.length).toBeGreaterThan(0);
      for (const e of l.events) {
        expect(e.step).toBeGreaterThanOrEqual(0);
        expect(e.step).toBeLessThan(t.steps);
        expect(e.len).toBeGreaterThan(0);
        if (l.voice !== "kick" && l.voice !== "snare" && l.voice !== "hat") {
          expect(midiHz(e.midi)).toBeGreaterThan(30);
          expect(midiHz(e.midi)).toBeLessThan(4200);
        }
      }
    }
  });

  it("规格：白天和夜里 16 小节，夜里按 96BPM 分三层 tier，阈值 0.35 / 0.7", () => {
    expect(TRACKS.day.steps).toBe(16 * 16);
    expect(TRACKS.night.steps).toBe(16 * 16);
    expect(TRACKS.night.bpm).toBe(96);
    const tier = (n: 1 | 2 | 3) => TRACKS.night.layers.filter((l) => l.tier === n);
    expect(tier(1).length).toBeGreaterThan(0);
    expect(tier(2).every((l) => l.minHeat === 0.35)).toBe(true);
    expect(tier(3).every((l) => l.minHeat === 0.7)).toBe(true);
    expect(tier(2).length).toBeGreaterThan(0);
    expect(tier(3).length).toBe(1);
  });

  it("白天所有层都不依赖热度", () => {
    expect(TRACKS.day.layers.every((l) => l.minHeat === 0 && l.tier === 1)).toBe(true);
  });

  it("章节短乐句 4 小节、不循环；其余三首循环", () => {
    expect(TRACKS.chapter.steps).toBe(64);
    expect(TRACKS.chapter.loop).toBe(false);
    expect(TRACKS.day.loop && TRACKS.night.loop && TRACKS.settle.loop).toBe(true);
  });
});
