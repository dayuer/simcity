export interface VoiceVariant {
  file: string;
  text: string;
}

export interface VoiceLine {
  id: string;
  speaker: string;
  mood: string;
  variants: VoiceVariant[];
  tts?: { rate?: number };
  /** true = 占位语音（Apple 系统语音生成），上线前必须换掉。 */
  placeholder?: boolean;
}

export interface VoiceLinesFile {
  lines: VoiceLine[];
}

export interface VoiceDeps {
  ctx: AudioContext;
  /** 语音总线（`bus.voice`）。 */
  dest: AudioNode;
  loadJson: () => Promise<VoiceLinesFile>;
  loadBuffer: (file: string) => Promise<AudioBuffer>;
  /** 随机取版用，测试里换成固定值。 */
  rng?: () => number;
  /** 是否放占位语音。正式环境默认不放，免得把 Apple 系统语音发出去。 */
  allowPlaceholder: boolean;
  /** 一句真人语音开始 / 结束（用来压低音乐）。 */
  onStart?: () => void;
  onEnd?: () => void;
}

/**
 * 真人语音：台词表 + 预解码的 mp3。
 * 没加载好、被占位门禁挡住、文件下载失败的句子都算"不可用"，`play` 返回 false，
 * 调用方回落到拟声。
 */
export class VoiceLines {
  private lines = new Map<string, VoiceLine>();
  private buffers = new Map<string, AudioBuffer>();

  constructor(private deps: VoiceDeps) {}

  /** 下载台词表，再把所有（允许放的）版本的 mp3 预解码。失败只降级，不抛错。 */
  async load(): Promise<void> {
    let doc: VoiceLinesFile;
    try {
      doc = await this.deps.loadJson();
    } catch {
      return;
    }
    const jobs: Promise<void>[] = [];
    for (const line of doc.lines) {
      if (line.placeholder && !this.deps.allowPlaceholder) continue;
      this.lines.set(line.id, line);
      for (const v of line.variants) {
        jobs.push(
          this.deps
            .loadBuffer(v.file)
            .then((buf) => {
              this.buffers.set(v.file, buf);
            })
            .catch(() => {
              /* 这个版本不可用 */
            }),
        );
      }
    }
    await Promise.all(jobs);
  }

  private ready(id: string): VoiceVariant[] {
    const line = this.lines.get(id);
    if (!line) return [];
    return line.variants.filter((v) => this.buffers.has(v.file));
  }

  /** 这句现在能不能放（台词存在、允许放、至少一个版本已解码）。 */
  has(id: string): boolean {
    return this.ready(id).length > 0;
  }

  /**
   * 随机取一个版本播放。返回 true 表示这句由真人语音承担（调用方不要再放拟声）。
   * `then`：这句播完接着播另一句（受伤事件：小周一句，司机一句）。
   */
  play(id: string, opts: { then?: string } = {}): boolean {
    const ready = this.ready(id);
    if (ready.length === 0) return false;
    const rng = this.deps.rng ?? Math.random;
    const variant = ready[Math.min(ready.length - 1, Math.floor(rng() * ready.length))]!;
    const { ctx, dest } = this.deps;
    const src = ctx.createBufferSource();
    src.buffer = this.buffers.get(variant.file)!;
    src.connect(dest);
    this.deps.onStart?.();
    src.onended = () => {
      // 先起下一句再通知结束：两句之间音乐不会闪一下恢复
      if (opts.then) this.play(opts.then);
      this.deps.onEnd?.();
    };
    src.start();
    return true;
  }
}
