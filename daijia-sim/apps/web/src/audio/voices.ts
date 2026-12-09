import { playNoise, playTone } from "./synth";

export type Voice = "lead" | "bass" | "pad" | "kick" | "snare" | "hat";

export const midiHz = (m: number): number => 440 * 2 ** ((m - 69) / 12);

/** 在 t 时刻播一个音符（鼓忽略 midi）。dur 单位秒，vel 0..1。 */
export function playVoice(
  ctx: AudioContext,
  dest: AudioNode,
  voice: Voice,
  t: number,
  midi: number,
  dur: number,
  vel = 1,
): void {
  switch (voice) {
    case "lead":
      playTone(ctx, dest, t, { freq: midiHz(midi), dur: Math.max(0.06, dur), type: "square", gain: 0.07 * vel });
      break;
    case "bass":
      playTone(ctx, dest, t, { freq: midiHz(midi), dur: Math.max(0.08, dur), type: "triangle", gain: 0.2 * vel });
      break;
    case "pad":
      playTone(ctx, dest, t, { freq: midiHz(midi), dur: Math.max(0.2, dur), type: "triangle", gain: 0.05 * vel });
      break;
    case "kick":
      playTone(ctx, dest, t, { freq: 150, to: 45, dur: 0.12, type: "sine", gain: 0.32 * vel });
      break;
    case "snare":
      playNoise(ctx, dest, t, 0.13, { gain: 0.12 * vel, highpass: 1200 });
      break;
    case "hat":
      playNoise(ctx, dest, t, 0.04, { gain: 0.05 * vel, highpass: 7000 });
      break;
  }
}
