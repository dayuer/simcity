#!/usr/bin/env node
// 分层边界检查（规格 docs/superpowers/specs/2026-12-10-monorepo-layout-design.md）。
// 依赖方向 apps → games → platform：platform 不能引用任何副本，也不能出现业务词；副本之间互不引用。
// 副本 = games/<id>/ 目录，自动发现，新增副本不用改这个脚本。
import { readdirSync, readFileSync, existsSync, statSync } from 'node:fs';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

/** 副本 id：games/ 下的目录名（crate 名与目录名一致）。 */
export function gamesOf(root) {
  const dir = join(root, 'games');
  return existsSync(dir) ? readdirSync(dir).filter((n) => statSync(join(dir, n)).isDirectory()).sort() : [];
}

/** 底座层和城市层里不许出现的业务词。 */
export const BUSINESS_WORDS = [
  '司机', '骑手', '订单', '派单', '接单', '抢单', '商户', '商家', '乘客', '客人',
  '代驾', '外卖', '快递', '网约车', '团购', '团长', '夜班', '运力',
];

/** 要检查的层：dir 相对仓库根目录，forbidCrates 是这一层不许依赖的 crate。
 * src 是源码目录（相对 dir，默认 'src'，层不是 crate 时直接给源码目录 '.'）；
 * skipToml 用于挂在别的 crate 里的层，Cargo.toml 由宿主 crate 自己负责。 */
export function layersOf(root) {
  const games = gamesOf(root);
  return [
    { name: 'simcore', dir: 'platform/crates/simcore', forbidCrates: [...games, 'city'] },
    { name: 'city', dir: 'platform/crates/city', forbidCrates: [...games] },
    // server crate 整体依赖各副本（接线在 games/），Cargo.toml 不查；只查 src/base 源码。
    { name: 'base', dir: 'apps/server/src/base', src: '.',
      forbidCrates: [...games, 'crate::games'], skipToml: true },
    // 运营中台：不依赖任何副本 crate，游戏差异只来自 GM 清单（只查依赖，不查业务词：中台的注释和示例里会提到具体游戏）
    { name: 'ops-hub', dir: 'ops/hub', forbidCrates: [...games], skipWords: true },
    { name: 'ops-protocol', dir: 'ops/protocol', forbidCrates: [...games], skipWords: true },
  ];
}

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
      for (const w of layer.skipWords ? [] : BUSINESS_WORDS) {
        if (line.includes(w)) errs.push(`${at} ${layer.name} 出现业务词「${w}」`);
      }
    });
  }
  return errs;
}

/** 副本之间互不引用（Rust）。 */
export function checkGames(root) {
  const errs = [];
  const games = gamesOf(root);
  for (const g of games) {
    const others = games.filter((x) => x !== g);
    errs.push(...checkLayer(root, { name: g, dir: `games/${g}/crate`, forbidCrates: others })
      .filter((e) => !e.includes('业务词')));
  }
  return errs;
}

/**
 * 前端的层（路径相对仓库根目录）。共享层（platform/web/src）不许引用副本目录、首页和 apps，也不许出现业务词；
 * 首页（apps/web/src/home）只许引用各副本的 meta.ts；副本（games/<id>/web）之间互不引用，也不引用 apps。
 */
export const WEB_SHARED = ['base', 'platform', 'ui', 'gfx', 'audio', 'city'].map((n) => `platform/web/src/${n}`);
export const WEB_HOME = 'apps/web/src/home';
const WEB_APPS = 'apps';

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

/** 这个路径属于哪个副本（games/<id>/ 下），不在副本目录里返回 null。 */
function gameOf(path) {
  return path.startsWith('games/') ? path.split('/')[1] : null;
}

const under = (path, dir) => path === dir || path.startsWith(dir + '/');

/** 前端边界检查，返回问题列表。 */
export function checkWeb(root) {
  const errs = [];
  const scan = (kind, files) => {
    for (const file of files) {
      const rel = relative(root, file).split(sep).join('/');
      const text = readFileSync(file, 'utf8');
      const me = kind === 'game' ? gameOf(rel) : null;
      for (const { line, target } of importsOf(root, file, text)) {
        const at = `${rel}:${line}`;
        const g = gameOf(target);
        if (kind === 'shared') {
          if (g) errs.push(`${at} 共享层不能引用副本 ${target}`);
          else if (under(target, WEB_HOME)) errs.push(`${at} 共享层不能引用首页 ${target}`);
          else if (under(target, WEB_APPS)) errs.push(`${at} 共享层不能引用 apps ${target}`);
        } else if (kind === 'home') {
          if (g && !/^games\/[^/]+\/web\/meta(\.ts)?$/.test(target)) errs.push(`${at} 首页只能引用副本的 meta.ts，不能引用 ${target}`);
        } else if (kind === 'game') {
          if (g && g !== me) errs.push(`${at} 副本 ${me} 不能引用副本 ${g}`);
          else if (under(target, WEB_APPS)) errs.push(`${at} 副本 ${me} 不能引用 apps ${target}`);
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
  scan('game', gamesOf(root).flatMap((g) => walkTs(join(root, 'games', g, 'web'))));
  return errs;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const repo = fileURLToPath(new URL('..', import.meta.url));
  const errs = [...layersOf(repo).flatMap((l) => checkLayer(repo, l)), ...checkGames(repo), ...checkWeb(repo)];
  if (errs.length) {
    console.error(errs.join('\n'));
    console.error(`\n边界检查：${errs.length} 处问题`);
    process.exit(1);
  }
  console.log('边界检查：通过');
}
