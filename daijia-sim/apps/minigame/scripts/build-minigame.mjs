#!/usr/bin/env node
// 构建微信小游戏包 → apps/minigame/dist/（微信开发者工具直接打开这个目录）。
//
// 包结构（规格 2026-11-30-o2o-multi-game-architecture-design.md §6）：
//   主包     game.js（壳、江城、首页）、字体、game.json、project.config.json
//   分包     <剧本 id>/game.js（剧本界面）、<id>.js + <id>_bg.wasm.br（玩法内核）、images/（剧本素材）
//
//   1. 每个剧本的 mvp wasm：nightly + -Zbuild-std，连 std 一起按 target-cpu=mvp 重编（iOS 的 WXWebAssembly 不支持
//      multivalue / reference-types，stable 构建的 wasm 在真机上会 CompileError，见 proto/minigame-sim/README.md）
//   2. wasm-bindgen 胶水改写成 CommonJS（修内存视图判断、去 import.meta / fetch）
//   3. esbuild 先打剧本分包：引到共享层（platform / base / ui / gfx / city / audio / home、小游戏壳）的地方
//      不打进分包，改成读主包挂在 GameGlobal.__shared 上的同一份模块（单例只有一份：平台、字体、帧率上限……）
//   4. 再打主包：入口 + 分包用到的全部共享模块，启动时登记进 GameGlobal.__shared
//   5. wasm 压成 .wasm.br（玩法配置已编译进 wasm）；复制工程文件、字体和剧本素材
//   6. 校验包体：主包 ≤ 4MB，整包 ≤ 30MB（单个分包不限），单个 JS 文件 ≤ 2000KB（开发者工具会跳过更大的文件）
//
// nightly 工具链：本机装的是 `rustup toolchain list` 里的 nightly；构建时会把 rustc 版本打印出来。
// 需要：rustup toolchain install nightly --profile minimal --component rust-src --target wasm32-unknown-unknown
// 用法：node scripts/build-minigame.mjs [--skip-wasm]（--skip-wasm 复用上次编好的 target/minigame-mvp）
import { spawnSync } from "node:child_process";
import { brotliCompressSync, constants as zc } from "node:zlib";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { build as esbuild } from "esbuild";
import { toCommonJs } from "./minigame/glue.mjs";

const MINI = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const APPS = resolve(MINI, "..");
const ROOT = resolve(APPS, "..");
const SERVER = join(ROOT, "server"); // cargo 必须在 server/ 下跑（那里有 .cargo/config.toml 和 rust-toolchain.toml）
const OUT = join(MINI, "dist");
const TARGET_DIR = join(SERVER, "target", "minigame-mvp");
const BINDGEN_DIR = join(TARGET_DIR, "bindgen");
const skipWasm = process.argv.includes("--skip-wasm");
// 默认用本机的 nightly；要固定版本时设 MINIGAME_NIGHTLY=nightly-2026-11-20
const NIGHTLY = process.env.MINIGAME_NIGHTLY ?? "nightly";

/** 包体上限（微信小游戏分包规则：主包 4M、整包 30M、单个分包不限）。 */
export const LIMITS = { mainKB: 4 * 1024, totalKB: 30 * 1024, jsKB: 2000 };

/** 剧本分包。每个剧本：wasm crate 名、小游戏入口、要放进分包的素材（分包内路径 → 源文件）。 */
export const GAMES = [
  {
    id: "daijia",
    crate: "daijia",
    entry: join(MINI, "src/games/daijia/entry.ts"),
    assets: { "images/chaoji.png": join(MINI, "assets/chaoji.png") }, // 开屏标题「超级」书法笔刷图
  },
];

/** 共享层：主包里只放一份，分包引用时走 GameGlobal.__shared。 */
const SHARED_DIRS = ["platform", "base", "ui", "gfx", "city", "audio", "home"].map((d) => join(APPS, "web/src", d) + sep);
export function isShared(abs) {
  if (SHARED_DIRS.some((d) => abs.startsWith(d))) return true;
  if (abs === join(MINI, "textcodec.js")) return true;
  const shell = join(MINI, "src") + sep;
  return abs.startsWith(shell) && !abs.startsWith(join(shell, "games") + sep);
}

const run = (cmd, args, env = {}) => {
  const r = spawnSync(cmd, args, { cwd: SERVER, stdio: "inherit", env: { ...process.env, ...env } });
  if (r.status !== 0) throw new Error(`命令失败：${cmd} ${args.join(" ")}`);
};

const define = {
  __REPORT_URL__: JSON.stringify(process.env.MINIGAME_REPORT_URL ?? ""),
  __DPR_CAP__: String(Number(process.env.MINIGAME_DPR_CAP ?? 2)),
  __FPS_CAP__: String(Number(process.env.MINIGAME_FPS_CAP ?? 30)), // 默认限 30 帧：省电、少发热；要不限设 MINIGAME_FPS_CAP=0
  __AUTOSCROLL__: process.env.MINIGAME_AUTOSCROLL === "1" ? "true" : "false",
  __LOGIN__: process.env.MINIGAME_LOGIN === "1" ? "true" : "false",
  // 仅开发：把服务器地址和一个会话 token 编进包里，开发者工具里不用手动改本地存储（默认空，正式包不带）
  __API_BASE__: JSON.stringify(process.env.MINIGAME_API_BASE ?? ""),
  __DEV_TOKEN__: JSON.stringify(process.env.MINIGAME_DEV_TOKEN ?? ""),
  __EDGE_TEST__: process.env.MINIGAME_EDGE_TEST === "1" ? "true" : "false",
  // 仅开发：首页自动点这个剧本（开发者工具里免手点，自动化验证用）
  __AUTO_GAME__: JSON.stringify(process.env.MINIGAME_AUTO_GAME ?? ""),
};
const common = {
  bundle: true,
  format: "cjs",
  platform: "neutral",
  mainFields: ["module", "main"],
  target: "es2018",
  minify: true,
  define,
  legalComments: "none",
  logLevel: "warning",
};

if (!skipWasm) {
  const v = spawnSync("rustc", [`+${NIGHTLY}`, "--version"], { encoding: "utf8" });
  if (v.status !== 0) throw new Error("没有 nightly 工具链：rustup toolchain install nightly --profile minimal --component rust-src --target wasm32-unknown-unknown");
  console.log(`rustc ${v.stdout.trim()}`);
}
rmSync(OUT, { recursive: true, force: true });
mkdirSync(OUT, { recursive: true });

// 1–3. 每个剧本：mvp wasm、胶水、分包 JS
/** 分包实际用到的共享模块（相对 apps/ 的路径）。 */
const shared = new Set();
const bridge = {
  name: "shared-bridge",
  setup(b) {
    b.onResolve({ filter: /^\.\.?\// }, async (args) => {
      if (args.pluginData?.bridged) return undefined;
      const r = await b.resolve(args.path, { resolveDir: args.resolveDir, kind: args.kind, pluginData: { bridged: true } });
      if (r.errors.length || !isShared(r.path)) return r.errors.length ? { errors: r.errors } : undefined;
      const key = relative(APPS, r.path).split(sep).join("/");
      shared.add(key);
      return { path: key, namespace: "shared" };
    });
    b.onLoad({ filter: /.*/, namespace: "shared" }, (args) => ({
      contents: `var m = GameGlobal.__shared && GameGlobal.__shared[${JSON.stringify(args.path)}];\n` +
        `if (!m) throw new Error("主包没有登记共享模块 ${args.path}");\nmodule.exports = m;`,
      loader: "js",
    }));
  },
};

/** `import x from "…?raw"`（和网页端 vite 同一写法）：把文件原文作为字符串打进来。剧本配置原文就这样进分包。 */
const rawText = {
  name: "raw-text",
  setup(b) {
    b.onResolve({ filter: /\?raw$/ }, (args) => ({ path: resolve(args.resolveDir, args.path.slice(0, -"?raw".length)), namespace: "raw" }));
    b.onLoad({ filter: /.*/, namespace: "raw" }, (args) => ({ contents: readFileSync(args.path, "utf8"), loader: "text" }));
  },
};

for (const g of GAMES) {
  if (!skipWasm) {
    run(
      "cargo",
      [`+${NIGHTLY}`, "build", "--release", "--target", "wasm32-unknown-unknown", "-p", g.crate, "--lib", "-Zbuild-std=std,panic_abort"],
      { CARGO_TARGET_DIR: TARGET_DIR, RUSTFLAGS: "-C target-cpu=mvp" },
    );
    mkdirSync(BINDGEN_DIR, { recursive: true });
    run("wasm-bindgen", ["--target", "web", "--out-dir", BINDGEN_DIR, join(TARGET_DIR, "wasm32-unknown-unknown", "release", `${g.crate}.wasm`)]);
  }
  if (!existsSync(join(BINDGEN_DIR, `${g.crate}_bg.wasm`))) throw new Error(`找不到编好的 ${g.crate} mvp wasm，去掉 --skip-wasm 重来`);

  const dir = join(OUT, g.id);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, `${g.crate}.js`), toCommonJs(readFileSync(join(BINDGEN_DIR, `${g.crate}.js`), "utf8"), g.crate));
  const wasm = readFileSync(join(BINDGEN_DIR, `${g.crate}_bg.wasm`));
  writeFileSync(join(dir, `${g.crate}_bg.wasm.br`), brotliCompressSync(wasm, { params: { [zc.BROTLI_PARAM_QUALITY]: 11, [zc.BROTLI_PARAM_SIZE_HINT]: wasm.length } }));
  for (const [to, from] of Object.entries(g.assets)) {
    mkdirSync(dirname(join(dir, to)), { recursive: true });
    copyFileSync(from, join(dir, to));
  }
  // 分包 JS：胶水是旁边的文件，运行时 require，不打进来
  await esbuild({ ...common, entryPoints: [g.entry], outfile: join(dir, "game.js"), external: [`./${g.crate}.js`], plugins: [rawText, bridge] });
}

// 4. 主包：入口 + 分包用到的共享模块
const keys = [...shared].sort();
const registry = keys.map((k, i) => `import * as m${i} from ${JSON.stringify(join(APPS, k))};`).join("\n") +
  `\nconst t = (GameGlobal.__shared = {});\n` + keys.map((k, i) => `t[${JSON.stringify(k)}] = m${i};`).join("\n") +
  `\nimport ${JSON.stringify(join(MINI, "entry.ts"))};\n`;
await esbuild({
  ...common,
  stdin: { contents: registry, resolveDir: MINI, sourcefile: "main-entry.js", loader: "js" },
  outfile: join(OUT, "game.js"),
});

// 5. 工程文件、字体
const gameJson = JSON.parse(readFileSync(join(MINI, "game.json"), "utf8"));
gameJson.subpackages = GAMES.map((g) => ({ name: g.id, root: `${g.id}/` }));
writeFileSync(join(OUT, "game.json"), JSON.stringify(gameJson, null, 2) + "\n");
copyFileSync(join(MINI, "project.config.json"), join(OUT, "project.config.json"));
// 游戏字体：运行时用 wx.loadFont("fonts/…") 加载（和网页版同一份子集字体）
mkdirSync(join(OUT, "fonts"), { recursive: true });
for (const f of ["ZCOOLQingKeHuangYou-subset.woff", "PressStart2P-Regular.woff"]) copyFileSync(join(APPS, "web/public/fonts", f), join(OUT, "fonts", f));

// 6. 校验包体
const files = [];
(function walk(d) {
  for (const n of readdirSync(d)) {
    const p = join(d, n);
    if (statSync(p).isDirectory()) walk(p);
    else files.push({ path: relative(OUT, p).split(sep).join("/"), kb: statSync(p).size / 1024 });
  }
})(OUT);
const pkgOf = (path) => GAMES.find((g) => path.startsWith(`${g.id}/`))?.id ?? "主包";
const sums = new Map();
const problems = [];
console.log("\n小游戏包 apps/minigame/dist/：");
for (const f of files.sort((a, b) => b.kb - a.kb)) {
  sums.set(pkgOf(f.path), (sums.get(pkgOf(f.path)) ?? 0) + f.kb);
  console.log(`  ${f.kb.toFixed(1).padStart(9)} KB  ${f.path}`);
  if (f.path.endsWith(".js") && f.kb > LIMITS.jsKB) problems.push(`${f.path} ${f.kb.toFixed(0)}KB 超过单个 JS 文件上限 ${LIMITS.jsKB}KB`);
}
let total = 0;
for (const [pkg, kb] of sums) {
  total += kb;
  const main = pkg === "主包";
  console.log(`  ${kb.toFixed(1).padStart(9)} KB  ${main ? `主包（上限 ${LIMITS.mainKB}KB）` : `分包 ${pkg}`}`);
  if (main && kb > LIMITS.mainKB) problems.push(`主包 ${kb.toFixed(0)}KB 超过上限 ${LIMITS.mainKB}KB`);
}
console.log(`  ${total.toFixed(1).padStart(9)} KB  整包（上限 ${LIMITS.totalKB}KB）`);
console.log(`  共享模块 ${keys.length} 个（主包登记、分包引用）`);
if (total > LIMITS.totalKB) problems.push(`整包 ${total.toFixed(0)}KB 超过上限 ${LIMITS.totalKB}KB`);
if (problems.length) {
  console.error(problems.map((p) => `包体超限：${p}`).join("\n"));
  process.exit(1);
}
