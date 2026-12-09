// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";
import { AudioEngine } from "../../../games/daijia/web/audio";
import { installAudioUi, renderAudioSettings } from "../../../games/daijia/web/audio/ui";
import { fakeCtxFactory } from "./audio-fake";

function setup() {
  document.body.innerHTML = '<div id="root"><button id="b">x</button></div>';
  localStorage.clear();
  const f = fakeCtxFactory();
  const engine = new AudioEngine({ createContext: f.create, now: () => 0 });
  const dispose = installAudioUi(document, engine);
  return { f, engine, dispose };
}

describe("audio ui", () => {
  beforeEach(() => vi.restoreAllMocks());

  it("不再往页面上插浮动按钮", () => {
    const { dispose } = setup();
    expect(document.querySelector(".audio-ctl")).toBeNull();
    expect(document.querySelector(".audio-mute-btn")).toBeNull();
    dispose();
  });

  it("第一次 pointerdown 解锁音频", () => {
    const { f, engine, dispose } = setup();
    expect(engine.unlocked).toBe(false);
    document.getElementById("b")!.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect(engine.unlocked).toBe(true);
    expect(f.ctxs.length).toBe(1);
    dispose();
  });

  it("点普通按钮会响 uiTap，点声音设置区里的按钮不响", () => {
    const { f, engine, dispose } = setup();
    engine.unlock();
    document.getElementById("b")!.click();
    const n = f.ctxs[0]!.oscStarts;
    expect(n).toBeGreaterThan(0);
    const box = document.createElement("div");
    document.body.append(box);
    renderAudioSettings(box, engine);
    (box.querySelector(".audio-mute-btn") as HTMLButtonElement).click();
    expect(f.ctxs[0]!.oscStarts).toBe(n);
    dispose();
  });

  it("切到后台暂停，回来恢复", () => {
    const { f, engine, dispose } = setup();
    engine.unlock();
    Object.defineProperty(document, "visibilityState", { value: "hidden", configurable: true });
    document.dispatchEvent(new Event("visibilitychange"));
    expect(f.ctxs[0]!.state).toBe("suspended");
    Object.defineProperty(document, "visibilityState", { value: "visible", configurable: true });
    document.dispatchEvent(new Event("visibilitychange"));
    expect(f.ctxs[0]!.state).toBe("running");
    dispose();
  });
});

describe("renderAudioSettings（放进公司面板的声音设置）", () => {
  beforeEach(() => localStorage.clear());

  const mount = () => {
    const f = fakeCtxFactory();
    const engine = new AudioEngine({ createContext: f.create, now: () => 0 });
    const box = document.createElement("div");
    renderAudioSettings(box, engine);
    return { engine, box };
  };

  it("有标题、静音按钮和三个滑块", () => {
    const { box } = mount();
    expect(box.querySelector("h3")?.textContent).toBe("声音");
    expect(box.querySelector(".audio-mute-btn")).not.toBeNull();
    expect(box.querySelectorAll("input[type=range]").length).toBe(3);
  });

  it("静音按钮切换静音并换文字", () => {
    const { engine, box } = mount();
    const btn = box.querySelector(".audio-mute-btn") as HTMLButtonElement;
    expect(btn.textContent).toBe("🔊 声音开");
    btn.click();
    expect(engine.settings.muted).toBe(true);
    expect(btn.textContent).toBe("🔇 已静音");
    btn.click();
    expect(engine.settings.muted).toBe(false);
  });

  it("滑块改音量，起始值取当前设置", () => {
    const { engine, box } = mount();
    const sliders = box.querySelectorAll<HTMLInputElement>("input[type=range]");
    expect(Number(sliders[1]!.value)).toBe(0.8);
    sliders[1]!.value = "0.25";
    sliders[1]!.dispatchEvent(new Event("input", { bubbles: true }));
    expect(engine.settings.sfx).toBe(0.25);
  });
});
