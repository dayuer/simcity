import type { Snapshot } from "../core/api/gen";
import { Ambience } from "../../../../platform/web/src/audio/ambience";
import { playBabble, type Speaker } from "./babble";
import { planDialogVoice } from "./dialogVoice";
import type { DialogItem } from "../hud/dialogQueue";
import { VoiceLines, type VoiceLinesFile } from "./lines";
import { createBus, type Bus } from "../../../../platform/web/src/audio/bus";
import { heatOf } from "./heat";
import { MusicPlayer } from "./music";
import { diffSnapshots } from "./nightEvents";
import { loadSettings, saveSettings, type AudioSettings } from "../../../../platform/web/src/audio/settings";
import { DEFAULT_GAPS, SFX, Throttle } from "./sfx";
import type { TrackId } from "./tracks";
import type { SfxId, SfxOpts } from "./types";

export interface EngineDeps {
  createContext?: () => AudioContext;
  now?: () => number;
  /** 下载台词表（测试里换成假的）。 */
  loadVoiceJson?: () => Promise<VoiceLinesFile>;
  /** 下载并解码一个语音文件（测试里换成假的）。 */
  loadVoiceBuffer?: (file: string) => Promise<AudioBuffer>;
  /** 是否放占位语音。默认只在开发服务器里放，或网址带 ?voice=placeholder。 */
  allowPlaceholderVoice?: boolean;
  /** 随机取版用。 */
  random?: () => number;
}

const VOICE_BASE = "/audio/";

async function defaultLoadVoiceJson(): Promise<VoiceLinesFile> {
  const r = await fetch(`${VOICE_BASE}voice-lines.json`);
  if (!r.ok) throw new Error(`voice-lines.json ${r.status}`);
  return (await r.json()) as VoiceLinesFile;
}

async function defaultLoadVoiceBuffer(ctx: AudioContext, file: string): Promise<AudioBuffer> {
  const r = await fetch(`${VOICE_BASE}voice/${file}`);
  if (!r.ok) throw new Error(`${file} ${r.status}`);
  return ctx.decodeAudioData(await r.arrayBuffer());
}

/**
 * 占位语音（Apple 系统语音生成）的许可不适合上线，所以正式环境默认不放，
 * 只在开发服务器里放，或者网址带 ?voice=placeholder 时放（本地验证用）。
 */
function defaultAllowPlaceholder(): boolean {
  const dev = (import.meta as unknown as { env?: { DEV?: boolean } }).env?.DEV === true;
  const param = typeof location !== "undefined" && new URLSearchParams(location.search).get("voice") === "placeholder";
  return dev || param;
}

function defaultContext(): AudioContext {
  const w = window as unknown as { AudioContext?: typeof AudioContext; webkitAudioContext?: typeof AudioContext };
  const Ctor = w.AudioContext ?? w.webkitAudioContext;
  if (!Ctor) throw new Error("Web Audio not supported");
  return new Ctor();
}

const SETTLE_ROW_GAP_MS = 110;
/** 夜里按快照更新音乐热度的最短间隔（真实毫秒）。 */
const HEAT_INTERVAL_MS = 1000;

export class AudioEngine {
  settings: AudioSettings = loadSettings();
  private bus: Bus | null = null;
  private ambience: Ambience | null = null;
  private player: MusicPlayer | null = null;
  private wantedTrack: TrackId | null = null;
  private heat = 0;
  private skipping = false;
  private lastHeatAt = Number.NEGATIVE_INFINITY;
  private unsupported = false;
  private throttle = new Throttle(DEFAULT_GAPS);
  private lastTick = -1;
  private settleTimers: ReturnType<typeof setTimeout>[] = [];
  private createContext: () => AudioContext;
  private now: () => number;
  private deps: EngineDeps;
  private voices: VoiceLines | null = null;
  private voiceLoading: Promise<void> = Promise.resolve();
  /** 正在播的真人语音句数；大于 0 时音乐压低。 */
  private voiceActive = 0;
  private hotSaid = false;

  constructor(deps: EngineDeps = {}) {
    this.deps = deps;
    this.createContext = deps.createContext ?? defaultContext;
    this.now = deps.now ?? (() => performance.now());
  }

  get unlocked(): boolean {
    return this.bus !== null;
  }

  /** 要在玩家第一次点击里调用（iOS 要求）。重复调用无副作用；不支持时降级成空实现。 */
  unlock(): void {
    if (this.bus || this.unsupported) return;
    try {
      const ctx = this.createContext();
      void ctx.resume();
      this.bus = createBus(ctx, this.settings);
      this.ambience = new Ambience(this.bus);
      this.player = new MusicPlayer(this.bus);
      const ctxForVoice = ctx;
      this.voices = new VoiceLines({
        ctx: ctxForVoice,
        dest: this.bus.voice,
        loadJson: this.deps.loadVoiceJson ?? defaultLoadVoiceJson,
        loadBuffer: this.deps.loadVoiceBuffer ?? ((f) => defaultLoadVoiceBuffer(ctxForVoice, f)),
        rng: this.deps.random,
        allowPlaceholder: this.deps.allowPlaceholderVoice ?? defaultAllowPlaceholder(),
        onStart: () => {
          this.voiceActive += 1;
          this.player?.duck(true);
        },
        onEnd: () => {
          this.voiceActive = Math.max(0, this.voiceActive - 1);
          if (this.voiceActive === 0) this.player?.duck(false);
        },
      });
      this.voiceLoading = this.voices.load();
      this.player.setHeat(this.heat);
      this.player.setSkipping(this.skipping);
      if (this.wantedTrack) this.player.play(this.wantedTrack);
    } catch {
      this.unsupported = true;
    }
  }

  play(id: SfxId, opts: SfxOpts = {}): void {
    const bus = this.bus;
    if (!bus || this.settings.muted) return;
    if (!this.throttle.ok(id, this.now())) return;
    SFX[id](bus.ctx, bus.sfx, bus.ctx.currentTime, opts);
  }

  /** 试听页用：不节流，但仍要先解锁。 */
  preview(id: SfxId, opts: SfxOpts = {}): void {
    const bus = this.bus;
    if (!bus) return;
    SFX[id](bus.ctx, bus.sfx, bus.ctx.currentTime, opts);
  }

  setWeather(wx: string | null): void {
    this.ambience?.setWeather(this.settings.muted ? null : wx);
  }

  /** 新的一晚开始：忘掉上一晚的 tick，停掉环境声。 */
  resetNight(): void {
    this.lastTick = -1;
    this.lastHeatAt = Number.NEGATIVE_INFINITY;
    this.hotSaid = false;
    this.setHeat(0);
    this.setSkipping(false);
    this.ambience?.setWeather(null);
  }

  /** 夜里每个 tick 调一次。同一个 tick 重复调用只处理一次（调速度会重发当前帧）。 */
  handleSnapshot(prev: Snapshot | null, cur: Snapshot): void {
    if (cur.tick === this.lastTick) return;
    this.lastTick = cur.tick;
    for (const e of diffSnapshots(prev, cur)) {
      if (e.type === "weather") this.setWeather(e.wx);
      else this.play(e.id, e.level === undefined ? {} : { level: e.level });
    }
    const t = this.now();
    if (t - this.lastHeatAt >= HEAT_INTERVAL_MS) {
      this.lastHeatAt = t;
      const h = heatOf(cur);
      this.setHeat(h);
      if (!this.hotSaid && h >= 0.85) {
        this.hotSaid = true;
        this.say("night_hot");
      }
    }
  }

  /** 台词表和语音文件下载完（测试用）。 */
  voicesReady(): Promise<void> {
    return this.voiceLoading;
  }

  /**
   * 放一句真人语音（随机取版）。返回 true 表示这句由真人语音承担，不用再放拟声：
   * 静音时也返回 true（这句本来会放，只是被静音了）。没解锁、没加载好、被占位门禁挡住
   * 或文件下载失败时返回 false，调用方回落到拟声。
   * `then`：这句播完接着播另一句。播放期间音乐压低，播完恢复。
   */
  say(id: string, opts: { then?: string } = {}): boolean {
    const v = this.voices;
    if (!v) return false;
    if (this.settings.muted) return v.has(id);
    return v.play(id, opts);
  }

  /** 角色拟声：一小段叽里咕噜（每个对话框只放一次）。 */
  babble(speaker: Speaker, text: string): void {
    const bus = this.bus;
    if (!bus || this.settings.muted) return;
    playBabble(bus.ctx, bus.voice, bus.ctx.currentTime, speaker, text);
  }

  /** 一个对话框成为屏幕上正在显示的那个时调用：有真人语音放真人语音，否则放拟声。 */
  dialogVoice(item: DialogItem): void {
    const plan = planDialogVoice(item);
    if (plan.line && this.say(plan.line, plan.then ? { then: plan.then } : {})) return;
    // 正有真人语音在说话时不再叠拟声（比如章节开场白和开业对话框同时出现）
    if (this.voiceActive > 0) return;
    this.babble(plan.speaker, item.text);
  }

  /** 放一首循环曲子。解锁前先记住，解锁后自动开始；同一首重复调用无操作。 */
  music(id: TrackId): void {
    this.wantedTrack = id;
    this.player?.play(id);
  }

  /** 夜里派单热度 0..1，决定鼓和主旋律是否进来。 */
  setHeat(h: number): void {
    this.heat = h;
    this.player?.setHeat(h);
  }

  /** 一键跑完时主旋律强制关。 */
  setSkipping(on: boolean): void {
    this.skipping = on;
    this.player?.setSkipping(on);
  }

  /** 不循环的短乐句（章节开场），播放期间压低当前曲子。 */
  stinger(id: TrackId): void {
    this.player?.stinger(id);
  }

  /** 压低音乐约 6dB（语音播放时用）。 */
  duckMusic(on: boolean): void {
    this.player?.duck(on);
  }

  /** 停掉音乐（淡出），并忘掉想放的曲子。 */
  stopMusic(): void {
    this.wantedTrack = null;
    this.player?.stop();
  }

  currentTrack(): TrackId | null {
    return this.player?.current() ?? null;
  }

  /** 当前曲子某一层的增益（测试和试听页用）。 */
  musicLayer(layerId: string): number | undefined {
    return this.player?.layerLevel(layerId);
  }

  musicDuckLevel(): number | undefined {
    return this.player?.duckLevel();
  }

  /** 结算：每行一声"嗒"，接计数声，最后落定。 */
  playSettle(rows: number): void {
    for (const t of this.settleTimers) clearTimeout(t);
    this.settleTimers = [];
    const at = (ms: number, id: SfxId) => this.settleTimers.push(setTimeout(() => this.play(id), ms));
    for (let i = 0; i < rows; i++) at(i * SETTLE_ROW_GAP_MS, "settleLine");
    const rollAt = rows * SETTLE_ROW_GAP_MS + 80;
    at(rollAt, "settleRoll");
    at(rollAt + 700, "settleLand");
  }

  setSettings(patch: Partial<AudioSettings>): void {
    this.settings = { ...this.settings, ...patch };
    saveSettings(this.settings);
    this.bus?.applySettings(this.settings);
    if (this.settings.muted) this.ambience?.setWeather(null);
  }

  suspend(): void {
    void this.bus?.ctx.suspend();
  }

  resume(): void {
    void this.bus?.ctx.resume();
  }
}

export const audio = new AudioEngine();
