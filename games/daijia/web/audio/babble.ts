import { playTone } from "../../../../platform/web/src/audio/synth";

export type Speaker =
  | "xiaozhou"
  | "xiaozhou_urgent"
  | "driver_a"
  | "driver_b"
  | "driver_c"
  | "customer";

interface Profile {
  /** 基准音高（Hz）。 */
  base: number;
  /** 一个音节的时长（秒）。 */
  dur: number;
  /** 音节之间的间隔（秒）。 */
  gap: number;
  /** 音高随机起伏的幅度（半音）。 */
  wobble: number;
  type: OscillatorType;
  gain: number;
}

const PROFILES: Record<Speaker, Profile> = {
  // 调度员小周：偏高、偏快、轻快
  xiaozhou: { base: 520, dur: 0.062, gap: 0.01, wobble: 4, type: "square", gain: 0.09 },
  // 拍板或紧急：更快、音调略升
  xiaozhou_urgent: { base: 590, dur: 0.06, gap: 0.004, wobble: 5, type: "square", gain: 0.1 },
  // 三个司机：中音区，三套互不相同
  driver_a: { base: 330, dur: 0.075, gap: 0.014, wobble: 3, type: "triangle", gain: 0.14 },
  driver_b: { base: 270, dur: 0.08, gap: 0.016, wobble: 3, type: "square", gain: 0.08 },
  driver_c: { base: 390, dur: 0.07, gap: 0.012, wobble: 4, type: "triangle", gain: 0.14 },
  // 客人：偏低，带点拖腔
  customer: { base: 210, dur: 0.09, gap: 0.02, wobble: 2, type: "triangle", gain: 0.15 },
};

export interface Syllable {
  freq: number;
  dur: number;
  /** 相对起始时间的偏移（秒）。 */
  at: number;
  gain: number;
}

const MAX_SYLLABLES = 14;
/** 拟声总长上限（秒）。 */
const MAX_TOTAL = 1.2;
/** 音高上扬：最后两个音节的倍率。 */
const RISE = [1.12, 1.25];
const SHOUT_GAIN = 10 ** (3 / 20);

/** 要念的字数（不算空白和句末标点）。 */
function chars(text: string): string[] {
  return [...text.replace(/\s+/g, "")];
}

/** 音节数 = min(ceil(字数 / 3), 14)。 */
export function syllableCount(text: string): number {
  return Math.min(Math.ceil(chars(text).length / 3), MAX_SYLLABLES);
}

/** 按司机 id 取模固定分配三套音色；没有主角司机时用 driver_a。 */
export function driverSpeaker(id: number | null | undefined): Speaker {
  if (id === null || id === undefined) return "driver_a";
  return (["driver_a", "driver_b", "driver_c"] as const)[((id % 3) + 3) % 3]!;
}

function hash(text: string): number {
  let h = 2166136261;
  for (const c of text) h = Math.imul(h ^ c.codePointAt(0)!, 16777619);
  return h >>> 0;
}

/** 确定性的小随机：同一段文字永远听起来一样。 */
function rng(seed: number): () => number {
  let s = seed || 1;
  return () => {
    s ^= s << 13;
    s ^= s >>> 17;
    s ^= s << 5;
    return (s >>> 0) / 4294967296;
  };
}

/**
 * 把一段文字翻成一串"叽里咕噜"的音节（纯函数，不碰 AudioContext）。
 * 句末是"？"最后两个音节上扬，是"！"整体 +3dB。
 */
export function babbleSyllables(speaker: Speaker, text: string): Syllable[] {
  const p = PROFILES[speaker];
  const trimmed = text.trim();
  const last = trimmed.slice(-1);
  const question = last === "？" || last === "?";
  const shout = last === "！" || last === "!";
  const body = trimmed.replace(/[？?！!。，、…\s]+$/u, "");
  const n = syllableCount(body);
  const rand = rng(hash(speaker + body));

  // 总长超过上限时把间隔和时长一起按比例压缩（客人拖腔最长）
  const step = p.dur + p.gap;
  const scale = Math.min(1, MAX_TOTAL / (n * step));
  const dur = Math.max(0.06, p.dur * scale);
  const gap = p.gap * scale;
  const out: Syllable[] = [];
  let at = 0;
  for (let i = 0; i < n; i++) {
    const semis = (rand() * 2 - 1) * p.wobble;
    let freq = p.base * 2 ** (semis / 12);
    if (question && i >= n - 2) freq *= RISE[i - (n - 2)]!;
    const gain = p.gain * (0.8 + rand() * 0.2) * (shout ? SHOUT_GAIN : 1);
    out.push({ freq, dur, at, gain });
    at += dur + gap;
  }
  return out;
}

/** 在 t 时刻起播放拟声，经 dest 出声。 */
export function playBabble(ctx: AudioContext, dest: AudioNode, t: number, speaker: Speaker, text: string): void {
  const p = PROFILES[speaker];
  for (const s of babbleSyllables(speaker, text)) {
    playTone(ctx, dest, t, { freq: s.freq, dur: s.dur, at: s.at, type: p.type, gain: s.gain });
  }
}
