import type { Bus } from "./bus";
import { noiseBuffer, playNoise } from "./synth";

interface Profile {
  gain: number;
  highpass: number;
  lowpass: number;
}

const PROFILES: Record<string, Profile> = {
  rain: { gain: 0.07, highpass: 600, lowpass: 1800 },
  storm: { gain: 0.14, highpass: 300, lowpass: 2400 },
  snow: { gain: 0.02, highpass: 2000, lowpass: 6000 },
};

/** 天气环境声：一条循环噪声，按天气换滤波和音量；暴雨再加随机雷声。 */
export class Ambience {
  private src: AudioBufferSourceNode | null = null;
  private gain: GainNode | null = null;
  private hp: BiquadFilterNode | null = null;
  private lp: BiquadFilterNode | null = null;
  private thunderTimer: ReturnType<typeof setTimeout> | null = null;

  constructor(private bus: Bus) {}

  setWeather(wx: string | null): void {
    const p = wx ? PROFILES[wx] : undefined;
    this.stopThunder();
    if (!p) {
      this.gain?.gain.setTargetAtTime(0, this.bus.ctx.currentTime, 0.7);
      return;
    }
    this.ensureLoop();
    const t = this.bus.ctx.currentTime;
    this.hp!.frequency.setValueAtTime(p.highpass, t);
    this.lp!.frequency.setValueAtTime(p.lowpass, t);
    this.gain!.gain.setTargetAtTime(p.gain, t, 0.7);
    if (wx === "storm") this.scheduleThunder();
  }

  dispose(): void {
    this.stopThunder();
    try {
      this.src?.stop();
    } catch {
      /* 已经停了 */
    }
    this.src = null;
  }

  private ensureLoop(): void {
    if (this.src) return;
    const ctx = this.bus.ctx;
    const src = ctx.createBufferSource();
    src.buffer = noiseBuffer(ctx);
    src.loop = true;
    const hp = ctx.createBiquadFilter();
    hp.type = "highpass";
    const lp = ctx.createBiquadFilter();
    lp.type = "lowpass";
    const g = ctx.createGain();
    g.gain.value = 0;
    src.connect(hp);
    hp.connect(lp);
    lp.connect(g);
    g.connect(this.bus.sfx);
    src.start();
    this.src = src;
    this.hp = hp;
    this.lp = lp;
    this.gain = g;
  }

  private scheduleThunder(): void {
    const wait = 12_000 + Math.random() * 13_000;
    this.thunderTimer = setTimeout(() => {
      playNoise(this.bus.ctx, this.bus.sfx, this.bus.ctx.currentTime, 1.5, { gain: 0.3, lowpass: 220 });
      this.scheduleThunder();
    }, wait);
  }

  private stopThunder(): void {
    if (this.thunderTimer) clearTimeout(this.thunderTimer);
    this.thunderTimer = null;
  }
}
