#!/usr/bin/env node
// 分层边界检查（规格 2026-11-30-o2o-multi-game-architecture-design.md §3）。
// 底座层和城市层不能引用任何剧本，也不能出现业务词。剧本之间互不引用。
// 1b 把服务端的目录加进 LAYERS；前端（apps/web/src、apps/minigame）见 WEB_LAYERS。
import { readdirSync, readFileSync, existsSync, statSync } from 'node:fs';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

/** 剧本 crate 名。新剧本在这里登记。 */
export const GAMES = ['daijia'];

/** 底座层和城市层里不许出现的业务词。 */
export const BUSINESS_WORDS = [
  '司机', '骑手', '订单', '派单', '接单', '抢单', '商户', '商家', '乘客', '客人',
  '代驾', '外卖', '快递', '网约车', '团购', '团长', '夜班', '运力',
];

/** 要检查的层：dir 相对仓库根目录下的 server/，forbidCrates 是这一层不许依赖的 crate。
 * src 是源码目录（相对 dir，默认 'src'，层不是 crate 时直接给源码目录 '.'）；
 * skipToml 用于挂在别的 crate 里的层，Cargo.toml 由宿主 crate 自己负责。 */
export const LAYERS = [
  { name: 'simcore', dir: 'crates/simcore', forbidCrates: [...GAMES, 'city'] },
  { name: 'city', dir: 'crates/city', forbidCrates: [...GAMES] },
  // server crate 整体依赖 daijia（接线在 games/），Cargo.toml 不查；只查 src/base 源码。
  { name: 'base', dir: 'crates/server/src/base', src: '.',
    forbidCrates: [...GAMES, 'crate::games'], skipToml: true },
];

function walk(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir).flatMap((name) => {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) return name === 'target' ? [] : walk(full);
    return name.endsWith('.rs') ? [full] : [];
  });
}

/** 检查一层，返回问题列表（每条一行，带文件和行号）。 */
export function checkLayer(root, layer) {
  const errs = [];
  const base = join(root, layer.dir);
  if (!layer.skipToml) {
    const toml = join(base, 'Cargo.toml');
    if (existsSync(toml)) {
      readFileSync(toml, 'utf8').split('\n').forEach((line, i) => {
        for (const c of layer.forbidCrates) {
          if (new RegExp(`^\\s*${c}\\s*=`).test(line)) {
            errs.push(`${relative(root, toml)}:${i + 1} ${layer.name} 不能依赖 ${c}`);
          }
        }
      });
    }
  }
  for (const file of walk(join(base, layer.src ?? 'src'))) {
    readFileSync(file, 'utf8').split('\n').forEach((line, i) => {
      const at = `${relative(root, file)}:${i + 1}`;
      for (const c of layer.forbidCrates) {
        if (new RegExp(`\\b${c}::`).test(line)) errs.push(`${at} ${layer.name} 不能引用 ${c}::`);
      }
      for (const w of BUSINESS_WORDS) {
        if (line.includes(w)) errs.push(`${at} ${layer.name} 出现业务词「${w}」`);
      }
    });
  }
  return errs;
}

/** 剧本之间互不引用。 */
export function checkGames(root) {
  const errs = [];
  for (const g of GAMES) {
    const others = GAMES.filter((x) => x !== g);
    errs.push(...checkLayer(root, { name: g, dir: `crates/${g}`, forbidCrates: others })
      .filter((e) => !e.includes('业务词')));
  }
  return errs;
}

/**
 * 前端的层（路径相对仓库根目录）。共享层不许引用任何剧本目录和首页，也不许出现业务词；
 * 首页只许引用各剧本的 meta.ts；剧本之间互不引用。小游戏的壳（apps/minigame/src 除 games/）和
 * 主包入口按共享层算；apps/minigame/src/games/<id>/ 按剧本算。
 */
export const WEB_SHARED = [
  'apps/web/src/base', 'apps/web/src/platform', 'apps/web/src/ui', 'apps/web/src/gfx',
  'apps/web/src/audio', 'apps/web/src/city',
];
export const WEB_HOME = 'apps/web/src/home';
const WEB_GAME_ROOTS = ['apps/web/src/games', 'apps/minigame/src/games'];
const MINI_SHELL = ['apps/minigame/src', 'apps/minigame/entry.ts'];

function walkTs(path) {
  if (!existsSync(path)) return [];
  if (!statSync(path).isDirectory()) return path.endsWith('.ts') ? [path] : [];
  return readdirSync(path).flatMap((name) => {
    const full = join(path, name);
    if (statSync(full).isDirectory()) return name === 'node_modules' || name === 'wasm' || name === 'gen' ? [] : walkTs(full);
    return name.endsWith('.ts') ? [full] : [];
  });
}

/** 文件里的相对 import（含动态 import），解析成相对仓库根目录的路径。 */
function importsOf(root, file, text) {
  const out = [];
  const re = /(?:from\s*|import\s*\(\s*|import\s+)(["'])(\.{1,2}\/[^"']*)\1/g;
  text.split('\n').forEach((line, i) => {
    for (const m of line.matchAll(re)) out.push({ line: i + 1, target: relative(root, resolve(dirname(file), m[2])).split(sep).join('/') });
  });
  return out;
}

/** 这个路径属于哪个剧本（不在剧本目录里返回 null）。 */
function gameOf(path) {
  for (const r of WEB_GAME_ROOTS) {
    if (path.startsWith(r + '/')) return path.slice(r.length + 1).split('/')[0];
  }
  return null;
}

const under = (path, dir) => path === dir || path.startsWith(dir + '/');

/** 前端边界检查，返回问题列表。 */
export function checkWeb(root) {
  const errs = [];
  const scan = (kind, files) => {
    for (const file of files) {
      const rel = relative(root, file).split(sep).join('/');
      if (kind === 'shell' && rel.startsWith('apps/minigame/src/games/')) continue;
      const text = readFileSync(file, 'utf8');
      const me = kind === 'game' ? gameOf(rel) : null;
      for (const { line, target } of importsOf(root, file, text)) {
        const at = `${rel}:${line}`;
        const g = gameOf(target);
        if (kind === 'shared' || kind === 'shell') {
          if (g) errs.push(`${at} 共享层不能引用剧本 ${target}`);
          else if (under(target, WEB_HOME) && kind === 'shared') errs.push(`${at} 共享层不能引用首页 ${target}`);
        } else if (kind === 'home') {
          if (g && !/^apps\/web\/src\/games\/[^/]+\/meta(\.ts)?$/.test(target)) errs.push(`${at} 首页只能引用剧本的 meta.ts，不能引用 ${target}`);
        } else if (kind === 'game') {
          if (g && g !== me) errs.push(`${at} 剧本 ${me} 不能引用剧本 ${g}`);
        }
      }
      if (kind !== 'game') {
        text.split('\n').forEach((line, i) => {
          for (const w of BUSINESS_WORDS) if (line.includes(w)) errs.push(`${rel}:${i + 1} 出现业务词「${w}」`);
        });
      }
    }
  };
  scan('shared', WEB_SHARED.flatMap((d) => walkTs(join(root, d))));
  scan('home', walkTs(join(root, WEB_HOME)));
  scan('shell', MINI_SHELL.flatMap((d) => walkTs(join(root, d))));
  scan('game', WEB_GAME_ROOTS.flatMap((d) => walkTs(join(root, d))));
  return errs;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const repo = fileURLToPath(new URL('..', import.meta.url));
  const root = join(repo, 'server');
  const errs = [...LAYERS.flatMap((l) => checkLayer(root, l)), ...checkGames(root), ...checkWeb(repo)];
  if (errs.length) {
    console.error(errs.join('\n'));
    console.error(`\n边界检查：${errs.length} 处问题`);
    process.exit(1);
  }
  console.log('边界检查：通过');
}
