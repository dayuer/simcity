import { playNoise, playTone, type ToneStep } from "../../../../platform/web/src/audio/synth";
import type { SfxId, SfxOpts } from "./types";

export type SfxRecipe = (ctx: AudioContext, dest: AudioNode, t: number, o: SfxOpts) => void;

const tones =
  (steps: ToneStep[]): SfxRecipe =>
  (ctx, dest, t) => {
    for (const s of steps) playTone(ctx, dest, t, s);
  };

/** 一串等间隔的音（升调乐句）。 */
const run = (freqs: number[], step: number, lastDur: number, gain = 0.22): ToneStep[] =>
  freqs.map((freq, i) => ({
    freq,
    at: i * step,
    dur: i === freqs.length - 1 ? lastDur : step * 1.1,
    gain,
  }));

export const SFX: Record<SfxId, SfxRecipe> = {
  // 夜里
  orderNew: tones([{ freq: 520, to: 780, dur: 0.08, type: "sine", gain: 0.2 }]),
  orderNewVip: tones([{ freq: 1040, to: 1560, dur: 0.1, type: "sine", gain: 0.22 }]),
  orderNewLong: tones([
    { freq: 520, to: 780, dur: 0.08, type: "sine", gain: 0.2 },
    { freq: 780, to: 1040, dur: 0.1, at: 0.08, type: "sine", gain: 0.2 },
  ]),
  orderDone: (ctx, dest, t, o) => {
    const k = 1 + 0.5 * Math.min(1, Math.max(0, o.level ?? 0));
    playTone(ctx, dest, t, { freq: 988 * k, dur: 0.06, gain: 0.16 });
    playTone(ctx, dest, t, { freq: 1319 * k, dur: 0.14, at: 0.06, gain: 0.16 });
  },
  orderLost: tones([{ freq: 196, to: 147, dur: 0.14, gain: 0.14 }]),
  decision: tones([
    { freq: 880, dur: 0.12, type: "triangle", gain: 0.28 },
    { freq: 1175, dur: 0.22, at: 0.14, type: "triangle", gain: 0.28 },
  ]),
  decisionTick: tones([{ freq: 1500, dur: 0.02, gain: 0.1 }]),
  alarm: tones(
    [0, 1, 2, 3].flatMap((i) => [
      { freq: 880, at: i * 0.18, dur: 0.09, gain: 0.26 },
      { freq: 660, at: i * 0.18 + 0.09, dur: 0.09, gain: 0.26 },
    ]),
  ),
  warn: tones([
    { freq: 440, dur: 0.1, type: "triangle", gain: 0.24 },
    { freq: 440, dur: 0.1, at: 0.15, type: "triangle", gain: 0.24 },
  ]),
  callZone: (ctx, dest, t) => {
    playNoise(ctx, dest, t, 0.06, { gain: 0.18, highpass: 1500 });
    playTone(ctx, dest, t, { freq: 1200, dur: 0.03, at: 0.07, gain: 0.12 });
  },
  dueEnd: tones(
    [0, 1, 2].map((i) => ({ freq: 1047, at: i * 0.22, dur: 0.18, type: "triangle" as OscillatorType, gain: 0.26 })),
  ),

  // 白天和界面
  uiTap: tones([{ freq: 1200, dur: 0.025, gain: 0.08 }]),
  purchase: (ctx, dest, t) => {
    playNoise(ctx, dest, t, 0.03, { gain: 0.12, highpass: 2500 });
    playTone(ctx, dest, t, { freq: 1568, dur: 0.05, at: 0.02, gain: 0.16 });
    playTone(ctx, dest, t, { freq: 2093, dur: 0.12, at: 0.07, gain: 0.16 });
  },
  deny: tones([
    { freq: 220, dur: 0.08, gain: 0.18 },
    { freq: 220, dur: 0.08, at: 0.12, gain: 0.18 },
  ]),
  stolen: tones([
    { freq: 110, to: 82, dur: 0.4, type: "triangle", gain: 0.4 },
    { freq: 55, dur: 0.4, type: "sine", gain: 0.3 },
  ]),
  cashWarn: tones([
    { freq: 82, to: 55, dur: 0.6, type: "triangle", gain: 0.45 },
    { freq: 41, dur: 0.6, type: "sine", gain: 0.35 },
  ]),

  // 结算
  settleLine: tones([{ freq: 1760, dur: 0.02, gain: 0.08 }]),
  settleRoll: tones(
    (() => {
      const out: ToneStep[] = [];
      let at = 0;
      let gap = 0.09;
      for (let i = 0; i < 8; i++) {
        out.push({ freq: 1320, at, dur: 0.02, gain: 0.08 });
        at += gap;
        gap *= 0.85;
      }
      return out;
    })(),
  ),
  settleLand: (ctx, dest, t) => {
    playNoise(ctx, dest, t, 0.15, { gain: 0.14, highpass: 3000 });
    playTone(ctx, dest, t, { freq: 1047, dur: 0.08, gain: 0.2 });
    playTone(ctx, dest, t, { freq: 1568, dur: 0.3, at: 0.08, type: "triangle", gain: 0.24 });
  },
  fanfare: tones(run([523, 659, 784, 1047], 0.1, 0.35)),
  record: tones(run([523, 659, 784, 1047, 1319, 1568], 0.1, 0.55)),
};

/** 同一个音效在窗口内只放行第一声。没配窗口的每次都放行。 */
export class Throttle {
  private last = new Map<SfxId, number>();
  constructor(private gaps: Partial<Record<SfxId, number>>) {}
  ok(id: SfxId, nowMs: number): boolean {
    const gap = this.gaps[id] ?? 0;
    const prev = this.last.get(id);
    if (gap > 0 && prev !== undefined && nowMs - prev < gap) return false;
    this.last.set(id, nowMs);
    return true;
  }
}

export const DEFAULT_GAPS: Partial<Record<SfxId, number>> = {
  orderNew: 1000,
  orderNewVip: 1000,
  orderNewLong: 1000,
  orderDone: 300,
  uiTap: 40,
};
