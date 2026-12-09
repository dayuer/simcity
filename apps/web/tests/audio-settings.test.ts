// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_SETTINGS, loadSettings, saveSettings } from "../../../platform/web/src/audio/settings";

describe("audio settings", () => {
  beforeEach(() => localStorage.clear());

  it("默认值", () => {
    expect(loadSettings()).toEqual({ muted: false, music: 0.5, sfx: 0.8, voice: 0.9 });
    expect(DEFAULT_SETTINGS.sfx).toBe(0.8);
  });

  it("保存后能读回来", () => {
    saveSettings({ muted: true, music: 0.2, sfx: 0.3, voice: 0.4 });
    expect(loadSettings()).toEqual({ muted: true, music: 0.2, sfx: 0.3, voice: 0.4 });
  });

  it("坏数据回落到默认值，数值夹在 0..1", () => {
    localStorage.setItem("yeying.audio.v1", JSON.stringify({ muted: "yes", music: 9, sfx: -1 }));
    expect(loadSettings()).toEqual({ muted: false, music: 1, sfx: 0, voice: 0.9 });
    localStorage.setItem("yeying.audio.v1", "{not json");
    expect(loadSettings()).toEqual(DEFAULT_SETTINGS);
  });

  it("localStorage 抛异常时不崩", () => {
    const get = vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("denied");
    });
    const set = vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("denied");
    });
    expect(loadSettings()).toEqual(DEFAULT_SETTINGS);
    expect(() => saveSettings(DEFAULT_SETTINGS)).not.toThrow();
    get.mockRestore();
    set.mockRestore();
  });
});
