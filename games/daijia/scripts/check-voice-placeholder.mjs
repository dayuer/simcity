#!/usr/bin/env node
// 台词表里还有 placeholder: true（Apple 系统语音生成的占位语音）时打印警告。
// 只警告，永远以 0 退出：开发期照常能通过检查；上线前要把这些换成商用 TTS 或真人录音，
// 并把台词表里的 placeholder 改成 false（见 tools/gen-voice.mjs）。
import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const path = join(root, "apps/web/public/audio/voice-lines.json");

let doc;
try {
  doc = JSON.parse(readFileSync(path, "utf8"));
} catch (e) {
  console.log(`（没有读到台词表，跳过语音占位检查：${e.message}）`);
  process.exit(0);
}

const placeholders = doc.lines.filter((l) => l.placeholder);
if (placeholders.length === 0) {
  console.log(`台词表 ${doc.lines.length} 句，没有占位语音。`);
} else {
  console.log(`警告：台词表 ${doc.lines.length} 句里有 ${placeholders.length} 句还是占位语音（placeholder: true）：`);
  console.log(`  ${placeholders.map((l) => l.id).join("、")}`);
  console.log("  占位语音是 Apple 系统语音生成的，许可不适合上线：正式环境默认不会播放它们；");
  console.log("  上线前请换成商用 TTS 或真人录音，并把 placeholder 改成 false。");
}
process.exit(0);
