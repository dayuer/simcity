// @vitest-environment jsdom
import { beforeEach, describe, expect, it } from "vitest";
import { createBus } from "../../../platform/web/src/audio/bus";
import { SFX, Throttle } from "../../../games/daijia/web/audio/sfx";
import { DEFAULT_SETTINGS } from "../../../platform/web/src/audio/settings";
import type { SfxId } from "../../../games/daijia/web/audio/types";
import { FakeAudioContext } from "./audio-fake";

const ALL: SfxId[] = [
  "orderNew", "orderNewVip", "orderNewLong", "orderDone", "orderLost", "decision", "decisionTick",
  "alarm", "warn", "callZone", "dueEnd", "uiTap", "purchase", "deny", "stolen", "cashWarn",
  "settleLine", "settleRoll", "settleLand", "fanfare", "record",
];

describe("bus", () => {
  it("静音时 master 为 0，音量落到各条总线", () => {
    const ctx = new FakeAudioContext() as unknown as AudioContext;
    const bus = createBus(ctx, { muted: true, music: 0.1, sfx: 0.2, voice: 0.3 });
    expect(bus.master.gain.value).toBe(0);
    expect(bus.music.gain.value).toBe(0.1);
    expect(bus.sfx.gain.value).toBe(0.2);
    expect(bus.voice.gain.value).toBe(0.3);
    bus.applySettings({ ...DEFAULT_SETTINGS, muted: false });
    expect(bus.master.gain.value).toBe(1);
  });
});

describe("sfx 配方", () => {
  it.each(ALL)("%s 至少启动一个声源", (id) => {
    const fake = new FakeAudioContext();
    const ctx = fake as unknown as AudioContext;
    const bus = createBus(ctx, DEFAULT_SETTINGS);
    SFX[id](ctx, bus.sfx, 0, {});
    expect(fake.oscStarts + fake.sourceStarts).toBeGreaterThan(0);
  });
});

describe("Throttle", () => {
  it("窗口内只放行第一声，窗口外再放行", () => {
    const t = new Throttle({ orderNew: 1000, orderDone: 300 });
    expect(t.ok("orderNew", 0)).toBe(true);
    expect(t.ok("orderNew", 900)).toBe(false);
    expect(t.ok("orderNew", 1000)).toBe(true);
    expect(t.ok("orderDone", 1000)).toBe(true);
    expect(t.ok("orderDone", 1100)).toBe(false);
  });

  it("没配窗口的音效每次都放行", () => {
    const t = new Throttle({});
    expect(t.ok("alarm", 0)).toBe(true);
    expect(t.ok("alarm", 0)).toBe(true);
  });
});

import { Ambience } from "../../../platform/web/src/audio/ambience";
import { vi } from "vitest";

describe("Ambience", () => {
  it("下雨时启动循环噪声，晴天时淡到 0", () => {
    const fake = new FakeAudioContext();
    const ctx = fake as unknown as AudioContext;
    const bus = createBus(ctx, DEFAULT_SETTINGS);
    const amb = new Ambience(bus);
    amb.setWeather("rain");
    expect(fake.sourceStarts).toBe(1);
    amb.setWeather("clear");
    expect(fake.sourceStarts).toBe(1);
    amb.dispose();
  });

  it("暴雨定时打雷，换成别的天气就不打了", () => {
    vi.useFakeTimers();
    const fake = new FakeAudioContext();
    const ctx = fake as unknown as AudioContext;
    const bus = createBus(ctx, DEFAULT_SETTINGS);
    const amb = new Ambience(bus);
    amb.setWeather("storm");
    const base = fake.sourceStarts;
    vi.advanceTimersByTime(30_000);
    expect(fake.sourceStarts).toBeGreaterThan(base);
    amb.setWeather("clear");
    const after = fake.sourceStarts;
    vi.advanceTimersByTime(60_000);
    expect(fake.sourceStarts).toBe(after);
    amb.dispose();
    vi.useRealTimers();
  });
});

import type { Snapshot } from "../../../games/daijia/web/core/api/gen";
import { AudioEngine } from "../../../games/daijia/web/audio";
import { fakeCtxFactory } from "./audio-fake";

function snapOf(over: Partial<Snapshot> = {}): Snapshot {
  return {
    t: 1200, tick: 1, dueEnd: false, ended: false, cash: 1000, rating: 4.7, done: 0, lost: 0,
    weather: "晴", season: "spring", wx: "clear", date: "江城二年 五月十六日（四月十四）周一", dark: 1, car: 0, temp: [20, 26] as [number, number], holiday: null,ch: 0, chName: "电话代驾", windowEnd: 91, windowProgress: 0.1, title: "个体户",
    orders: [], drivers: [], dec: null, closed: [], congestion: [], closeUntil: 0, boostUntil: null, compete: 0, accidents: [], surge: [],
    ...over,
  };
}

describe("AudioEngine", () => {
  beforeEach(() => localStorage.clear());

  const make = () => {
    const f = fakeCtxFactory();
    let now = 0;
    const engine = new AudioEngine({ createContext: f.create, now: () => now });
    return { f, engine, tick: (ms: number) => (now += ms) };
  };

  it("没解锁时 play 不出声也不抛错", () => {
    const { f, engine } = make();
    expect(() => engine.play("uiTap")).not.toThrow();
    expect(f.ctxs.length).toBe(0);
  });

  it("解锁后 play 出声；重复解锁只建一个 context", () => {
    const { f, engine } = make();
    engine.unlock();
    engine.unlock();
    expect(f.ctxs.length).toBe(1);
    engine.play("deny");
    expect(f.ctxs[0]!.oscStarts).toBeGreaterThan(0);
  });

  it("静音时不出声", () => {
    const { f, engine } = make();
    engine.unlock();
    engine.setSettings({ muted: true });
    engine.play("deny");
    expect(f.ctxs[0]!.oscStarts).toBe(0);
  });

  it("节流：窗口内的第二个 orderNew 被吞掉", () => {
    const { f, engine, tick } = make();
    engine.unlock();
    engine.play("orderNew");
    const n = f.ctxs[0]!.oscStarts;
    tick(500);
    engine.play("orderNew");
    expect(f.ctxs[0]!.oscStarts).toBe(n);
    tick(600);
    engine.play("orderNew");
    expect(f.ctxs[0]!.oscStarts).toBeGreaterThan(n);
  });

  it("没有 Web Audio 时降级成空实现", () => {
    const engine = new AudioEngine({
      createContext: () => {
        throw new Error("no audio");
      },
    });
    expect(() => {
      engine.unlock();
      engine.play("alarm");
      engine.setWeather("rain");
    }).not.toThrow();
  });

  it("handleSnapshot：同一个 tick 只处理一次", () => {
    const { f, engine } = make();
    engine.unlock();
    const prev = snapOf({ tick: 1 });
    const cur = snapOf({ tick: 2, lost: 1 });
    engine.handleSnapshot(prev, cur);
    const n = f.ctxs[0]!.oscStarts;
    expect(n).toBeGreaterThan(0);
    engine.handleSnapshot(prev, cur);
    expect(f.ctxs[0]!.oscStarts).toBe(n);
  });

  it("resetNight 之后第一帧重新处理（并接上天气）", () => {
    const { f, engine } = make();
    engine.unlock();
    engine.handleSnapshot(null, snapOf({ tick: 1, wx: "rain" }));
    expect(f.ctxs[0]!.sourceStarts).toBe(1);
    engine.resetNight();
    engine.handleSnapshot(null, snapOf({ tick: 1, wx: "rain" }));
    expect(f.ctxs[0]!.sourceStarts).toBe(1);
  });

  it("setSettings 会写入 localStorage", () => {
    const { engine } = make();
    localStorage.clear();
    engine.setSettings({ sfx: 0.3 });
    expect(JSON.parse(localStorage.getItem("yeying.audio.v1")!).sfx).toBe(0.3);
  });

  it("playSettle：按行数排期，最后落定", () => {
    vi.useFakeTimers();
    const { f, engine } = make();
    engine.unlock();
    engine.playSettle(5);
    vi.advanceTimersByTime(5000);
    expect(f.ctxs[0]!.oscStarts).toBeGreaterThan(5);
    vi.useRealTimers();
  });
});
