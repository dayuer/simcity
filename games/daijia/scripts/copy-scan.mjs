#!/usr/bin/env node
// 官方文案扫描脚本：
// - 默认模式：扫描下列玩家可见文案文件中的字符串字面量（跳过注释），命中 config/copy-words.txt 即退出 1。
// - --diff <ref>：输出相对 <ref> 新增或修改的文案字符串清单（Markdown 列表），退出 0。

import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const WORDS_FILE = path.join(ROOT, 'config/copy-words.txt');

// 玩家可见官方文案所在位置（修改范围时同步更新这里）
const COPY_TARGETS = [
  'server/crates/daijia/src/rules',
  'server/crates/city/src',
  'apps/web/src/games/daijia/core/day/tables.ts',
  'apps/web/src/games/daijia/screens',
  'apps/web/src/games/daijia/day',
  'apps/minigame/src',
  // 城市事实（节日名等）和玩法反应（节日/天气的 tip、爆单提示）都在配置里
  'config/city.jsonc',
  'config/games',
  'apps/minigame/entry.ts',
  'apps/web/src/home',
  'apps/web/src/games/daijia/meta.ts',
];

function collectFiles(targets) {
  const files = [];
  for (const rel of targets) {
    const full = path.join(ROOT, rel);
    if (!fs.existsSync(full)) continue;
    const stat = fs.statSync(full);
    if (stat.isFile()) {
      files.push(rel);
    } else if (stat.isDirectory()) {
      for (const entry of fs.readdirSync(full, { withFileTypes: true })) {
        const childRel = path.posix.join(rel, entry.name);
        if (entry.isDirectory()) {
          files.push(...collectFiles([childRel]));
        } else if (entry.isFile() && /\.(rs|ts|tsx|js|jsx|jsonc)$/.test(entry.name)) {
          files.push(childRel);
        }
      }
    }
  }
  return files.sort();
}

function loadWords() {
  const raw = fs.readFileSync(WORDS_FILE, 'utf8');
  return raw
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => l && !l.startsWith('#'))
    .map((w) => w.toLowerCase());
}

// 从源码中提取字符串字面量，跳过单行/块级注释；Rust 只扫 "..." 与 r#*"..."#*，避免把生命周期 'a 当成字符串。
function extractLiterals(src, isRust) {
  const out = [];
  let i = 0;
  let line = 1;
  const n = src.length;

  const advance = (count = 1) => {
    for (let k = 0; k < count && i < n; k++, i++) {
      if (src[i] === '\n') line++;
    }
  };

  while (i < n) {
    const ch = src[i];
    const next = src[i + 1];

    // 行注释
    if (ch === '/' && next === '/') {
      while (i < n && src[i] !== '\n') advance();
      continue;
    }

    // 块注释
    if (ch === '/' && next === '*') {
      advance(2);
      let depth = 1;
      while (i < n && depth > 0) {
        if (isRust && src[i] === '/' && src[i + 1] === '*') {
          depth++;
          advance(2);
        } else if (src[i] === '*' && src[i + 1] === '/') {
          depth--;
          advance(2);
        } else {
          advance();
        }
      }
      continue;
    }

    // Rust 原始字符串 r"..." / r#"..."#
    if (isRust && ch === 'r' && (next === '"' || next === '#')) {
      let hashes = 0;
      let j = i + 1;
      while (j < n && src[j] === '#') {
        hashes++;
        j++;
      }
      if (j < n && src[j] === '"') {
        const startLine = line;
        advance(1 + hashes + 1);
        let text = '';
        while (i < n) {
          if (src[i] === '"') {
            let match = true;
            for (let h = 0; h < hashes; h++) {
              if (src[i + 1 + h] !== '#') {
                match = false;
                break;
              }
            }
            if (match) {
              advance(1 + hashes);
              break;
            }
          }
          text += src[i];
          advance();
        }
        out.push({ line: startLine, text });
        continue;
      }
    }

    // 普通引号字符串
    const isQuote = isRust ? ch === '"' : ch === '"' || ch === "'" || ch === '`';
    if (isQuote) {
      const quote = ch;
      const startLine = line;
      advance();
      let text = '';
      while (i < n) {
        if (src[i] === '\\') {
          text += src[i] + (src[i + 1] ?? '');
          advance(2);
          continue;
        }
        if (src[i] === quote) {
          advance();
          break;
        }
        text += src[i];
        advance();
      }
      out.push({ line: startLine, text });
      continue;
    }

    advance();
  }

  return out;
}

// JSONC：只取字符串「值」，跳过注释和对象/数组的 key（"calendar": 里的 calendar 不算文案）。
// 判法：取完一个字符串后往后看，下一个有意义的字符是 `:` 就是 key。
function extractJsoncValues(src) {
  const out = [];
  let i = 0;
  let line = 1;
  const n = src.length;
  const advance = (count = 1) => {
    for (let k = 0; k < count && i < n; k++, i++) {
      if (src[i] === '\n') line++;
    }
  };
  const stripRestOfLine = () => {
    while (i < n && src[i] !== '\n') advance();
  };

  while (i < n) {
    const ch = src[i];
    const next = src[i + 1];
    if (ch === '/' && next === '/') {
      stripRestOfLine();
      continue;
    }
    if (ch === '/' && next === '*') {
      advance(2);
      while (i < n && !(src[i] === '*' && src[i + 1] === '/')) {
        if (src[i] === '\n') line++;
        advance();
      }
      advance(2);
      continue;
    }
    if (ch === '"') {
      const startLine = line;
      advance();
      let text = '';
      while (i < n) {
        if (src[i] === '\\') {
          text += src[i] + (src[i + 1] ?? '');
          advance(2);
          continue;
        }
        if (src[i] === '"') {
          advance();
          break;
        }
        text += src[i];
        advance();
      }
      // 往后看：下一个有意义的字符是冒号 → 这是 key，跳过
      let j = i;
      while (j < n && /\s/.test(src[j])) {
        if (src[j] === '\n') line++;
        j++;
      }
      if (src[j] !== ':') {
        out.push({ line: startLine, text });
      }
      continue;
    }
    advance();
  }
  return out;
}

function runScan() {
  const words = loadWords();
  const files = collectFiles(COPY_TARGETS);
  const hits = [];
  let totalLiterals = 0;

  for (const rel of files) {
    const src = fs.readFileSync(path.join(ROOT, rel), 'utf8');
    const isJsonc = rel.endsWith('.jsonc');
    const literals = isJsonc ? extractJsoncValues(src) : extractLiterals(src, rel.endsWith('.rs'));
    totalLiterals += literals.length;
    for (const lit of literals) {
      const lower = lit.text.toLowerCase();
      for (const word of words) {
        if (lower.includes(word)) {
          const preview = lit.text.replace(/\s+/g, ' ').slice(0, 80);
          hits.push({ rel, line: lit.line, word, preview });
        }
      }
    }
  }

  if (hits.length > 0) {
    for (const h of hits) {
      console.error(`${h.rel}:${h.line}: 命中敏感词「${h.word}」 -> "${h.preview}"`);
    }
    process.exit(1);
  }
  console.log(`copy-scan: ok (${files.length} files, ${totalLiterals} literals)`);
}

function readAtRef(ref, rel) {
  try {
    return execFileSync('git', ['show', `${ref}:${rel}`], {
      cwd: ROOT,
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
    });
  } catch {
    return '';
  }
}

function runDiff(ref) {
  const files = collectFiles(COPY_TARGETS);
  const changed = [];

  for (const rel of files) {
    const curSrc = fs.readFileSync(path.join(ROOT, rel), 'utf8');
    const oldSrc = readAtRef(ref, rel);
    if (curSrc === oldSrc) continue;

    const isRust = rel.endsWith('.rs');
    const extract = (src) => (rel.endsWith('.jsonc') ? extractJsoncValues(src) : extractLiterals(src, isRust));
    const oldCounts = new Map();
    for (const lit of extract(oldSrc)) {
      oldCounts.set(lit.text, (oldCounts.get(lit.text) ?? 0) + 1);
    }
    for (const lit of extract(curSrc)) {
      const prev = oldCounts.get(lit.text) ?? 0;
      if (prev > 0) {
        oldCounts.set(lit.text, prev - 1);
      } else if (/[\u4E00-\u9FFF]/.test(lit.text)) {
        const preview = lit.text.replace(/\s+/g, ' ');
        changed.push(`- \`${rel}:${lit.line}\`: ${preview}`);
      }
    }
  }

  if (changed.length === 0) {
    console.log('（无新增或修改的中文官方文案）');
  } else {
    console.log(changed.join('\n'));
  }
}

const args = process.argv.slice(2);
const diffIdx = args.indexOf('--diff');
if (diffIdx !== -1) {
  const ref = args[diffIdx + 1];
  if (!ref) {
    console.error('用法: node scripts/copy-scan.mjs [--diff <ref>]');
    process.exit(2);
  }
  runDiff(ref);
} else {
  runScan();
}
