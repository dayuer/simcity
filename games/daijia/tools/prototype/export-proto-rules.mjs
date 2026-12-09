#!/usr/bin/env node
// 从原型 tools/prototype/index.html 导出规则数据 JSON，作为 server/crates/daijia/src/rules/ 的比对基准。
// 数据在脚本加载时就生成完毕（城市、表），所以不需要跑夜晚。
// 输出：server/crates/daijia/tests/fixtures/proto-rules.json
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { loadGame } from './harness.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const OUT = path.join(HERE, '..', '..', 'server', 'crates', 'sim', 'tests', 'fixtures', 'proto-rules.json');

const { ctx } = loadGame({ seed: 1 });
const rules = ctx.__rules;
if (!rules) throw new Error('index.html 没有 window.__rules 导出钩子');

fs.mkdirSync(path.dirname(OUT), { recursive: true });
fs.writeFileSync(OUT, JSON.stringify(rules, null, 1) + '\n');
console.log(`导出 ${Object.keys(rules).length} 组规则数据 → ${OUT}`);
console.log(`grid ${rules.grid.length} 格 · lots ${rules.lots.length} · blocks ${rules.blocks.length} · venues ${rules.venues.length} · dest ${rules.dest.length} · AREAS ${rules.AREAS.length}`);
