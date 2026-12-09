// @vitest-environment jsdom
import { beforeEach, describe, expect, it } from "vitest";
import type { Snapshot, SnapDriver, SnapOrder } from "../../../games/daijia/web/core/api/gen";
import { AudioEngine } from "../../../games/daijia/web/audio";
import { fakeCtxFactory } from "./audio-fake";

const driver = (id: number, state: string): SnapDriver => ({
  id, name: "d", state, path: [], seg: 0, frac: 0, fat: 0, earn: 0, trips: 0, restUntil: 0, awayUntil: 0, order: null,
});
const order = (id: number): SnapOrder => ({
  id, kind: "std", vEnt: 0, vName: "x", vUp: true, vZone: "bar", destName: "y", destEnt: 0,
  km: 3, fare: 60, pat: 10, t0: 0, state: "driving", d: null, car: 0,
});

/** busy=true：两个司机全在忙、两单在途 → 热度 1；busy=false：全空闲没有单 → 热度 0。 */
const snap = (tick: number, busy: boolean): Snapshot =>
  ({
    t: 1200, tick, dueEnd: false, ended: false, cash: 1000, rating: 4.7, done: 0, lost: 0,
    weather: "晴", season: "spring", wx: "clear", date: "江城二年 五月十六日（四月十四）周一", dark: 1, car: 0, temp: [20, 26] as [number, number], holiday: null,
    ch: 0, chName: "电话代驾", windowEnd: 91, windowProgress: 0.1, title: "个体户",
    orders: busy ? [order(1), order(2)] : [],
    drivers: [driver(1, busy ? "driving" : "idle"), driver(2, busy ? "driving" : "idle")],
    dec: null, closed: [], congestion: [], closeUntil: 0, boostUntil: null, compete: 0, accidents: [], surge: [],
  }) as Snapshot;

function make() {
  const f = fakeCtxFactory();
  let t = 0;
  const engine = new AudioEngine({ createContext: f.create, now: () => t });
  return { f, engine, at: (ms: number) => (t = ms) };
}

describe("AudioEngine 音乐", () => {
  beforeEach(() => localStorage.clear());

  it("解锁前 music() 被记住，解锁后自动开始", () => {
    const { engine } = make();
    engine.music("day");
    expect(engine.currentTrack()).toBeNull();
    engine.unlock();
    expect(engine.currentTrack()).toBe("day");
  });

  it("解锁后 music() 直接切曲", () => {
    const { engine } = make();
    engine.unlock();
    engine.music("day");
    engine.music("night");
    expect(engine.currentTrack()).toBe("night");
  });

  it("没有 Web Audio 时音乐接口全是空操作，不抛错", () => {
    const engine = new AudioEngine({
      createContext: () => {
        throw new Error("no audio");
      },
    });
    expect(() => {
      engine.unlock();
      engine.music("night");
      engine.setHeat(1);
      engine.setSkipping(true);
      engine.stinger("chapter");
      engine.duckMusic(true);
    }).not.toThrow();
    expect(engine.currentTrack()).toBeNull();
  });

  it("夜里每隔至少 1 秒才按快照更新一次热度", () => {
    const { engine, at } = make();
    engine.unlock();
    engine.music("night");
    engine.resetNight();
    at(0);
    engine.handleSnapshot(null, snap(1, true));
    expect(engine.musicLayer("lead")).toBe(1);
    at(500);
    engine.handleSnapshot(snap(1, true), snap(2, false));
    expect(engine.musicLayer("lead")).toBe(1); // 不到 1 秒，还没更新
    at(1100);
    engine.handleSnapshot(snap(2, false), snap(3, false));
    expect(engine.musicLayer("lead")).toBe(0);
  });

  it("resetNight 把热度归零", () => {
    const { engine, at } = make();
    engine.unlock();
    engine.music("night");
    at(0);
    engine.handleSnapshot(null, snap(1, true));
    expect(engine.musicLayer("lead")).toBe(1);
    engine.resetNight();
    expect(engine.musicLayer("lead")).toBe(0);
  });

  it("setSkipping 解锁前设置也生效；跑完时主旋律关", () => {
    const { engine, at } = make();
    engine.setSkipping(true);
    engine.unlock();
    engine.music("night");
    at(0);
    engine.handleSnapshot(null, snap(1, true));
    expect(engine.musicLayer("lead")).toBe(0);
    expect(engine.musicLayer("kick")).toBe(1);
    engine.setSkipping(false);
    expect(engine.musicLayer("lead")).toBe(1);
  });

  it("stopMusic 停掉并忘掉想放的曲子", () => {
    const { engine } = make();
    engine.unlock();
    engine.music("night");
    engine.stopMusic();
    expect(engine.currentTrack()).toBeNull();
  });

  it("resetNight 同时清掉加速状态", () => {
    const { engine, at } = make();
    engine.unlock();
    engine.music("night");
    engine.setSkipping(true);
    engine.resetNight();
    at(0);
    engine.handleSnapshot(null, snap(1, true));
    expect(engine.musicLayer("lead")).toBe(1);
  });

  it("duckMusic / stinger 透传到播放器", () => {
    const { engine } = make();
    engine.unlock();
    engine.music("day");
    engine.duckMusic(true);
    expect(engine.musicDuckLevel()).toBe(0.5);
    engine.duckMusic(false);
    expect(engine.musicDuckLevel()).toBe(1);
    engine.stinger("chapter");
    expect(engine.musicDuckLevel()).toBe(0.5);
  });
});
