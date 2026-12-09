#!/usr/bin/env node
// 叙事文案自检（历史线计划任务 9；docs/knowledge/o2o/写法-刘韧体.md）。
// 扫描 config/games/daijia.jsonc 里的 narrator 声音字段：
//   chapters.list[].intro、chapters.free_intro、chapters.jumps[].text、chapters.jumps[].events[].label
// 规则：
//   L1 禁用词：情绪修饰词、程度副词、空洞连接词、感叹号、省略号——只扫「」【】《》引用外的叙述部分
//   价格数字：叙述部分（引用外）不得出现「数字元」字面价格（价格一律来自配置渲染或 {占位符}）
//   行业常识：代驾行业常见写错短语（车是客人的、司机只开车、公司没有车……见规格 §2.1）
//   真实品牌：全部叙事字符串（含引用）不得出现真实品牌名
//   占位符：jumps[].text 里的 {xxx} 必须在白名单；intro 不得含占位符或未填痕迹
// 用法：node scripts/narrative-lint.mjs   → 0 问题退出 0，否则逐条列出退出 1

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const CONFIG = path.join(ROOT, 'config/games/daijia.jsonc');

// —— L1 禁用词（刘韧体：只写名词、动词、数据）——
const BANNED_WORDS = [
  // 情绪修饰词
  '热血', '震撼', '激情', '辉煌', '壮阔', '励志', '感人', '悲壮', '惊艳', '温馨',
  // 程度副词
  '非常', '特别', '十分', '极其', '极为', '超级', '相当', '很', '大大',
  // 空洞连接词
  '与此同时', '众所周知', '总而言之', '值得一提的是', '毋庸置疑', '可以说',
];
// —— 标点（叙述部分不用感叹号、省略号）——
const BANNED_PUNCT = /[！!…]/;
// —— 行业常识：常见写错短语（规格 §2.1）——
const INDUSTRY_WRONG = [
  '有车回家', '车队的车', '公司的车', '买车扩张', '公司买车', '油费', '车费',
  '派车去接', '开公司的车去接', '司机工资按月', '平台全赔', '司机的车险',
];
// —— 真实品牌名（名字全部架空；真实品牌只出现在 docs/knowledge/）——
const REAL_BRANDS = [
  'e代驾', '滴滴', '嘀嘀', '滴滴代驾', '美团', '饿了么', '首汽约车', '高德',
  '支付宝', '微信', '安师傅', '微代驾', '闪送', '货拉拉', '百度',
];
// —— 跳年白描的占位符白名单（rules::jump::render 能替换的）——
const PLACEHOLDER_OK =
  /^\{(cash|drivers|users)_(before|after)\}$|^\{overhead_paid\}$|^\{years\}$|^\{event_\d+_(before|after)\}$/;
// —— 叙述部分的价格字面量（数字+元；占位符渲染出的数字没有「元」字面量问题，不拦中文数字）——
const LITERAL_PRICE = /[0-9]+(?:\.[0-9]+)?\s*元/;

/** 去掉 JSONC 注释（保留字符串字面量里的 //），返回可 JSON.parse 的文本。 */
function stripJsonc(src) {
  let out = '';
  let inStr = false;
  for (let i = 0; i < src.length; i++) {
    const ch = src[i];
    if (inStr) {
      out += ch;
      if (ch === '\\') {
        out += src[i + 1] ?? '';
        i++;
      } else if (ch === '"') {
        inStr = false;
      }
      continue;
    }
    if (ch === '"') {
      inStr = true;
      out += ch;
      continue;
    }
    if (ch === '/' && src[i + 1] === '/') {
      while (i < src.length && src[i] !== '\n') i++;
      continue;
    }
    if (ch === '/' && src[i + 1] === '*') {
      i += 2;
      while (i < src.length && !(src[i] === '*' && src[i + 1] === '/')) i++;
      i++;
      continue;
    }
    out += ch;
  }
  return out;
}

/** 引号内容的位置区间（「」【】《》按对匹配；内容 = 时代的声音，不扫 L1）。 */
function quotedSpans(text) {
  const spans = [];
  const pairs = [
    ['「', '」'],
    ['【', '】'],
    ['《', '》'],
  ];
  for (const [open, close] of pairs) {
    let i = text.indexOf(open);
    while (i >= 0) {
      const j = text.indexOf(close, i + 1);
      if (j < 0) break;
      spans.push([i, j]);
      i = text.indexOf(open, j + 1);
    }
  }
  return spans;
}

/** 叙述部分 = 全文去掉引用区间后的碎片。 */
function narrationParts(text) {
  const spans = quotedSpans(text);
  const parts = [];
  let pos = 0;
  for (const [a, b] of spans.sort((x, y) => x[0] - y[0])) {
    if (a > pos) parts.push(text.slice(pos, a));
    pos = b + 1;
  }
  if (pos < text.length) parts.push(text.slice(pos));
  return parts;
}

function lintConfig(cfg) {
  const problems = [];
  const narratorFields = [];
  for (const [i, ch] of cfg.chapters.list.entries()) {
    narratorFields.push([`chapters.list[${i}].intro`, ch.intro]);
  }
  narratorFields.push(['chapters.free_intro', cfg.chapters.free_intro]);
  for (const [i, j] of cfg.chapters.jumps.entries()) {
    narratorFields.push([`chapters.jumps[${i}].text`, j.text]);
    for (const [k, e] of j.events.entries()) {
      narratorFields.push([`chapters.jumps[${i}].events[${k}].label`, e.label]);
    }
  }

  for (const [field, text] of narratorFields) {
    if (typeof text !== 'string' || text.trim() === '') {
      problems.push(`${field}：叙事文案为空`);
      continue;
    }
    // 未填痕迹（validate 也拦，这里再报一次给文案作者看）
    if (text.includes('（任务 9 填）') || /TODO|待填|待写/.test(text)) {
      problems.push(`${field}：还有没填的占位符（${text.slice(0, 20)}…）`);
    }
    // L1 禁用词与标点：只扫引用外的叙述
    for (const part of narrationParts(text)) {
      for (const w of BANNED_WORDS) {
        let at = part.indexOf(w);
        while (at >= 0) {
          // 「四十分钟」里的「十分」是时刻不是程度副词：前面是数字或后面跟着「钟」的不算
          if (w === '十分' && (at > 0 && '一二三四五六七八九几两'.includes(part[at - 1]) || part[at + 2] === '钟')) {
            at = part.indexOf(w, at + 1);
            continue;
          }
          problems.push(`${field}：L1 禁用词「${w}」（叙述里）…${part.slice(Math.max(0, at - 8), at + w.length + 8)}…`);
          break;
        }
      }
      const punct = part.match(BANNED_PUNCT);
      if (punct) {
        const at = part.indexOf(punct[0]);
        problems.push(`${field}：叙述里用了 ${punct[0]}（感叹号/省略号不进白描）…${part.slice(Math.max(0, at - 8), at + 8)}…`);
      }
      const price = part.match(LITERAL_PRICE);
      if (price) {
        const at = part.indexOf(price[0]);
        problems.push(`${field}：叙述里写了字面价格「${price[0]}」（价格一律来自配置或占位符）…${part.slice(Math.max(0, at - 8), at + 8)}…`);
      }
    }
    // 行业常识：全串都扫（引用里的口号也不能说出行业不存在的事）
    for (const w of INDUSTRY_WRONG) {
      if (text.includes(w)) {
        problems.push(`${field}：行业常识写错「${w}」（规格 §2.1）`);
      }
    }
    // 真实品牌：全串都扫
    for (const b of REAL_BRANDS) {
      if (text.toLowerCase().includes(b.toLowerCase())) {
        problems.push(`${field}：出现真实品牌名「${b}」（名字必须架空）`);
      }
    }
    // 占位符：intro 不许有 {；jumps[].text 的占位符必须在白名单
    if (field.endsWith('.intro') && text.includes('{')) {
      problems.push(`${field}：章首旁白不该有 {占位符}`);
    }
    if (field.includes('.text')) {
      for (const m of text.match(/\{[^}]*\}/g) ?? []) {
        if (!PLACEHOLDER_OK.test(m)) {
          problems.push(`${field}：未知占位符 ${m}（白名单见 rules::jump::render）`);
        }
      }
    }
  }
  return problems;
}

function main() {
  const raw = fs.readFileSync(CONFIG, 'utf8');
  let cfg;
  try {
    cfg = JSON.parse(stripJsonc(raw));
  } catch (e) {
    console.error(`narrative-lint：config/games/daijia.jsonc 解析失败：${e.message}`);
    process.exit(1);
  }
  const problems = lintConfig(cfg);
  if (problems.length === 0) {
    console.log('narrative-lint: 0 问题');
    return;
  }
  console.error(`narrative-lint：${problems.length} 个问题`);
  for (const p of problems) console.error(`  - ${p}`);
  process.exit(1);
}

// 供测试导入；直接运行时走 main
const isDirect = process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isDirect) main();

export { stripJsonc, quotedSpans, narrationParts, lintConfig, BANNED_WORDS, INDUSTRY_WRONG, REAL_BRANDS, PLACEHOLDER_OK };
