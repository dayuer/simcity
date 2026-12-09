#!/usr/bin/env node
// DS-462：GM 回路核对（中台 → 游戏 → 玩家侧可见性 → 双侧审计）。
//
// 前置：scripts/integration/up.sh 已把 sim-server / ops-hub 拉起（两个本地库容器在跑）。
// 前置：SIM_OPS_DIR 指向 sim-ops checkout（verify-gm.sh 从 common.sh 带出来）。
//
// 核对链（每段都有断言）：
//   1. ops-hub 管理员建号 + TOTP 登录（ops-hub admin create，密钥从 stdout 解析）
//   2. grants：cash/charges/tokens 各发一次成功（玩家侧 /api/me 可见、sim 库 ledger 有行），
//      超上限（charges=6 > 5）被 ops-hub 在调 GM 前拒绝（游戏侧无对应 gm_actions）
//   3. rename：ops-hub 下发 → 玩家 /api/me companyName 变化
//   4. ban：玩家旧会话 401、恢复码登录被拒；unban 后恢复码登录恢复
//   5. restore：真实走一晚（run/start + run/finish）→ 预览 → 执行 → 存档回滚、runs 置 voided
//   6. ops_config 三键：notice 在 /api/me 可见、blockedWords 拦公司名、maintenance 拦玩家写请求
//   7. 每类动作在游戏侧 gm_actions 与 ops-hub 侧 audit_log 都有记录（operator 一致）
//
// 输出 PASS/FAIL，退出码 0 = 全过，1 = 有失败。

import { execFileSync, spawnSync } from 'node:child_process';
import crypto from 'node:crypto';

const SIM_PORT = process.env.SIM_PORT || '18080';
const OPS_PORT = process.env.OPS_PORT || '18090';
const SIM_PG = process.env.SIM_PG_CONTAINER || 'ds460-sim-pg';
const OPS_PG = process.env.OPS_PG_CONTAINER || 'ds460-ops-pg';
const SIM_OPS_DIR = process.env.SIM_OPS_DIR;
const OPS_DB_URL =
  process.env.OPS_DB_URL || 'postgres://ds460:ds460@127.0.0.1:15442/ops';

const ADMIN_USER = 'verifier';
const ADMIN_PASS = 'verify-gm-local-1';
const GAME = 'daijia';
const ORIGIN = `http://127.0.0.1:${SIM_PORT}`;

// ---------- 断言收集 ----------
const results = [];
let section = '';
function sec(name) {
  section = name;
  process.stdout.write(`\n== ${name} ==\n`);
}
function check(name, ok, detail = '') {
  results.push({ section, name, ok });
  const mark = ok ? 'PASS' : 'FAIL';
  process.stdout.write(`  [${mark}] ${name}${detail && !ok ? ` — ${detail}` : ''}\n`);
  if (detail && ok) process.stdout.write(`         ${detail}\n`);
  return ok;
}
function eq(name, got, want) {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  return check(name, ok, ok ? undefined : `got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`);
}

// ---------- 工具 ----------
function psql(container, db, sql) {
  return execFileSync(
    'docker',
    ['exec', container, 'psql', '-U', 'ds460', '-d', db, '-tAc', sql],
    { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] },
  ).trim();
}
function simSql(sql) {
  return psql(SIM_PG, 'daijia', sql);
}
function opsSql(sql) {
  return psql(OPS_PG, 'ops', sql);
}

async function req(base, method, path, { body, cookie, origin } = {}) {
  const headers = {};
  if (body !== undefined) headers['content-type'] = 'application/json';
  if (cookie) headers['cookie'] = cookie;
  if (origin) headers['origin'] = origin;
  const resp = await fetch(`http://127.0.0.1:${base}${path}`, {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const text = await resp.text();
  let json = null;
  try {
    json = text ? JSON.parse(text) : null;
  } catch {
    /* 非 JSON 响应体 */
  }
  return { status: resp.status, json, text, resp };
}

function opsApi(method, path, { body } = {}) {
  return req(OPS_PORT, method, `/api${path}`, {
    body,
    cookie: opsCookie,
  });
}
function playerApi(method, path, { body, cookie } = {}) {
  return req(SIM_PORT, method, path, { body, cookie, origin: ORIGIN });
}

let opsCookie = null;

// ---------- TOTP（与 ops-hub 一致：SHA1 / 6 位 / 30s 步长 / 偏差 1 步） ----------
function base32Decode(s) {
  const alpha = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';
  let bits = '';
  for (const ch of s.replace(/=+$/, '')) {
    const v = alpha.indexOf(ch);
    if (v < 0) throw new Error(`Base32 非法字符: ${ch}`);
    bits += v.toString(2).padStart(5, '0');
  }
  const bytes = [];
  for (let i = 0; i + 8 <= bits.length; i += 8) bytes.push(parseInt(bits.slice(i, i + 8), 2));
  return Buffer.from(bytes);
}
function totpCode(secretBase32, atMs = Date.now()) {
  const counter = Math.floor(atMs / 30000);
  const buf = Buffer.alloc(8);
  buf.writeBigUInt64BE(BigInt(counter));
  const h = crypto.createHmac('sha1', base32Decode(secretBase32)).update(buf).digest();
  const off = h[h.length - 1] & 0xf;
  const code =
    (((h[off] & 0x7f) << 24) | (h[off + 1] << 16) | (h[off + 2] << 8) | h[off + 3]) % 1000000;
  return String(code).padStart(6, '0');
}

// ---------- 审计断言 ----------
function gameAuditHas(action, target) {
  return simSql(
    `SELECT operator FROM gm_actions WHERE action = '${action}' AND target = '${target}' ORDER BY created_at DESC LIMIT 1`,
  );
}
function opsAuditStatus(action, target) {
  return opsSql(
    `SELECT status FROM audit_log WHERE game = '${GAME}' AND action = '${action}' AND target = '${target}' ORDER BY id DESC LIMIT 1`,
  );
}
function checkAudits(name, action, target, opsTarget = target) {
  const op = gameAuditHas(action, target);
  check(`游戏侧 gm_actions 有 ${action}(${target})`, op !== '', `operator=${op || '无'}`);
  eq(
    `ops-hub 侧 audit_log ${action}(${opsTarget}) 为 ok`,
    opsAuditStatus(action, opsTarget),
    'ok',
  );
  check(`双侧 operator 一致（${action}）`, op === ADMIN_USER);
}

// ---------- 玩家工具 ----------
async function anonLogin(city) {
  const r = await req(SIM_PORT, 'POST', '/api/auth/anon', {
    body: { city },
    origin: ORIGIN,
  });
  if (r.status !== 201) throw new Error(`匿名建号失败: ${r.status} ${r.text}`);
  const setCookie = r.resp.headers.getSetCookie().find((c) => c.startsWith('__Host-sid='));
  const token = setCookie.split(';')[0];
  return { cookie: token, recoveryCode: r.json.recoveryCode };
}
async function meOf(cookie) {
  const r = await playerApi('GET', '/api/me', { cookie });
  return r;
}
async function recoverLogin(code) {
  return req(SIM_PORT, 'POST', '/api/auth/recover', { body: { code }, origin: ORIGIN });
}

// ---------- 主流程 ----------
async function main() {
  // 前置：两个服务都活着
  sec('前置：联调环境');
  const simHealth = await req(SIM_PORT, 'GET', '/api/health');
  const opsHealth = await req(OPS_PORT, 'GET', '/api/health');
  check('sim-server /api/health', simHealth.status === 200, `status=${simHealth.status}`);
  check('ops-hub /api/health', opsHealth.status === 200, `status=${opsHealth.status}`);
  if (simHealth.status !== 200 || opsHealth.status !== 200) {
    console.error('\n环境未就绪：先跑 sh scripts/integration/up.sh');
    process.exit(2);
  }
  if (!SIM_OPS_DIR) {
    console.error('\n缺少 SIM_OPS_DIR（verify-gm.sh 会从 common.sh 带出）');
    process.exit(2);
  }

  // 管理员：本地库可重复跑，先清掉旧管理员再建
  opsSql('DELETE FROM admin_sessions');
  opsSql('DELETE FROM admins');
  const created = spawnSync(
    `${SIM_OPS_DIR}/target/debug/ops-hub`,
    ['admin', 'create', '--username', ADMIN_USER],
    {
      input: `${ADMIN_PASS}\n${ADMIN_PASS}\n`,
      env: { ...process.env, DATABASE_URL: OPS_DB_URL },
      encoding: 'utf8',
    },
  );
  const secretLine = (created.stdout || '')
    .split('\n')
    .find((l) => l.includes('TOTP'));
  const totpSecret = secretLine ? secretLine.split('：').pop().trim() : '';
  check('ops-hub admin create 成功', created.status === 0 && /^[A-Z2-7=]+$/.test(totpSecret),
    created.status !== 0 ? (created.stderr || created.stdout || '').trim().slice(0, 200) : undefined);

  const login = await req(OPS_PORT, 'POST', '/api/login', {
    body: { username: ADMIN_USER, password: ADMIN_PASS, totp: totpCode(totpSecret) },
  });
  check('管理员 TOTP 登录', login.status === 200, `status=${login.status} ${login.text}`);
  const sid = login.resp.headers.getSetCookie().find((c) => c.startsWith('__Host-ops-sid='));
  opsCookie = sid ? sid.split(';')[0] : null;
  check('拿到会话 Cookie', Boolean(opsCookie));

  // 两个真实玩家：A 用于封禁/改名，B 用于发放 + 走一晚 + 回档
  sec('玩家准备（匿名建号）');
  const pa = await anonLogin('jiangcheng');
  const pb = await anonLogin('jiangcheng');
  const meA0 = await meOf(pa.cookie);
  const meB0 = await meOf(pb.cookie);
  const pidA = meA0.json?.playerId;
  const pidB = meB0.json?.playerId;
  check('玩家 A 建号 + /api/me', meA0.status === 200 && typeof pidA === 'number');
  check('玩家 B 建号 + /api/me', meB0.status === 200 && typeof pidB === 'number');
  const chargesBefore = meB0.json.nightCharges;
  const tokensBefore = meB0.json.tokens;
  const dayBefore = meB0.json.state.day;

  // ---- grants ----
  sec('grants：三类发放 + 超上限拒绝');
  const grantKey = `verify-gm-${Date.now()}`;
  const grant = await opsApi('POST', `/games/${GAME}/grants`, {
    body: {
      key: grantKey,
      note: 'DS-462 回路核对',
      items: [
        { playerId: pidB, kind: 'cash', amount: 1000 },
        { playerId: pidB, kind: 'charges', amount: 2 },
        { playerId: pidB, kind: 'tokens', amount: 1 },
      ],
    },
  });
  check('三类发放请求成功', grant.status === 200, `status=${grant.status} ${grant.text}`);
  if (grant.status === 200) {
    const st = grant.json.map((o) => o.status).join(',');
    eq('三条都是 granted', st, 'granted,granted,granted');
    const cashRow = simSql(
      `SELECT amount FROM ledger WHERE player_id = ${pidB} AND dedup_key = '${grantKey}:${pidB}:cash'`,
    );
    eq('sim 库 ledger 有 cash 行（1000）', cashRow, '1000');
    const meB1 = await meOf(pb.cookie);
    eq('玩家侧 nightCharges +2', meB1.json.nightCharges, chargesBefore + 2);
    eq('玩家侧 tokens +1', meB1.json.tokens, tokensBefore + 1);
  }
  checkAudits('grants 正常单', 'player.grant', `grant:${grantKey}`);

  const overKey = `verify-gm-over-${Date.now()}`;
  const over = await opsApi('POST', `/games/${GAME}/grants`, {
    body: {
      key: overKey,
      note: 'DS-462 超上限',
      items: [{ playerId: pidB, kind: 'charges', amount: 6 }],
    },
  });
  check('charges=6 超上限被拒（400）', over.status === 400, `status=${over.status}`);
  eq('错误码 GRANT_CAP_EXCEEDED', over.json?.code, 'GRANT_CAP_EXCEEDED');
  eq('游戏侧没有超上限单的 gm_actions', gameAuditHas('player.grant', `grant:${overKey}`), '');

  // ---- rename ----
  sec('rename：强制改名');
  const newName = '夜鹰联运甲队';
  const rename = await opsApi('POST', `/games/${GAME}/players/${pidA}/rename`, {
    body: { name: newName, reason: 'DS-462 回路核对' },
  });
  check('rename 请求成功', rename.status === 200 && rename.json?.ok === true,
    `status=${rename.status} ${rename.text}`);
  const meA1 = await meOf(pa.cookie);
  eq('玩家侧 companyName 已更新', meA1.json?.companyName, newName);
  checkAudits('rename', 'player.rename', `player:${pidA}`);

  // ---- ban / unban ----
  sec('ban / unban：封禁生效与恢复');
  const ban = await opsApi('POST', `/games/${GAME}/players/${pidA}/ban`, {
    body: { reason: 'DS-462 回路核对' },
  });
  check('ban 请求成功', ban.status === 200 && ban.json?.ok === true,
    `status=${ban.status} ${ban.text}`);
  const meA2 = await meOf(pa.cookie);
  eq('封禁后旧会话请求被拒（401）', meA2.status, 401);
  eq('封禁期间恢复码登录被拒（401）', (await recoverLogin(pa.recoveryCode)).status, 401);
  eq('sim 库 players.banned = true', simSql(`SELECT banned FROM players WHERE id = ${pidA}`), 't');
  checkAudits('ban', 'player.ban', `player:${pidA}`);

  const unban = await opsApi('POST', `/games/${GAME}/players/${pidA}/unban`, {
    body: { reason: 'DS-462 回路核对' },
  });
  check('unban 请求成功', unban.status === 200 && unban.json?.ok === true,
    `status=${unban.status} ${unban.text}`);
  const rec = await recoverLogin(pa.recoveryCode);
  eq('解封后恢复码登录恢复（204）', rec.status, 204);
  if (rec.status === 204) {
    const setCookie = rec.resp.headers.getSetCookie().find((c) => c.startsWith('__Host-sid='));
    // 封禁时旧会话已被清掉：后续玩家 A 的断言一律用恢复码换到的新会话
    pa.cookie = setCookie.split(';')[0];
    const meA3 = await meOf(pa.cookie);
    eq('新会话 /api/me 恢复（200）', meA3.status, 200);
  }
  eq('sim 库 players.banned = false', simSql(`SELECT banned FROM players WHERE id = ${pidA}`), 'f');
  checkAudits('unban', 'player.unban', `player:${pidA}`);

  // ---- walkthrough 夜晚 + restore（玩家 B）----
  sec('restore：真实走一晚后回档');
  const simVersion = meB0.json.simVersion;
  const start = await playerApi('POST', '/api/daijia/run/start', {
    body: { simVersion },
    cookie: pb.cookie,
  });
  check('run/start 成功', start.status === 200, `status=${start.status} ${start.text}`);
  const nightId = start.json?.nightId;
  check('拿到 nightId', typeof nightId === 'number', `nightId=${nightId}`);
  const finish = await playerApi('POST', '/api/daijia/run/finish', {
    body: { nightId, inputLog: [], checkpoints: [] },
    cookie: pb.cookie,
  });
  check('run/finish 成功', finish.status === 200, `status=${finish.status} ${finish.text}`);
  const meB2 = await meOf(pb.cookie);
  const dayAfter = meB2.json.state.day;
  check('夜晚结算后天数前进或状态变化', dayAfter !== dayBefore,
    `day ${dayBefore} -> ${dayAfter}`);

  const preview = await opsApi('POST', `/games/${GAME}/players/${pidB}/restore/preview`, {
    body: { nightId },
  });
  check('restore 预览成功', preview.status === 200, `status=${preview.status} ${preview.text}`);
  if (preview.status === 200) {
    check('预览 voidedNights >= 1', preview.json.voidedNights >= 1,
      `voidedNights=${preview.json.voidedNights}`);
    eq('预览回档后天数 = 夜晚开始前', preview.json.saveSummaryAfter?.day, dayBefore);
  }
  const restore = await opsApi('POST', `/games/${GAME}/players/${pidB}/restore`, {
    body: { nightId },
  });
  check('restore 执行成功', restore.status === 200 && restore.json?.applied === true,
    `status=${restore.status} ${restore.text}`);
  const meB3 = await meOf(pb.cookie);
  eq('玩家侧存档已回滚（day 回到夜晚前）', meB3.json.state.day, dayBefore);
  eq('sim 库该夜晚 runs 置 voided',
    simSql(`SELECT status FROM runs WHERE id = ${nightId}`), 'voided');
  checkAudits('restore', 'player.restoreSnapshot', `player:${pidB}`);

  // ---- ops_config 三键 ----
  sec('ops_config：notice / blockedWords / maintenance');
  const cfg0 = await opsApi('GET', `/games/${GAME}/ops-config`);
  check('GET ops-config 成功', cfg0.status === 200, `status=${cfg0.status}`);
  const noticeVer = cfg0.json?.notice?.version ?? 0;
  const wordsVer = cfg0.json?.blockedWords?.version ?? 0;
  const maintVer = cfg0.json?.maintenance?.version ?? 0;

  // notice：下发 → 玩家 /api/me 可见
  const noticeText = `联调公告：DS-462 于 ${new Date().toISOString()} 下发`;
  const noticeId = `verify-gm-${Date.now()}`;
  const putNotice = await opsApi('PUT', `/games/${GAME}/ops-config/notice`, {
    body: { value: { id: noticeId, text: noticeText, until: null }, expectVersion: noticeVer },
  });
  check('下发 notice 成功', putNotice.status === 200, `status=${putNotice.status} ${putNotice.text}`);
  const meA4 = await meOf(pa.cookie);
  eq('玩家侧 /api/me 返回公告文本', meA4.json?.notice?.text, noticeText);
  eq('玩家侧公告 id 一致', meA4.json?.notice?.id, noticeId);
  checkAudits('notice 下发', 'opsConfig.set', 'ops_config:notice', 'opsConfig:notice');

  // blockedWords：下发 → 公司名被拦
  const badWord = '禁词校验XQ';
  const putWords = await opsApi('PUT', `/games/${GAME}/ops-config/blockedWords`, {
    body: {
      value: { words: ['官方', '客服', '管理员', 'admin', 'official', badWord] },
      expectVersion: wordsVer,
    },
  });
  check('下发 blockedWords 成功', putWords.status === 200,
    `status=${putWords.status} ${putWords.text}`);
  const badName = await playerApi('POST', '/api/name', {
    body: { name: `${badWord}车队` },
    cookie: pa.cookie,
  });
  eq('含屏蔽词的公司名被拦（400 bad_name）', badName.status, 400);
  eq('错误码 bad_name', badName.json?.error, 'bad_name');
  const goodName = await playerApi('POST', '/api/name', {
    body: { name: '夜鹰联运甲乙' },
    cookie: pa.cookie,
  });
  check('不含屏蔽词的公司名仍可用', goodName.status !== 400 || goodName.json?.error !== 'bad_name',
    `status=${goodName.status} ${goodName.text}`);
  checkAudits('blockedWords 下发', 'opsConfig.set', 'ops_config:blockedWords', 'opsConfig:blockedWords');

  // maintenance：下发 → 玩家写请求被拦、读请求正常
  const maintText = '联调维护中（DS-462）';
  const putMaint = await opsApi('PUT', `/games/${GAME}/ops-config/maintenance`, {
    body: { value: { on: true, until: Date.now() + 10 * 60_000, text: maintText }, expectVersion: maintVer },
  });
  check('下发 maintenance(on) 成功', putMaint.status === 200,
    `status=${putMaint.status} ${putMaint.text}`);
  const blockedWrite = await playerApi('POST', '/api/name', {
    body: { name: '夜鹰联运丙队' },
    cookie: pa.cookie,
  });
  eq('维护中玩家写请求被拦（503）', blockedWrite.status, 503);
  eq('错误码 maintenance', blockedWrite.json?.error, 'maintenance');
  eq('维护文案透传', blockedWrite.json?.text, maintText);
  const meA5 = await meOf(pa.cookie);
  eq('维护中读请求 /api/me 仍可用（200）', meA5.status, 200);
  eq('玩家侧可见维护信息', meA5.json?.maintenance?.text, maintText);
  checkAudits('maintenance 下发', 'opsConfig.set', 'ops_config:maintenance', 'opsConfig:maintenance');

  // 收尾：关维护、还原屏蔽词，避免影响环境里的后续操作
  const cfg1 = await opsApi('GET', `/games/${GAME}/ops-config`);
  await opsApi('PUT', `/games/${GAME}/ops-config/maintenance`, {
    body: { value: { on: false, until: null, text: '' }, expectVersion: cfg1.json.maintenance.version },
  });
  await opsApi('PUT', `/games/${GAME}/ops-config/blockedWords`, {
    body: {
      value: { words: ['官方', '客服', '管理员', 'admin', 'official'] },
      expectVersion: cfg1.json.blockedWords.version,
    },
  });
  const afterCleanup = await playerApi('POST', '/api/name', {
    body: { name: '夜鹰联运甲队' },
    cookie: pa.cookie,
  });
  check('清理后玩家写请求恢复', afterCleanup.status !== 503, `status=${afterCleanup.status}`);

  // ---- 汇总 ----
  const failed = results.filter((r) => !r.ok);
  console.log(`\n======== 共 ${results.length} 项，通过 ${results.length - failed.length}，失败 ${failed.length} ========`);
  if (failed.length) {
    console.log('失败项：');
    for (const f of failed) console.log(`  [${f.section}] ${f.name}`);
    console.log('\nFAIL');
    process.exit(1);
  }
  console.log('PASS');
  process.exit(0);
}

main().catch((err) => {
  console.error(`\n脚本异常中断：${err?.stack || err}`);
  console.log('FAIL');
  process.exit(1);
});
