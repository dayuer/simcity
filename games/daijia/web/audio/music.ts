import type { Bus } from "../../../../platform/web/src/audio/bus";
import { TRACKS, type LayerDef, type NoteEv, type TrackDef, type TrackId } from "./tracks";
import { playVoice } from "../../../../platform/web/src/audio/voices";

const TICK_MS = 30;
/** 每次最多往前排多少秒的音符。 */
const LOOKAHEAD = 0.15;
/** 落后超过这么久就不补播了（标签页被冻住后切回来）。 */
const MAX_BEHIND = 0.5;
/** 层和场景淡入淡出的时间常数（秒）：约 3 倍常数 ≈ 1.5 秒走完。 */
const FADE_TC = 0.5;
/** 淡出之后多久清掉旧场景（毫秒）。 */
const FADE_MS = 2000;
/** 关的阈值比开的低多少，避免热度在阈值附近抖动时层来回开关。 */
const HYSTERESIS = 0.05;
/** 压低约 6dB。 */
const DUCK_LEVEL = 0.5;

interface Scene {
  def: TrackDef;
  /** 场景总输出：交叉淡化就是在它上面做。 */
  out: GainNode;
  layerGain: Map<string, GainNode>;
  byStep: Map<number, { layer: LayerDef; ev: NoteEv }[]>;
  /** 每层按热度算出的"开 / 关"（滞回要记住上一次）。 */
  heatOn: Map<string, boolean>;
  /** 每层上一次下发给增益节点的开 / 关（没变就不重复下发）。 */
  applied: Map<string, boolean>;
  step: number;
  nextTime: number;
  stepDur: number;
  timer: ReturnType<typeof setInterval> | null;
  fading: boolean;
}

/**
 * 程序化音乐播放器。所有层的音符一直在调度（层与层永远对得齐），
 * 各层靠自己的增益淡入淡出；换曲时交叉淡化；可整体压低（给语音和短乐句让路）。
 */
export class MusicPlayer {
  private scene: Scene | null = null;
  private leaving: Scene[] = [];
  private heat = 0;
  private skipping = false;
  private manualDuck = false;
  private stingerDuck = false;
  private stingerScene: Scene | null = null;
  private stingerTimer: ReturnType<typeof setTimeout> | null = null;
  /** 场景输出先过它再进 bus.music，duck 就压它。 */
  private duckNode: GainNode;

  constructor(private bus: Bus) {
    this.duckNode = bus.ctx.createGain();
    this.duckNode.connect(bus.music);
  }

  current(): TrackId | null {
    return this.scene ? this.scene.def.id : null;
  }

  /** 当前场景走到第几步（测试用）。 */
  step(): number {
    return this.scene ? this.scene.step : -1;
  }

  /** 当前场景某一层的增益（0 或 1，测试用）。 */
  layerLevel(layerId: string): number | undefined {
    return this.scene?.layerGain.get(layerId)?.gain.value;
  }

  /** 某个场景的总输出增益；已被清掉的返回 undefined（测试用）。 */
  sceneLevel(id: TrackId): number | undefined {
    const all = [this.scene, ...this.leaving].filter((s): s is Scene => s !== null);
    return all.find((s) => s.def.id === id)?.out.gain.value;
  }

  duckLevel(): number {
    return this.duckNode.gain.value;
  }

  /** 放一首循环曲子。同一首重复调用无操作；换曲时 1.5 秒左右交叉淡化。 */
  play(id: TrackId): void {
    if (this.scene && this.scene.def.id === id && !this.scene.fading) return;
    const now = this.bus.ctx.currentTime;
    const old = this.scene;
    if (old) this.fadeOut(old);
    const fresh = this.createScene(TRACKS[id], this.duckNode, old ? 0 : 1);
    if (old) fresh.out.gain.setTargetAtTime(1, now, FADE_TC);
    this.scene = fresh;
    this.start(fresh);
  }

  stop(): void {
    if (this.scene) this.fadeOut(this.scene);
    this.scene = null;
  }

  /** 热度 0..1：夜里按它让鼓和主旋律淡入淡出。 */
  setHeat(h: number): void {
    this.heat = Math.min(1, Math.max(0, h));
    if (this.scene) this.applyLayers(this.scene, false);
  }

  /** 一键跑完时第 3 层（主旋律）强制关。 */
  setSkipping(on: boolean): void {
    this.skipping = on;
    if (this.scene) this.applyLayers(this.scene, false);
  }

  /** 手动压低 / 恢复（语音播放时用）。 */
  duck(on: boolean): void {
    this.manualDuck = on;
    this.applyDuck();
  }

  /** 不循环的短乐句。播放期间压低当前曲子，结束后恢复。 */
  stinger(id: TrackId): void {
    const def = TRACKS[id];
    this.endStinger();
    // 短乐句不经过 duckNode，不然会被自己压低
    const s = this.createScene(def, this.bus.music, 1);
    this.stingerScene = s;
    this.stingerDuck = true;
    this.applyDuck();
    this.start(s);
    const ms = (def.steps * s.stepDur + 0.3) * 1000;
    this.stingerTimer = setTimeout(() => this.endStinger(), ms);
  }

  // ── 内部 ──

  private applyDuck(): void {
    const level = this.manualDuck || this.stingerDuck ? DUCK_LEVEL : 1;
    this.duckNode.gain.setTargetAtTime(level, this.bus.ctx.currentTime, 0.1);
  }

  private endStinger(): void {
    if (this.stingerTimer) clearTimeout(this.stingerTimer);
    this.stingerTimer = null;
    if (this.stingerScene) this.dispose(this.stingerScene);
    this.stingerScene = null;
    if (this.stingerDuck) {
      this.stingerDuck = false;
      this.applyDuck();
    }
  }

  private createScene(def: TrackDef, dest: AudioNode, startLevel: 0 | 1): Scene {
    const ctx = this.bus.ctx;
    const out = ctx.createGain();
    out.gain.value = startLevel;
    out.connect(dest);
    const layerGain = new Map<string, GainNode>();
    const byStep = new Map<number, { layer: LayerDef; ev: NoteEv }[]>();
    for (const layer of def.layers) {
      const g = ctx.createGain();
      g.gain.value = 0;
      g.connect(out);
      layerGain.set(layer.id, g);
      for (const ev of layer.events) {
        const list = byStep.get(ev.step) ?? [];
        list.push({ layer, ev });
        byStep.set(ev.step, list);
      }
    }
    const scene: Scene = {
      def, out, layerGain, byStep,
      heatOn: new Map(),
      applied: new Map(),
      step: 0,
      nextTime: ctx.currentTime + 0.05,
      stepDur: 60 / def.bpm / 4,
      timer: null,
      fading: false,
    };
    this.applyLayers(scene, true);
    return scene;
  }

  private start(scene: Scene): void {
    scene.timer = setInterval(() => this.tick(scene), TICK_MS);
  }

  private tick(scene: Scene): void {
    const ctx = this.bus.ctx;
    const now = ctx.currentTime;
    if (scene.nextTime < now - MAX_BEHIND) scene.nextTime = now + 0.05;
    while (scene.nextTime < now + LOOKAHEAD) {
      const events = scene.byStep.get(scene.step);
      if (events) {
        for (const { layer, ev } of events) {
          playVoice(ctx, scene.layerGain.get(layer.id)!, layer.voice, scene.nextTime, ev.midi, ev.len * scene.stepDur, ev.vel ?? 1);
        }
      }
      scene.nextTime += scene.stepDur;
      scene.step += 1;
      if (scene.step >= scene.def.steps) {
        if (!scene.def.loop) {
          if (scene.timer) clearInterval(scene.timer);
          scene.timer = null;
          return;
        }
        scene.step = 0;
      }
    }
  }

  /** 按热度和"跑完"状态决定每层开或关。immediate=true 直接到位，否则淡变。 */
  private applyLayers(scene: Scene, immediate: boolean): void {
    const now = this.bus.ctx.currentTime;
    for (const layer of scene.def.layers) {
      const was = scene.heatOn.get(layer.id) ?? false;
      let heatOn: boolean;
      if (layer.minHeat <= 0) heatOn = true;
      else heatOn = was ? this.heat >= layer.minHeat - HYSTERESIS : this.heat >= layer.minHeat;
      scene.heatOn.set(layer.id, heatOn);
      const on = heatOn && !(this.skipping && layer.tier === 3);
      if (!immediate && scene.applied.get(layer.id) === on) continue;
      scene.applied.set(layer.id, on);
      const g = scene.layerGain.get(layer.id)!.gain;
      if (immediate) g.value = on ? 1 : 0;
      else g.setTargetAtTime(on ? 1 : 0, now, FADE_TC);
    }
  }

  private fadeOut(scene: Scene): void {
    scene.fading = true;
    scene.out.gain.setTargetAtTime(0, this.bus.ctx.currentTime, FADE_TC);
    this.leaving.push(scene);
    setTimeout(() => {
      this.dispose(scene);
      this.leaving = this.leaving.filter((s) => s !== scene);
    }, FADE_MS);
  }

  private dispose(scene: Scene): void {
    if (scene.timer) clearInterval(scene.timer);
    scene.timer = null;
    scene.out.disconnect();
  }
}
