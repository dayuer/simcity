export interface ToneStep {
  freq: number;
  /** 滑音目标频率。 */
  to?: number;
  dur: number;
  /** 相对起始时间的偏移（秒）。 */
  at?: number;
  type?: OscillatorType;
  gain?: number;
}

/** 一个带包络的音：5ms 起音，指数衰减到听不见。 */
export function playTone(ctx: AudioContext, dest: AudioNode, t0: number, s: ToneStep): void {
  const start = t0 + (s.at ?? 0);
  const peak = s.gain ?? 0.2;
  const osc = ctx.createOscillator();
  const g = ctx.createGain();
  osc.type = s.type ?? "square";
  osc.frequency.setValueAtTime(s.freq, start);
  if (s.to !== undefined) osc.frequency.exponentialRampToValueAtTime(s.to, start + s.dur);
  g.gain.setValueAtTime(0.0001, start);
  g.gain.linearRampToValueAtTime(peak, start + 0.005);
  g.gain.exponentialRampToValueAtTime(0.0001, start + s.dur);
  osc.connect(g);
  g.connect(dest);
  osc.start(start);
  osc.stop(start + s.dur + 0.02);
}

const noiseCache = new WeakMap<object, AudioBuffer>();

/** 2 秒白噪声缓冲，每个 AudioContext 只生成一次。 */
export function noiseBuffer(ctx: AudioContext): AudioBuffer {
  let buf = noiseCache.get(ctx);
  if (!buf) {
    const len = Math.floor(ctx.sampleRate * 2);
    buf = ctx.createBuffer(1, len, ctx.sampleRate);
    const data = buf.getChannelData(0);
    for (let i = 0; i < len; i++) data[i] = Math.random() * 2 - 1;
    noiseCache.set(ctx, buf);
  }
  return buf;
}

export interface NoiseOpts {
  gain?: number;
  /** 低于这个频率的滤掉。 */
  highpass?: number;
  /** 高于这个频率的滤掉。 */
  lowpass?: number;
  at?: number;
}

/** 一小段带包络的噪声（咔、嚓、雷）。 */
export function playNoise(ctx: AudioContext, dest: AudioNode, t0: number, dur: number, o: NoiseOpts = {}): void {
  const start = t0 + (o.at ?? 0);
  const src = ctx.createBufferSource();
  src.buffer = noiseBuffer(ctx);
  let tail: AudioNode = src;
  if (o.highpass) {
    const f = ctx.createBiquadFilter();
    f.type = "highpass";
    f.frequency.value = o.highpass;
    tail.connect(f);
    tail = f;
  }
  if (o.lowpass) {
    const f = ctx.createBiquadFilter();
    f.type = "lowpass";
    f.frequency.value = o.lowpass;
    tail.connect(f);
    tail = f;
  }
  const g = ctx.createGain();
  g.gain.setValueAtTime(o.gain ?? 0.2, start);
  g.gain.exponentialRampToValueAtTime(0.0001, start + dur);
  tail.connect(g);
  g.connect(dest);
  src.start(start);
  src.stop(start + dur + 0.02);
}
