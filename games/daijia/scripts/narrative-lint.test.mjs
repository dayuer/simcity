// narrative-lint 的规则单测：node --test scripts/narrative-lint.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { stripJsonc, narrationParts, lintConfig, PLACEHOLDER_OK } from './narrative-lint.mjs';

test('stripJsonc 去注释但保留字符串里的 //', () => {
  const src = '{\n  // 行注释\n  "a": "http://x // 不是注释", /* 块\n注释 */ "b": 1\n}';
  const v = JSON.parse(stripJsonc(src));
  assert.equal(v.a, 'http://x // 不是注释');
  assert.equal(v.b, 1);
});

test('narrationParts 去掉「」【】《》引用，只留叙述', () => {
  const parts = narrationParts('夜鹰接了 41 个电话。【江城晚报】醉驾入刑。白板左上有「忍」字。');
  assert.deepEqual(parts, ['夜鹰接了 41 个电话。', '醉驾入刑。白板左上有', '字。']);
});

test('占位符白名单：报告数字放行，未知占位符不放行', () => {
  for (const ok of ['{years}', '{cash_after}', '{drivers_before}', '{users_after}', '{overhead_paid}', '{event_1_before}', '{event_12_after}']) {
    assert.match(ok, PLACEHOLDER_OK, ok);
  }
  for (const bad of ['{foo}', '{event_before}', '{cash}', '{wave_name}']) {
    assert.doesNotMatch(bad, PLACEHOLDER_OK, bad);
  }
});

const baseCfg = () => ({
  chapters: {
    list: [{ intro: '谭建华把招牌换掉。白板上每格记一单。' }],
    free_intro: '夜里十点，门面的灯还亮着。',
    jumps: [
      { text: '这 {years} 年，付掉 {overhead_paid} 元。老客从 {event_1_before} 个变成 {event_1_after} 个。', events: [{ label: '飞鸽进城后的老客' }] },
    ],
  },
});

test('干净文案 0 问题', () => {
  assert.deepEqual(lintConfig(baseCfg()), []);
});

test('L1 禁用词、感叹号、字面价格只扫叙述（引用外）', () => {
  const cfg = baseCfg();
  cfg.chapters.list[0].intro = '【江城晚报】醉驾入刑！非常热闹。夜鹰接了 41 个电话，一单 15 元。';
  const ps = lintConfig(cfg).join('\n');
  assert.match(ps, /非常/);
  assert.match(ps, /感叹号/);
  assert.match(ps, /字面价格/);
  // 「醉驾入刑！」在【】引用里：不另报一条（引用外的 ！ 和 非常 各报一次即可）
  assert.equal((ps.match(/感叹号/g) ?? []).length, 1);
});

test('行业常识与真实品牌在引用里也不放行', () => {
  const cfg = baseCfg();
  cfg.chapters.list[0].intro = '【口号】喝了酒就有车回家，车费全免。滴滴式派车。';
  const ps = lintConfig(cfg).join('\n');
  assert.match(ps, /有车送你回家|有车回家/);
  assert.match(ps, /车费/);
  assert.match(ps, /滴滴/);
});

test('跳年白描的未知占位符和 intro 里的占位符都报', () => {
  const cfg = baseCfg();
  cfg.chapters.jumps[0].text = '这年 {wave_name} 进城。';
  cfg.chapters.list[0].intro = '开场 {years}。';
  const ps = lintConfig(cfg).join('\n');
  assert.match(ps, /未知占位符 \{wave_name\}/);
  assert.match(ps, /不该有 \{占位符\}/);
});

test('空文案和未填痕迹都报', () => {
  const cfg = baseCfg();
  cfg.chapters.free_intro = '（任务 9 填）';
  cfg.chapters.jumps[0].text = 'TODO';
  const ps = lintConfig(cfg).join('\n');
  assert.match(ps, /叙事文案为空|没填的占位符|TODO/);
});
