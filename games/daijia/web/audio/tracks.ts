import type { Voice } from "../../../../platform/web/src/audio/voices";

export type TrackId = "day" | "night" | "settle" | "chapter";

export interface NoteEv {
  /** 十六分音符的步序（从 0 开始）。 */
  step: number;
  midi: number;
  /** 持续多少步。 */
  len: number;
  vel?: number;
}

export interface LayerDef {
  id: string;
  voice: Voice;
  /** 1 = 底（一直在），2 = 鼓，3 = 主旋律。 */
  tier: 1 | 2 | 3;
  /** 热度达到它才淡入（tier 1 为 0）。 */
  minHeat: number;
  events: NoteEv[];
}

export interface TrackDef {
  id: TrackId;
  bpm: number;
  /** 一整圈的步数（小节数 × 16）。 */
  steps: number;
  loop: boolean;
  layers: LayerDef[];
}

const PC: Record<string, number> = { C: 0, D: 2, E: 4, F: 5, G: 7, A: 9, B: 11 };
/** "A2" → 45，"C#4" → 61，"Bb3" → 58。 */
export function midi(name: string): number {
  const m = /^([A-G])([#b]?)(-?\d)$/.exec(name);
  if (!m) throw new Error(`bad note ${name}`);
  return PC[m[1]!]! + (m[2] === "#" ? 1 : m[2] === "b" ? -1 : 0) + (Number(m[3]) + 1) * 12;
}

interface Chord {
  root: number; // 低音
  tones: number[]; // 中音区的三和弦
}
const chord = (root: string, ...tones: string[]): Chord => ({ root: midi(root), tones: tones.map(midi) });

const BARS = 16;
const STEPS_PER_BAR = 16;

/** 把 8 个和弦重复铺满 16 小节。 */
const progression = (eight: Chord[]): Chord[] => Array.from({ length: BARS }, (_, b) => eight[b % eight.length]!);

function bassLayer(chords: Chord[], pattern: { at: number; len: number; plus: number }[]): LayerDef {
  const events: NoteEv[] = [];
  chords.forEach((c, b) => {
    for (const p of pattern) events.push({ step: b * STEPS_PER_BAR + p.at, midi: c.root + p.plus, len: p.len });
  });
  return { id: "bass", voice: "bass", tier: 1, minHeat: 0, events };
}

function padLayer(chords: Chord[]): LayerDef {
  const events: NoteEv[] = [];
  chords.forEach((c, b) => {
    for (const t of c.tones) events.push({ step: b * STEPS_PER_BAR, midi: t, len: STEPS_PER_BAR, vel: 0.8 });
  });
  return { id: "pad", voice: "pad", tier: 1, minHeat: 0, events };
}

/** 鼓：四拍底鼓、二四拍军鼓、八分踩镲；奇数小节的第 10 步多一下底鼓。 */
function drumLayers(tier: 1 | 2, minHeat: number, opts: { snare: boolean; hat: number }): LayerDef[] {
  const kick: NoteEv[] = [];
  const snare: NoteEv[] = [];
  const hat: NoteEv[] = [];
  for (let b = 0; b < BARS; b++) {
    const o = b * STEPS_PER_BAR;
    kick.push({ step: o, midi: 0, len: 1 }, { step: o + 8, midi: 0, len: 1 });
    if (b % 2 === 1) kick.push({ step: o + 10, midi: 0, len: 1, vel: 0.8 });
    if (opts.snare) snare.push({ step: o + 4, midi: 0, len: 1 }, { step: o + 12, midi: 0, len: 1 });
    for (let s = 0; s < STEPS_PER_BAR; s += opts.hat) hat.push({ step: o + s, midi: 0, len: 1, vel: s % 4 === 0 ? 1 : 0.6 });
  }
  const out: LayerDef[] = [
    { id: "kick", voice: "kick", tier, minHeat, events: kick },
    { id: "hat", voice: "hat", tier, minHeat, events: hat },
  ];
  if (opts.snare) out.push({ id: "snare", voice: "snare", tier, minHeat, events: snare });
  return out;
}

/** 主旋律：每小节 8 个八分音符，按轮廓在和弦音上走；偶奇小节两种轮廓。 */
function leadLayer(chords: Chord[], tier: 1 | 3, minHeat: number, shapes: [number[], number[]]): LayerDef {
  const events: NoteEv[] = [];
  chords.forEach((c, b) => {
    const shape = shapes[b % 2]!;
    shape.forEach((idx, i) => {
      if (idx < 0) return; // 休止
      const octave = Math.floor(idx / c.tones.length);
      const tone = c.tones[idx % c.tones.length]! + 12 * octave + 12;
      events.push({ step: b * STEPS_PER_BAR + i * 2, midi: tone, len: 2 });
    });
  });
  return { id: "lead", voice: "lead", tier, minHeat, events };
}

// ── 白天：C 大调，110 BPM，轻快明亮。热度不影响白天，所有层都在。
const DAY = progression([
  chord("C2", "C4", "E4", "G4"), chord("G2", "B3", "D4", "G4"),
  chord("A2", "A3", "C4", "E4"), chord("E2", "G3", "B3", "E4"),
  chord("F2", "A3", "C4", "F4"), chord("C2", "G3", "C4", "E4"),
  chord("F2", "A3", "C4", "F4"), chord("G2", "B3", "D4", "G4"),
]);

// ── 夜里：A 小调，96 BPM，霓虹夜色。L1 底 / L2 鼓 / L3 主旋律。
const NIGHT = progression([
  chord("A1", "A3", "C4", "E4"), chord("F1", "A3", "C4", "F4"),
  chord("C2", "G3", "C4", "E4"), chord("G1", "G3", "B3", "D4"),
  chord("A1", "A3", "C4", "E4"), chord("E2", "G#3", "B3", "E4"),
  chord("F1", "A3", "C4", "F4"), chord("G1", "G3", "B3", "D4"),
]);

// ── 结算：F 大调，84 BPM，短小温和，只有底和柔和的琶音。
const SETTLE_BARS = 8;
const SETTLE = [
  chord("F2", "A3", "C4", "F4"), chord("C2", "G3", "C4", "E4"),
  chord("D2", "A3", "D4", "F4"), chord("Bb1", "Bb3", "D4", "F4"),
  chord("F2", "A3", "C4", "F4"), chord("C2", "G3", "C4", "E4"),
  chord("Bb1", "Bb3", "D4", "F4"), chord("C2", "G3", "C4", "E4"),
];

function settleLayers(): LayerDef[] {
  const bass: NoteEv[] = [];
  const pad: NoteEv[] = [];
  SETTLE.forEach((c, b) => {
    bass.push({ step: b * 16, midi: c.root, len: 8 }, { step: b * 16 + 8, midi: c.root + 7, len: 8 });
    c.tones.forEach((t, i) => pad.push({ step: b * 16 + i * 4, midi: t + 12, len: 4, vel: 0.7 }));
  });
  return [
    { id: "bass", voice: "bass", tier: 1, minHeat: 0, events: bass },
    { id: "arp", voice: "lead", tier: 1, minHeat: 0, events: pad },
  ];
}

// ── 章节开场：4 小节短乐句，C 大调上行琶音收在和弦上，不循环。
function chapterLayers(): LayerDef[] {
  const lead: NoteEv[] = [];
  const arp = ["C4", "E4", "G4", "C5", "E5", "G5", "C5", "G4"];
  arp.forEach((n, i) => lead.push({ step: i * 4, midi: midi(n), len: 4 }));
  ["C5", "E5", "G5", "C6"].forEach((n) => lead.push({ step: 32, midi: midi(n), len: 32 }));
  const bass: NoteEv[] = [
    { step: 0, midi: midi("C2"), len: 16 }, { step: 16, midi: midi("F2"), len: 16 },
    { step: 32, midi: midi("G2"), len: 16 }, { step: 48, midi: midi("C2"), len: 16 },
  ];
  return [
    { id: "lead", voice: "lead", tier: 1, minHeat: 0, events: lead },
    { id: "bass", voice: "bass", tier: 1, minHeat: 0, events: bass },
  ];
}

export const TRACKS: Record<TrackId, TrackDef> = {
  day: {
    id: "day", bpm: 110, steps: BARS * STEPS_PER_BAR, loop: true,
    layers: [
      bassLayer(DAY, [{ at: 0, len: 4, plus: 0 }, { at: 6, len: 2, plus: 0 }, { at: 8, len: 4, plus: 7 }, { at: 12, len: 4, plus: 0 }]),
      padLayer(DAY),
      ...drumLayers(1, 0, { snare: false, hat: 4 }),
      leadLayer(DAY, 1, 0, [[0, 2, 1, 2, 3, 2, 1, 2], [2, 3, 4, 3, 2, 1, 2, -1]]),
    ],
  },
  night: {
    id: "night", bpm: 96, steps: BARS * STEPS_PER_BAR, loop: true,
    layers: [
      bassLayer(NIGHT, [{ at: 0, len: 6, plus: 0 }, { at: 8, len: 4, plus: 0 }, { at: 12, len: 2, plus: 12 }]),
      padLayer(NIGHT),
      ...drumLayers(2, 0.35, { snare: true, hat: 2 }),
      leadLayer(NIGHT, 3, 0.7, [[2, -1, 3, 2, 1, -1, 0, 1], [3, 4, -1, 3, 2, 1, 2, -1]]),
    ],
  },
  settle: { id: "settle", bpm: 84, steps: SETTLE_BARS * 16, loop: true, layers: settleLayers() },
  chapter: { id: "chapter", bpm: 96, steps: 64, loop: false, layers: chapterLayers() },
};
