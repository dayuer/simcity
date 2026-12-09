// 用法：node --test scripts/check-boundaries.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { checkLayer, checkWeb } from './check-boundaries.mjs';

function fixture(files) {
  const root = mkdtempSync(join(tmpdir(), 'bound-'));
  for (const [path, text] of Object.entries(files)) {
    const full = join(root, path);
    mkdirSync(join(full, '..'), { recursive: true });
    writeFileSync(full, text);
  }
  return root;
}

const layer = { name: 'city', dir: 'crates/city', forbidCrates: ['daijia'] };

test('干净的层没有问题', () => {
  const root = fixture({
    'crates/city/Cargo.toml': '[dependencies]\nsimcore = { path = "../simcore" }\n',
    'crates/city/src/lib.rs': '//! 江城地图\npub const MAP_W: u32 = 57;\n',
  });
  assert.deepEqual(checkLayer(root, layer), []);
});

test('依赖了剧本 crate 要报', () => {
  const root = fixture({
    'crates/city/Cargo.toml': '[dependencies]\ndaijia = { path = "../daijia" }\n',
    'crates/city/src/lib.rs': '',
  });
  const errs = checkLayer(root, layer);
  assert.equal(errs.length, 1);
  assert.match(errs[0], /Cargo\.toml.*daijia/);
});

test('代码里引用剧本 crate 要报', () => {
  const root = fixture({
    'crates/city/Cargo.toml': '',
    'crates/city/src/lib.rs': 'use daijia::State;\n',
  });
  assert.match(checkLayer(root, layer)[0], /lib\.rs:1.*daijia::/);
});

test('业务词要报，注释里也算', () => {
  const root = fixture({
    'crates/city/Cargo.toml': '',
    'crates/city/src/lib.rs': 'pub const A: u8 = 1;\n// 司机从这里出发\n',
  });
  const errs = checkLayer(root, layer);
  assert.equal(errs.length, 1);
  assert.match(errs[0], /lib\.rs:2.*司机/);
});

// —— base 层：源码目录直接给，跳过 Cargo.toml（server crate 整体依赖 daijia，接线在 games/） ——

const baseLayer = {
  name: 'base',
  dir: 'crates/server/src/base',
  src: '.',
  forbidCrates: ['daijia', 'crate::games'],
  skipToml: true,
};

test('base 层源码目录直接给出，引用剧本要报', () => {
  const root = fixture({
    'crates/server/src/base/mod.rs': 'use daijia::State;\n',
  });
  const errs = checkLayer(root, baseLayer);
  assert.equal(errs.length, 1);
  assert.match(errs[0], /crates\/server\/src\/base\/mod\.rs:1.*不能引用 daijia::/);
});

test('base 层 crate::games 要报', () => {
  const root = fixture({
    'crates/server/src/base/mod.rs': 'use crate::games::registry::find();\n',
  });
  const errs = checkLayer(root, baseLayer);
  assert.equal(errs.length, 1);
  assert.match(errs[0], /mod\.rs:1.*crate::games/);
});

test('base 层注释里的业务词要报', () => {
  const root = fixture({
    'crates/server/src/base/mod.rs': 'pub const A: u8 = 1;\n// 司机从这里出发\n',
  });
  const errs = checkLayer(root, baseLayer);
  assert.equal(errs.length, 1);
  assert.match(errs[0], /mod\.rs:2.*司机/);
});

test('base 层 ts(as = "daijia::…") 要报', () => {
  const root = fixture({
    'crates/server/src/base/mod.rs': '#[derive(Serialize)]\n#[ts(as = "daijia::TSVec<u8>")]\npub v: u8,\n',
  });
  const errs = checkLayer(root, baseLayer);
  assert.equal(errs.length, 1);
  assert.match(errs[0], /mod\.rs:2.*daijia::/);
});

test('base 层引用 simcore 不报', () => {
  const root = fixture({
    'crates/server/src/base/mod.rs': 'use simcore::NightInput;\n',
  });
  assert.deepEqual(checkLayer(root, baseLayer), []);
});

test('base 层跳过 Cargo.toml 检查', () => {
  const root = fixture({
    'crates/server/src/base/Cargo.toml': '[dependencies]\ndaijia = { path = "../daijia" }\n',
    'crates/server/src/base/mod.rs': 'pub const A: u8 = 1;\n',
  });
  assert.deepEqual(checkLayer(root, baseLayer), []);
});

test('前端：干净的分层没有问题', () => {
  const root = fixture({
    'apps/web/src/ui/a.ts': 'import { b } from "../gfx/b";\n',
    'apps/web/src/gfx/b.ts': 'export const b = 1;\n',
    'apps/web/src/home/games.ts': 'import { meta } from "../games/daijia/meta";\n',
    'apps/web/src/games/daijia/meta.ts': 'export const meta = { title: "代驾" };\n',
    'apps/web/src/games/daijia/x.ts': 'import { b } from "../../gfx/b";\n// 司机\n',
    'apps/minigame/src/wxEnv.ts': 'import { GAMES } from "../../web/src/home/games";\n',
    'apps/minigame/src/games/daijia/entry.ts': 'import { x } from "../../../../web/src/games/daijia/x";\n',
  });
  assert.deepEqual(checkWeb(root), []);
});

test('前端：共享层引用剧本、出现业务词都要报', () => {
  const root = fixture({
    'apps/web/src/ui/a.ts': 'import { x } from "../games/daijia/x";\n// 订单气泡\n',
    'apps/web/src/games/daijia/x.ts': '',
  });
  const errs = checkWeb(root);
  assert.equal(errs.length, 2);
  assert.match(errs[0], /ui\/a\.ts:1.*剧本/);
  assert.match(errs[1], /ui\/a\.ts:2.*订单/);
});

test('前端：首页只能引剧本的 meta，剧本之间互不引用，小游戏壳不能引剧本', () => {
  const root = fixture({
    'apps/web/src/home/games.ts': 'import { x } from "../games/daijia/x";\n',
    'apps/web/src/games/waimai/y.ts': 'import { x } from "../daijia/x";\n',
    'apps/web/src/games/daijia/x.ts': '',
    'apps/minigame/entry.ts': 'import { x } from "../web/src/games/daijia/x";\n',
  });
  const errs = checkWeb(root);
  assert.equal(errs.length, 3);
  assert.ok(errs.some((e) => /home\/games\.ts.*meta/.test(e)));
  assert.ok(errs.some((e) => /waimai.*不能引用剧本 daijia/.test(e)));
  assert.ok(errs.some((e) => /minigame\/entry\.ts.*共享层不能引用剧本/.test(e)));
});
