// @vitest-environment jsdom
import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it, vi } from "vitest";
import { VoiceLines, type VoiceLinesFile } from "../../../games/daijia/web/audio/lines";
import { FakeAudioContext } from "./audio-fake";

const PUBLIC = join(dirname(fileURLToPath(import.meta.url)), "../public/audio");
const doc = JSON.parse(readFileSync(join(PUBLIC, "voice-lines.json"), "utf8")) as VoiceLinesFile;

describe("voice-lines.json", () => {
  it("每个版本的文件都存在", () => {
    for (const l of doc.lines) {
      expect(l.variants.length).toBeGreaterThan(0);
      for (const v of l.variants) {
        expect(existsSync(join(PUBLIC, "voice", v.file)), `${l.id}: ${v.file}`).toBe(true);
      }
    }
  });

  it("规格里的场合都有台词", () => {
    const ids = new Set(doc.lines.map((l) => l.id));
    for (const id of [
      "night_start", "night_end", "night_hot", "stolen", "retaken", "cash_warn", "record",
      "milestone", "buff_pick", "hurt_zhou", "hurt_driver",
      ...[1, 2, 3, 4, 5].map((n) => `chapter_${n}`),
    ]) {
      expect(ids.has(id), id).toBe(true);
    }
  });

  it("台词都是固定短句：不含数字、金额、商圈名", () => {
    for (const l of doc.lines) {
      for (const v of l.variants) {
        expect(v.text, `${l.id}: ${v.text}`).not.toMatch(/[0-9０-９¥￥]/);
        expect(v.text, `${l.id}: ${v.text}`).not.toMatch(/酒吧街|滨河|大酒店|商圈|夜鹰/);
      }
    }
  });

  it("id 不重复、文件名不重复、placeholder 是布尔值", () => {
    expect(new Set(doc.lines.map((l) => l.id)).size).toBe(doc.lines.length);
    const files = doc.lines.flatMap((l) => l.variants.map((v) => v.file));
    expect(new Set(files).size).toBe(files.length);
    for (const l of doc.lines) expect(typeof l.placeholder).toBe("boolean");
  });
});

const small: VoiceLinesFile = {
  lines: [
    { id: "a", speaker: "xiaozhou", mood: "x", placeholder: false, variants: [{ file: "a1.mp3", text: "一" }, { file: "a2.mp3", text: "二" }, { file: "a3.mp3", text: "三" }] },
    { id: "b", speaker: "driver_a", mood: "x", placeholder: false, variants: [{ file: "b1.mp3", text: "四" }] },
    { id: "ph", speaker: "xiaozhou", mood: "x", placeholder: true, variants: [{ file: "p1.mp3", text: "五" }] },
  ],
};

function make(opts: { rng?: () => number; allowPlaceholder?: boolean; json?: VoiceLinesFile; failFiles?: string[] } = {}) {
  const fake = new FakeAudioContext();
  const events: string[] = [];
  const loaded: string[] = [];
  const lines = new VoiceLines({
    ctx: fake as unknown as AudioContext,
    dest: {} as AudioNode,
    loadJson: async () => opts.json ?? small,
    loadBuffer: async (file) => {
      if (opts.failFiles?.includes(file)) throw new Error("404");
      loaded.push(file);
      return { file } as unknown as AudioBuffer;
    },
    rng: opts.rng ?? (() => 0),
    allowPlaceholder: opts.allowPlaceholder ?? false,
    onStart: () => events.push("start"),
    onEnd: () => events.push("end"),
  });
  return { fake, lines, events, loaded };
}

describe("VoiceLines", () => {
  it("加载前不可用，play 返回 false（调用方回落到拟声）", () => {
    const { lines, fake } = make();
    expect(lines.has("a")).toBe(false);
    expect(lines.play("a")).toBe(false);
    expect(fake.sourceStarts).toBe(0);
  });

  it("加载后可播；不认识的 id 返回 false", async () => {
    const { lines, fake } = make();
    await lines.load();
    expect(lines.has("a")).toBe(true);
    expect(lines.play("a")).toBe(true);
    expect(fake.sourceStarts).toBe(1);
    expect(lines.play("nope")).toBe(false);
  });

  it("随机取版：rng 取 0 得第一个，取接近 1 得最后一个", async () => {
    const first = make({ rng: () => 0 });
    await first.lines.load();
    first.lines.play("a");
    expect((first.fake.sources[0]!.buffer as { file: string }).file).toBe("a1.mp3");

    const last = make({ rng: () => 0.999 });
    await last.lines.load();
    last.lines.play("a");
    expect((last.fake.sources[0]!.buffer as { file: string }).file).toBe("a3.mp3");

    const mid = make({ rng: () => 0.5 });
    await mid.lines.load();
    mid.lines.play("a");
    expect((mid.fake.sources[0]!.buffer as { file: string }).file).toBe("a2.mp3");
  });

  it("播放开始和结束各通知一次", async () => {
    const { lines, fake, events } = make();
    await lines.load();
    lines.play("b");
    expect(events).toEqual(["start"]);
    fake.sources[0]!.onended!();
    expect(events).toEqual(["start", "end"]);
  });

  it("then：一句播完接着播下一句，期间不会闪一下恢复", async () => {
    const { lines, fake, events } = make();
    await lines.load();
    lines.play("a", { then: "b" });
    fake.sources[0]!.onended!();
    expect(fake.sources.length).toBe(2);
    expect((fake.sources[1]!.buffer as { file: string }).file).toBe("b1.mp3");
    expect(events).toEqual(["start", "start", "end"]);
    fake.sources[1]!.onended!();
    expect(events).toEqual(["start", "start", "end", "end"]);
  });

  it("then 的那句不可用时，第一句播完就结束", async () => {
    const { lines, fake, events } = make();
    await lines.load();
    lines.play("a", { then: "missing" });
    fake.sources[0]!.onended!();
    expect(fake.sources.length).toBe(1);
    expect(events).toEqual(["start", "end"]);
  });

  it("占位语音默认不放（正式环境不能把 Apple 语音发出去）；允许时才放", async () => {
    const off = make({ allowPlaceholder: false });
    await off.lines.load();
    expect(off.lines.has("ph")).toBe(false);
    expect(off.lines.play("ph")).toBe(false);
    expect(off.loaded).not.toContain("p1.mp3"); // 连文件都不去下载

    const on = make({ allowPlaceholder: true });
    await on.lines.load();
    expect(on.lines.has("ph")).toBe(true);
    expect(on.lines.play("ph")).toBe(true);
  });

  it("某个文件下载失败：只丢那个版本，其他版本照常", async () => {
    const { lines, fake } = make({ failFiles: ["a1.mp3", "a3.mp3"], rng: () => 0 });
    await lines.load();
    expect(lines.play("a")).toBe(true);
    expect((fake.sources[0]!.buffer as { file: string }).file).toBe("a2.mp3");
  });

  it("一个版本都没下载成功：这句不可用", async () => {
    const { lines } = make({ failFiles: ["b1.mp3"] });
    await lines.load();
    expect(lines.has("b")).toBe(false);
    expect(lines.play("b")).toBe(false);
  });

  it("台词表本身下载失败：整体降级，不抛错", async () => {
    const fake = new FakeAudioContext();
    const lines = new VoiceLines({
      ctx: fake as unknown as AudioContext,
      dest: {} as AudioNode,
      loadJson: async () => {
        throw new Error("404");
      },
      loadBuffer: vi.fn(),
      allowPlaceholder: true,
    });
    await expect(lines.load()).resolves.toBeUndefined();
    expect(lines.play("a")).toBe(false);
  });
});
