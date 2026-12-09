// @vitest-environment jsdom
import { beforeEach, describe, expect, it } from "vitest";
import type { Snapshot, SnapDriver, SnapOrder } from "../../../games/daijia/web/core/api/gen";
import { AudioEngine } from "../../../games/daijia/web/audio";
import type { VoiceLinesFile } from "../../../games/daijia/web/audio/lines";
import type { DialogItem } from "../../../games/daijia/web/hud/dialogQueue";
import { fakeCtxFactory } from "./audio-fake";

const doc: VoiceLinesFile = {
  lines: [
    { id: "stolen", speaker: "xiaozhou_urgent", mood: "x", placeholder: false, variants: [{ file: "stolen_1.mp3", text: "x" }] },
    { id: "hurt_zhou", speaker: "xiaozhou_urgent", mood: "x", placeholder: false, variants: [{ file: "hz.mp3", text: "x" }] },
    { id: "hurt_driver", speaker: "driver_a", mood: "x", placeholder: false, variants: [{ file: "hd.mp3", text: "x" }] },
    { id: "night_hot", speaker: "xiaozhou", mood: "x", placeholder: false, variants: [{ file: "hot.mp3", text: "x" }] },
    { id: "cash_warn", speaker: "xiaozhou", mood: "x", placeholder: true, variants: [{ file: "cw.mp3", text: "x" }] },
  ],
};

function make(opts: { json?: VoiceLinesFile; allowPlaceholder?: boolean } = {}) {
  const f = fakeCtxFactory();
  const engine = new AudioEngine({
    createContext: f.create,
    now: () => 0,
    loadVoiceJson: async () => opts.json ?? doc,
    loadVoiceBuffer: async (file) => ({ file }) as unknown as AudioBuffer,
    allowPlaceholderVoice: opts.allowPlaceholder ?? false,
    random: () => 0,
  });
  return { f, engine };
}

const item = (over: Partial<DialogItem>): DialogItem => ({
  id: "i", kind: "incident", text: "老板，有一件事要你处理一下。", primaryLabel: "ok", onPrimary: () => {}, ...over,
});

describe("AudioEngine 真人语音", () => {
  beforeEach(() => localStorage.clear());

  it("没解锁、没加载好时 say 返回 false", async () => {
    const { engine } = make();
    expect(engine.say("stolen")).toBe(false);
    engine.unlock();
    expect(engine.say("stolen")).toBe(false); // 台词表还没下完
    await engine.voicesReady();
    expect(engine.say("stolen")).toBe(true);
  });

  it("播放期间压低音乐，播完恢复", async () => {
    const { f, engine } = make();
    engine.unlock();
    await engine.voicesReady();
    engine.music("day");
    expect(engine.musicDuckLevel()).toBe(1);
    engine.say("stolen");
    expect(engine.musicDuckLevel()).toBe(0.5);
    f.ctxs[0]!.sources.at(-1)!.onended!();
    expect(engine.musicDuckLevel()).toBe(1);
  });

  it("接着播的两句：中间不恢复音乐，全部播完才恢复", async () => {
    const { f, engine } = make();
    engine.unlock();
    await engine.voicesReady();
    engine.music("day");
    engine.say("hurt_zhou", { then: "hurt_driver" });
    const sources = f.ctxs[0]!.sources;
    const first = sources.at(-1)!;
    first.onended!();
    expect(engine.musicDuckLevel()).toBe(0.5);
    sources.at(-1)!.onended!();
    expect(engine.musicDuckLevel()).toBe(1);
  });

  it("静音时不出声，但这句仍算被真人语音承担（不会再放拟声）", async () => {
    const { f, engine } = make();
    engine.unlock();
    await engine.voicesReady();
    engine.setSettings({ muted: true });
    const before = f.ctxs[0]!.sourceStarts;
    expect(engine.say("stolen")).toBe(true);
    expect(f.ctxs[0]!.sourceStarts).toBe(before);
    engine.dialogVoice(item({ kind: "stolen" }));
    expect(f.ctxs[0]!.oscStarts).toBe(0);
  });

  it("对话框配音：有真人语音就只放真人语音，不放拟声", async () => {
    const { f, engine } = make();
    engine.unlock();
    await engine.voicesReady();
    engine.dialogVoice(item({ kind: "stolen" }));
    expect(f.ctxs[0]!.sourceStarts).toBe(1);
    expect(f.ctxs[0]!.oscStarts).toBe(0);
  });

  it("对话框配音：真人语音不可用时回落到拟声", async () => {
    const { f, engine } = make({ json: { lines: [] } });
    engine.unlock();
    await engine.voicesReady();
    engine.dialogVoice(item({ kind: "stolen" }));
    expect(f.ctxs[0]!.sourceStarts).toBe(0);
    expect(f.ctxs[0]!.oscStarts).toBeGreaterThan(0);
  });

  it("占位语音默认挡住：回落到拟声；允许时才放", async () => {
    const off = make({ allowPlaceholder: false });
    off.engine.unlock();
    await off.engine.voicesReady();
    off.engine.dialogVoice(item({ kind: "cashWarning" }));
    expect(off.f.ctxs[0]!.sourceStarts).toBe(0);
    expect(off.f.ctxs[0]!.oscStarts).toBeGreaterThan(0);

    const on = make({ allowPlaceholder: true });
    on.engine.unlock();
    await on.engine.voicesReady();
    on.engine.dialogVoice(item({ kind: "cashWarning" }));
    expect(on.f.ctxs[0]!.sourceStarts).toBe(1);
  });

  it("受伤拍板：小周一句接司机一句，不放拟声", async () => {
    const { f, engine } = make();
    engine.unlock();
    await engine.voicesReady();
    engine.dialogVoice(item({ kind: "decision", decKind: "hurt", driverId: 2 }));
    const sources = f.ctxs[0]!.sources;
    expect(sources.length).toBe(1);
    sources[0]!.onended!();
    expect(sources.length).toBe(2);
    expect(f.ctxs[0]!.oscStarts).toBe(0);
  });

  it("正有真人语音在说话时，普通对话框不再叠拟声", async () => {
    const { f, engine } = make();
    engine.unlock();
    await engine.voicesReady();
    engine.say("stolen");
    const osc = f.ctxs[0]!.oscStarts;
    engine.dialogVoice(item({ kind: "morningCard" }));
    expect(f.ctxs[0]!.oscStarts).toBe(osc);
    f.ctxs[0]!.sources.at(-1)!.onended!();
    engine.dialogVoice(item({ kind: "morningCard", id: "j" }));
    expect(f.ctxs[0]!.oscStarts).toBeGreaterThan(osc);
  });

  it("普通对话框：放拟声，不放真人语音", async () => {
    const { f, engine } = make();
    engine.unlock();
    await engine.voicesReady();
    engine.dialogVoice(item({ kind: "morningCard" }));
    expect(f.ctxs[0]!.sourceStarts).toBe(0);
    expect(f.ctxs[0]!.oscStarts).toBeGreaterThan(0);
  });
});

const driver = (id: number, state: string): SnapDriver => ({
  id, name: "d", state, path: [], seg: 0, frac: 0, fat: 0, earn: 0, trips: 0, restUntil: 0, awayUntil: 0, order: null,
});
const order = (id: number): SnapOrder => ({
  id, kind: "std", vEnt: 0, vName: "x", vUp: true, vZone: "bar", destName: "y", destEnt: 0,
  km: 3, fare: 60, pat: 10, t0: 0, state: "driving", d: null, car: 0,
});
const busy = (tick: number): Snapshot =>
  ({
    t: 1200, tick, dueEnd: false, ended: false, cash: 1000, rating: 4.7, done: 0, lost: 0,
    weather: "晴", season: "spring", wx: "clear", date: "江城二年 五月十六日（四月十四）周一", dark: 1, car: 0, temp: [20, 26] as [number, number], holiday: null,
    orders: [order(1), order(2)], drivers: [driver(1, "driving"), driver(2, "driving")],
    dec: null, closed: [], congestion: [], closeUntil: 0, boostUntil: null, compete: 0,
  }) as unknown as Snapshot;

describe("night_hot：热度第一次 ≥ 0.85 说一句，每晚一次", () => {
  beforeEach(() => localStorage.clear());

  it("只说一次；resetNight 之后下一晚可以再说", async () => {
    const { f, engine } = make();
    engine.unlock();
    await engine.voicesReady();
    engine.handleSnapshot(null, busy(1));
    expect(f.ctxs[0]!.sourceStarts).toBe(1);
    engine.handleSnapshot(busy(1), busy(2));
    engine.handleSnapshot(busy(2), busy(3));
    expect(f.ctxs[0]!.sourceStarts).toBe(1);
    engine.resetNight();
    engine.handleSnapshot(null, busy(1));
    expect(f.ctxs[0]!.sourceStarts).toBe(2);
  });
});
