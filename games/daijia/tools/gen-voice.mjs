#!/usr/bin/env node
// 读 apps/web/public/audio/voice-lines.json，为每个版本生成 mp3。
//
//   node tools/gen-voice.mjs                 # 只生成还没有的文件
//   node tools/gen-voice.mjs --force         # 全部重新生成
//   node tools/gen-voice.mjs --only stolen   # 只生成某一句
//   node tools/gen-voice.mjs --backend say   # 后端（默认 say）
//
// 后端：
//   say  macOS 自带语音（Tingting / Eddy / Reed / Rocko）+ ffmpeg 转单声道 48kbps mp3。
//        这是【占位】：Apple 系统语音的许可不适合用在上线产品里，所以生成后会把该句写成
//        placeholder: true；上线前必须换成商用 TTS 或真人录音，并把 placeholder 改成 false。
//
// 要接商用 TTS：在 BACKENDS 里加一个函数 (voice, rate, text, outFile) => Promise<void>，
// key 从环境变量读，生成后把 placeholder 写成 false。

import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const JSON_PATH = join(ROOT, "apps/web/public/audio/voice-lines.json");
const OUT_DIR = join(ROOT, "apps/web/public/audio/voice");

/** 每个角色用哪个 macOS 语音。 */
const SAY_VOICES = {
  xiaozhou: "Tingting",
  xiaozhou_urgent: "Tingting",
  driver_a: "Eddy (中文（中国大陆）)",
  driver_b: "Reed (中文（中国大陆）)",
  driver_c: "Rocko (中文（中国大陆）)",
  customer: "Sandy (中文（中国大陆）)",
};

/** say 的语速（每分钟字数）基准；台词表里的 tts.rate 是倍率。 */
const SAY_BASE_RATE = 175;

const BACKENDS = {
  say: {
    placeholder: true,
    async synth(speaker, rate, text, outFile) {
      const voice = SAY_VOICES[speaker];
      if (!voice) throw new Error(`没有为角色 ${speaker} 配置 say 语音`);
      const tmp = mkdtempSync(join(tmpdir(), "gen-voice-"));
      const aiff = join(tmp, "line.aiff");
      try {
        execFileSync("say", ["-v", voice, "-r", String(Math.round(SAY_BASE_RATE * rate)), "-o", aiff, text]);
        execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-i", aiff, "-ac", "1", "-b:a", "48k", outFile]);
      } finally {
        rmSync(tmp, { recursive: true, force: true });
      }
    },
  },
};

function parseArgs(argv) {
  const args = { backend: "say", force: false, only: null };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--force") args.force = true;
    else if (a === "--backend") args.backend = argv[++i];
    else if (a === "--only") args.only = argv[++i];
    else throw new Error(`不认识的参数 ${a}`);
  }
  return args;
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  const backend = BACKENDS[args.backend];
  if (!backend) {
    throw new Error(`没有后端 ${args.backend}。可用：${Object.keys(BACKENDS).join("、")}（接商用 TTS 请在 BACKENDS 里加一个）`);
  }
  const doc = JSON.parse(readFileSync(JSON_PATH, "utf8"));
  mkdirSync(OUT_DIR, { recursive: true });

  let made = 0;
  let kept = 0;
  for (const line of doc.lines) {
    if (args.only && line.id !== args.only) continue;
    let touched = false;
    for (const v of line.variants) {
      const out = join(OUT_DIR, v.file);
      if (!args.force && existsSync(out)) {
        kept += 1;
        continue;
      }
      await backend.synth(line.speaker, line.tts?.rate ?? 1, v.text, out);
      made += 1;
      touched = true;
      console.log(`生成 ${v.file}（${line.speaker}）${v.text}`);
    }
    if (touched) line.placeholder = backend.placeholder;
  }
  writeFileSync(JSON_PATH, JSON.stringify(doc, null, 2) + "\n");
  console.log(`完成：新生成 ${made} 个，保留 ${kept} 个。`);
  if (backend.placeholder) console.log("注意：这些是占位语音（placeholder: true），上线前必须换掉。");
}

main().catch((e) => {
  console.error(e.message);
  process.exit(1);
});
