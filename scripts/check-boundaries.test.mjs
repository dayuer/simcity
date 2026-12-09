// 用法：node --test scripts/check-boundaries.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { checkLayer, checkWeb, gamesOf } from './check-boundaries.mjs';

function fixture(files) {
  const root = mkdtempSync(join(tmpdir(), 'bound-'));
  for (const [path, text] of Object.entries(files)) {
    const full = join(root, path);
    mkdirSync(join(full, '..'), { recursive: true });
    writeFileSync(full, text);
  }
  return root;
}

const layer = { name: 'city', dir: 'platform/crates/city', forbidCrates: ['daijia'] };

test('干净的层没有问题', () => {
  const root = fixture({
    'platform/crates/city/Cargo.toml': '[dependencies]\nsimcore = { path = "../simcore" }\n',
    'platform/crates/city/src/lib.rs': '//! 江城地图\npub const MAP_W: u32 = 57;\n',
  });
  assert.deepEqual(checkLayer(root, layer), []);
});

test('依赖了剧本 crate 要报', () => {
  const root = fixture({
    'platform/crates/city/Cargo.toml': '[dependencies]\ndaijia = { path = "../daijia" }\n',
    'platform/crates/city/src/lib.rs': '',
  });
  const errs = checkLayer(root, layer);
  assert.equal(errs.length, 1);
  assert.match(errs[0], /Cargo\.toml.*daijia/);
});

test('代码里引用剧本 crate 要报', () => {
  const root = fixture({
    'platform/crates/city/Cargo.toml': '',
    'platform/crates/city/src/lib.rs': 'use daijia::State;\n',
  });
  assert.match(checkLayer(root, layer)[0], /lib\.rs:1.*daijia::/);
});

test('业务词要报，注释里也算', () => {
  const root = fixture({
    'platform/crates/city/Cargo.toml': '',
    'platform/crates/city/src/lib.rs': 'pub const A: u8 = 1;\n// 司机从这里出发\n',
  });
  const errs = checkLayer(root, layer);
  assert.equal(errs.length, 1);
  assert.match(errs[0], /lib\.rs:2.*司机/);
});

// —— base 层：源码目录直接给，跳过 Cargo.toml（server crate 整体依赖 daijia，接线在 games/） ——

const baseLayer = {
  name: 'base',
  dir: 'apps/server/src/base',
  src: '.',
  forbidCrates: ['daijia', 'crate::games'],
  skipToml: true,
};

test('base 层源码目录直接给出，引用剧本要报', () => {
  const root = fixture({
    'apps/server/src/base/mod.rs': 'use daijia::State;\n',
  });
  const errs = checkLayer(root, baseLayer);
  assert.equal(errs.length, 1);
  assert.match(errs[0], /apps\/server\/src\/base\/mod\.rs:1.*不能引用 daijia::/);
});

test('base 层 crate::games 要报', () => {
  const root = fixture({
    'apps/server/src/base/mod.rs': 'use crate::games::registry::find();\n',
  });
  const errs = checkLayer(root, baseLayer);
  assert.equal(errs.length, 1);
  assert.match(errs[0], /mod\.rs:1.*crate::games/);
});

test('base 层注释里的业务词要报', () => {
  const root = fixture({
    'apps/server/src/base/mod.rs': 'pub const A: u8 = 1;\n// 司机从这里出发\n',
  });
  const errs = checkLayer(root, baseLayer);
  assert.equal(errs.length, 1);
  assert.match(errs[0], /mod\.rs:2.*司机/);
});

test('base 层 ts(as = "daijia::…") 要报', () => {
  const root = fixture({
    'apps/server/src/base/mod.rs': '#[derive(Serialize)]\n#[ts(as = "daijia::TSVec<u8>")]\npub v: u8,\n',
  });
  const errs = checkLayer(root, baseLayer);
  assert.equal(errs.length, 1);
  assert.match(errs[0], /mod\.rs:2.*daijia::/);
});

test('base 层引用 simcore 不报', () => {
  const root = fixture({
    'apps/server/src/base/mod.rs': 'use simcore::NightInput;\n',
  });
  assert.deepEqual(checkLayer(root, baseLayer), []);
});

test('base 层跳过 Cargo.toml 检查', () => {
  const root = fixture({
    'apps/server/src/base/Cargo.toml': '[dependencies]\ndaijia = { path = "../daijia" }\n',
    'apps/server/src/base/mod.rs': 'pub const A: u8 = 1;\n',
  });
  assert.deepEqual(checkLayer(root, baseLayer), []);
});

test('前端：干净的分层没有问题', () => {
  const root = fixture({
    'platform/web/src/ui/a.ts': 'import { b } from "../gfx/b";\n',
    'platform/web/src/gfx/b.ts': 'export const b = 1;\n',
    'apps/web/src/home/games.ts': 'import { meta } from "../../../../games/daijia/web/meta";\n',
    'games/daijia/web/meta.ts': 'export const meta = { title: "代驾" };\n',
    'games/daijia/web/x.ts': 'import { b } from "../../../platform/web/src/gfx/b";\n// 司机\n',
  });
  assert.deepEqual(checkWeb(root), []);
});

test('前端：共享层引用副本、出现业务词都要报', () => {
  const root = fixture({
    'platform/web/src/ui/a.ts': 'import { x } from "../../../../games/daijia/web/x";\n// 订单气泡\n',
    'games/daijia/web/x.ts': '',
  });
  const errs = checkWeb(root);
  assert.equal(errs.length, 2);
  assert.match(errs[0], /ui\/a\.ts:1.*副本/);
  assert.match(errs[1], /ui\/a\.ts:2.*订单/);
});

test('前端：首页只能引副本的 meta，副本之间互不引用，副本不能引 apps', () => {
  const root = fixture({
    'apps/web/src/home/games.ts': 'import { x } from "../../../../games/daijia/web/x";\n',
    'games/waimai/web/y.ts': 'import { x } from "../../daijia/web/x";\nimport { h } from "../../../apps/web/src/home/games";\n',
    'games/daijia/web/x.ts': '',
  });
  const errs = checkWeb(root);
  assert.equal(errs.length, 3);
  assert.ok(errs.some((e) => /home\/games\.ts.*meta/.test(e)));
  assert.ok(errs.some((e) => /waimai.*不能引用副本 daijia/.test(e)));
  assert.ok(errs.some((e) => /waimai.*不能引用 apps/.test(e)));
});

test('副本自动发现：games/ 下新目录无需登记', () => {
  const root = fixture({ 'games/a/crate/Cargo.toml': '', 'games/b/crate/Cargo.toml': '' });
  assert.deepEqual(gamesOf(root), ['a', 'b']);
});
