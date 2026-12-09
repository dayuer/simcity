// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createBus } from "../../../platform/web/src/audio/bus";
import { MusicPlayer } from "../../../games/daijia/web/audio/music";
import { DEFAULT_SETTINGS } from "../../../platform/web/src/audio/settings";
import { FakeAudioContext } from "./audio-fake";

function setup() {
  const fake = new FakeAudioContext();
  const ctx = fake as unknown as AudioContext;
  const bus = createBus(ctx, DEFAULT_SETTINGS);
  const player = new MusicPlayer(bus);
  /** 把假时钟往前推 sec 秒，每 30ms 一个定时器 tick（和真实调度节奏一致）。 */
  const run = (sec: number) => {
    const n = Math.round((sec * 1000) / 30);
    for (let i = 0; i < n; i++) {
      fake.currentTime += 0.03;
      vi.advanceTimersByTime(30);
    }
  };
  return { fake, player, run };
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("MusicPlayer 调度", () => {
  it("开始播放后，时间推进时持续有音符被调度", () => {
    const { fake, player, run } = setup();
    player.play("night");
    expect(player.current()).toBe("night");
    run(2);
    const a = fake.oscStarts;
    expect(a).toBeGreaterThan(0);
    run(2);
    expect(fake.oscStarts).toBeGreaterThan(a);
  });

  it("循环曲子走完一整圈会回绕", () => {
    const { player, run } = setup();
    player.play("night");
    // 夜里 256 步 × (60/96/4)s = 40s
    run(41);
    expect(player.step()).toBeLessThan(256);
    expect(player.step()).toBeGreaterThanOrEqual(0);
    run(0.1);
    expect(player.current()).toBe("night");
  });

  it("落后太多（标签页被冻住后切回来）时不会一口气补播", () => {
    const { fake, player, run } = setup();
    player.play("night");
    run(1);
    const before = fake.oscStarts;
    fake.currentTime += 5;
    vi.advanceTimersByTime(30);
    expect(fake.oscStarts - before).toBeLessThanOrEqual(12);
  });
});

describe("分层与滞回", () => {
  const lv = (p: MusicPlayer, id: string) => p.layerLevel(id);

  it("夜里热度 0：只有底层（bass、pad）", () => {
    const { player } = setup();
    player.play("night");
    player.setHeat(0);
    expect(lv(player, "bass")).toBe(1);
    expect(lv(player, "pad")).toBe(1);
    expect(lv(player, "kick")).toBe(0);
    expect(lv(player, "hat")).toBe(0);
    expect(lv(player, "snare")).toBe(0);
    expect(lv(player, "lead")).toBe(0);
  });

  it("热度 ≥ 0.35 加鼓，≥ 0.7 加主旋律", () => {
    const { player } = setup();
    player.play("night");
    player.setHeat(0.4);
    expect(lv(player, "kick")).toBe(1);
    expect(lv(player, "snare")).toBe(1);
    expect(lv(player, "lead")).toBe(0);
    player.setHeat(0.75);
    expect(lv(player, "lead")).toBe(1);
  });

  it("滞回：开的阈值 0.7，要降到 0.65 以下才关", () => {
    const { player } = setup();
    player.play("night");
    player.setHeat(0.75);
    player.setHeat(0.68);
    expect(lv(player, "lead")).toBe(1);
    player.setHeat(0.64);
    expect(lv(player, "lead")).toBe(0);
    player.setHeat(0.68); // 重新升回 0.7 以下不会再开
    expect(lv(player, "lead")).toBe(0);
  });

  it("滞回：鼓开在 0.35，降到 0.30 以下才关", () => {
    const { player } = setup();
    player.play("night");
    player.setHeat(0.4);
    player.setHeat(0.33);
    expect(lv(player, "kick")).toBe(1);
    player.setHeat(0.29);
    expect(lv(player, "kick")).toBe(0);
  });

  it("一键跑完时第 3 层（主旋律）强制关，鼓还在；结束后恢复", () => {
    const { player } = setup();
    player.play("night");
    player.setHeat(0.9);
    expect(lv(player, "lead")).toBe(1);
    player.setSkipping(true);
    expect(lv(player, "lead")).toBe(0);
    expect(lv(player, "kick")).toBe(1);
    player.setSkipping(false);
    expect(lv(player, "lead")).toBe(1);
  });

  it("热度每秒更新，但状态没变的层不重复下发增益目标", () => {
    const fake = new FakeAudioContext();
    let calls = 0;
    const origCreate = fake.createGain.bind(fake);
    fake.createGain = () => {
      const g = origCreate();
      const orig = g.gain.setTargetAtTime;
      g.gain.setTargetAtTime = function (this: unknown, v: number) {
        calls += 1;
        return orig.call(this, v);
      };
      return g;
    };
    const bus = createBus(fake as unknown as AudioContext, DEFAULT_SETTINGS);
    const player = new MusicPlayer(bus);
    player.play("night");
    const base = calls;
    player.setHeat(0.4); // 鼓、踩镲、军鼓 3 层状态变了
    const afterFirst = calls;
    expect(afterFirst - base).toBe(3);
    player.setHeat(0.41);
    player.setHeat(0.42);
    expect(calls).toBe(afterFirst);
  });

  it("白天所有层都在，不受热度影响", () => {
    const { player } = setup();
    player.play("day");
    player.setHeat(0);
    for (const id of ["bass", "pad", "kick", "hat", "lead"]) expect(lv(player, id)).toBe(1);
  });

  it("换到夜里时按当前热度直接起好层（不从零淡入）", () => {
    const { player } = setup();
    player.setHeat(0.8);
    player.play("night");
    expect(lv(player, "lead")).toBe(1);
    expect(lv(player, "kick")).toBe(1);
  });
});

describe("交叉淡化与停止", () => {
  it("换曲：新的淡入、旧的淡出，2 秒后旧场景被清掉", () => {
    const { player } = setup();
    player.play("day");
    expect(player.sceneLevel("day")).toBe(1);
    player.play("night");
    expect(player.current()).toBe("night");
    expect(player.sceneLevel("night")).toBe(1);
    expect(player.sceneLevel("day")).toBe(0);
    vi.advanceTimersByTime(2100);
    expect(player.sceneLevel("day")).toBeUndefined();
  });

  it("同一首重复 play 是空操作（不多开定时器）", () => {
    const { player } = setup();
    player.play("night");
    const timers = vi.getTimerCount();
    player.play("night");
    player.play("night");
    expect(vi.getTimerCount()).toBe(timers);
  });

  it("stop 之后淡出并清掉所有定时器", () => {
    const { player } = setup();
    player.play("night");
    player.stop();
    expect(player.current()).toBeNull();
    vi.advanceTimersByTime(2100);
    expect(vi.getTimerCount()).toBe(0);
  });
});

describe("压低与章节短乐句", () => {
  it("duck 压低约 6dB，解除后恢复", () => {
    const { player } = setup();
    expect(player.duckLevel()).toBe(1);
    player.duck(true);
    expect(player.duckLevel()).toBe(0.5);
    player.duck(false);
    expect(player.duckLevel()).toBe(1);
  });

  it("短乐句：播放期间压低当前曲子，结束后恢复并清掉定时器", () => {
    const { fake, player, run } = setup();
    player.play("day");
    player.stinger("chapter");
    expect(player.duckLevel()).toBe(0.5);
    const before = fake.oscStarts;
    run(3);
    expect(fake.oscStarts).toBeGreaterThan(before);
    run(8); // 64 步 × (60/96/4)s = 10s，再加收尾
    expect(player.duckLevel()).toBe(1);
  });

  it("短乐句结束不会解除手动 duck", () => {
    const { player, run } = setup();
    player.duck(true);
    player.stinger("chapter");
    run(12);
    expect(player.duckLevel()).toBe(0.5);
  });
});
