// 对接清单的签名示例：复算 driver-app.md 里的两个例子。
// 运行：node docs/integration/sign-example.mjs
// 只用 Node 内置的 crypto，没有依赖。全部密钥都是示例用的，不能用于生产。

import { createHmac, createPublicKey, createSign, createVerify, generateKeyPairSync, randomUUID } from 'node:crypto';

const b64url = (buf) => Buffer.from(buf).toString('base64url');
const fromB64url = (s) => Buffer.from(s, 'base64url');

// ---------- 1. 免登票据（JWT, ES256）----------

// 司机端后台持有私钥，游戏后台只持有公钥。这里生成一把临时密钥代替司机端后台。
const { privateKey, publicKey } = generateKeyPairSync('ec', { namedCurve: 'P-256' });
const KID = 'drv-2026-11';
// 游戏后台配置里的公钥（JWK 形式），带 kid。轮换时同时放新旧两把。
const publicKeys = { [KID]: publicKey.export({ format: 'jwk' }) };

// 司机端后台签发票据（这一段由司机端实现，这里只为演示格式）
function issueTicket({ sub, city, now = Math.floor(Date.now() / 1000) }) {
  const header = { alg: 'ES256', typ: 'JWT', kid: KID };
  const payload = { sub, city, aud: 'daijia-game', jti: randomUUID(), iat: now, exp: now + 60 };
  const signingInput = `${b64url(JSON.stringify(header))}.${b64url(JSON.stringify(payload))}`;
  const sig = createSign('SHA256')
    .update(signingInput)
    .sign({ key: privateKey, dsaEncoding: 'ieee-p1363' }); // JOSE 要求 r||s 的原始格式
  return `${signingInput}.${b64url(sig)}`;
}

// 游戏后台验签（规则见 driver-app.md 第 1 节）。返回 payload，失败抛错。
const SKEW = 30;
function verifyTicket(token, { keys = publicKeys, aud = 'daijia-game', now = Math.floor(Date.now() / 1000) } = {}) {
  const parts = token.split('.');
  if (parts.length !== 3) throw new Error('malformed');
  const [h, p, s] = parts;
  const header = JSON.parse(fromB64url(h).toString('utf8'));
  if (header.alg !== 'ES256') throw new Error('alg_not_allowed');
  const jwk = keys[header.kid];
  if (!jwk) throw new Error('unknown_kid');
  const ok = createVerify('SHA256')
    .update(`${h}.${p}`)
    .verify({ key: createPublicKey({ key: jwk, format: 'jwk' }), dsaEncoding: 'ieee-p1363' }, fromB64url(s));
  if (!ok) throw new Error('bad_signature');
  const payload = JSON.parse(fromB64url(p).toString('utf8'));
  if (payload.aud !== aud) throw new Error('bad_aud');
  if (payload.exp + SKEW < now) throw new Error('expired');
  if (typeof payload.jti !== 'string' || !payload.jti) throw new Error('no_jti');
  return payload; // 调用方还要把 jti 插入 used_tickets，冲突即拒绝
}

const ticket = issueTicket({ sub: 'drv_10086', city: 'SZ' });
const claims = verifyTicket(ticket);
console.log('ticket claims:', claims);
if (claims.sub !== 'drv_10086' || claims.city !== 'SZ') throw new Error('ticket round-trip failed');

// 篡改、换算法、过期都要被拒绝
const [h, p, s] = ticket.split('.');
const tampered = `${h}.${b64url(JSON.stringify({ ...claims, sub: 'drv_999' }))}.${s}`;
for (const [name, t, opts] of [
  ['tampered payload', tampered, {}],
  ['wrong aud', ticket, { aud: 'other' }],
  ['expired', ticket, { now: claims.exp + SKEW + 1 }],
]) {
  try { verifyTicket(t, opts); throw new Error(`should reject: ${name}`); }
  catch (e) { if (String(e.message).startsWith('should')) throw e; console.log(`rejected ${name}: ${e.message}`); }
}

// ---------- 2. 司机端回调签名（HMAC-SHA256）----------
// 用于 /api/admin/revoke、/api/admin/busy、/api/admin/order-done。
// 共享密钥由两边在部署时通过安全渠道交换，不写进文档或仓库。
// 下面的 EXAMPLE_SECRET 只用于复算文档里的示例值。

const EXAMPLE_SECRET = 'example-only-not-a-real-secret';
function adminSig({ secret, ts, method, path, body }) {
  return createHmac('sha256', secret).update(`${ts}\n${method}\n${path}\n${body}`).digest('hex');
}

const sample = {
  secret: EXAMPLE_SECRET,
  ts: 1795046400,
  method: 'POST',
  path: '/api/admin/busy',
  body: '{"driverId":"drv_10086","busy":true}',
};
const sig = adminSig(sample);
console.log('x-ts:', sample.ts);
console.log('x-sig:', sig);
// driver-app.md 里示例的 x-sig，脚本必须复算出同一个值
const EXPECTED = 'acdd3b9977f0179f1e276329d28bde856bce8f10b2a641cc857cdc8feabba9c8';
if (sig !== EXPECTED) throw new Error('hmac mismatch');

// 服务端校验：时间差超过 60 秒拒绝；签名不同（含篡改请求体）拒绝。
function checkAdmin({ secret, ts, method, path, body, sigHeader, now }) {
  if (Math.abs(now - Number(ts)) > 60) throw new Error('stale');
  const want = adminSig({ secret, ts, method, path, body });
  if (want.length !== sigHeader.length || want !== sigHeader) throw new Error('bad_sig');
  return true;
}
checkAdmin({ ...sample, sigHeader: sig, now: sample.ts + 5 });
try { checkAdmin({ ...sample, body: '{"driverId":"drv_999","busy":true}', sigHeader: sig, now: sample.ts }); throw new Error('should reject tampered body'); }
catch (e) { if (String(e.message).startsWith('should')) throw e; console.log('rejected tampered body:', e.message); }

console.log('OK');
