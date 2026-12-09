#!/usr/bin/env bash
# 统一检查：所有任务都靠这个脚本验收。任一步失败即退出非 0。
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

step() { printf '\n==> %s\n' "$1"; }

step "网页 wasm release 构建与包体防回归检查"
(
  MAX_WASM_BYTES=2800000 # release 约 2.29MB（O2O 第 2 步）；历史线 M1 跳年/复盘/市场台阶 2,336,496，M2 合同引擎/考核/通知/筛司机/头条 2,597,509 字节，余量到 2.8MB；debug 构建约 4.6MB
  WEB_WASM="apps/web/src/games/daijia/wasm/web/daijia_bg.wasm"
  NODE_WASM="apps/web/src/games/daijia/wasm/node/daijia_bg.wasm"
  WEB_JS="apps/web/src/games/daijia/wasm/web/daijia.js"
  NODE_JS="apps/web/src/games/daijia/wasm/node/daijia.js"

  for f in "$WEB_WASM" "$NODE_WASM"; do
    if [ ! -f "$f" ]; then
      echo "错误：WASM 产物 $f 不存在！" >&2
      exit 1
    fi
    size=$(wc -c < "$f" | tr -d ' ')
    if [ "$size" -gt "$MAX_WASM_BYTES" ]; then
      echo "错误：$f 大小为 $size 字节，超过上限 $MAX_WASM_BYTES 字节（当前为 debug 构建，会导致网页首屏膨胀 2.5 倍）！" >&2
      echo "请使用 release 构建并运行 wasm-bindgen 重新生成：" >&2
      echo "  (cd server && cargo build --release --target wasm32-unknown-unknown -p daijia --lib)" >&2
      echo "  wasm-bindgen --target web --out-dir apps/web/src/games/daijia/wasm/web server/target/wasm32-unknown-unknown/release/daijia.wasm" >&2
      echo "  wasm-bindgen --target nodejs --out-dir apps/web/src/games/daijia/wasm/node server/target/wasm32-unknown-unknown/release/daijia.wasm" >&2
      exit 1
    fi
  done

  for js in "$WEB_JS" "$NODE_JS"; do
    if grep -q "__wbg___wbindgen_throw" "$js"; then
      echo "错误：$js 中包含 debug 专用胶水代码 (__wbg___wbindgen_throw)，不是 release 构建！" >&2
      echo "请使用 release 构建并运行 wasm-bindgen 重新生成：" >&2
      echo "  (cd server && cargo build --release --target wasm32-unknown-unknown -p daijia --lib)" >&2
      echo "  wasm-bindgen --target web --out-dir apps/web/src/games/daijia/wasm/web server/target/wasm32-unknown-unknown/release/daijia.wasm" >&2
      echo "  wasm-bindgen --target nodejs --out-dir apps/web/src/games/daijia/wasm/node server/target/wasm32-unknown-unknown/release/daijia.wasm" >&2
      exit 1
    fi
  done
)

# 服务端的静态资源测试需要 apps/web/dist（编进二进制的页面）。必须先构建，否则测试会跳过。
step "前端安装与构建（apps/web/dist）"
(
  cd apps/web
  npm ci --no-audit --no-fund
  npm run build
)
test -f apps/web/dist/index.html || { echo "apps/web/dist/index.html 缺失，构建失败" >&2; exit 1; }

step "分层边界检查"
node --test scripts/check-boundaries.test.mjs
node scripts/check-boundaries.mjs

step "cargo test（workspace）"
(cd server && cargo test --workspace)

step "clippy（-D warnings）"
(cd server && cargo clippy --workspace --all-targets -- -D warnings)

step "wasm 构建（daijia）"
(cd server && cargo build --target wasm32-unknown-unknown -p daijia)

step "前端：typecheck + vitest"
(
  cd apps/web
  npx tsc --noEmit
  npx vitest run
)

step "语音占位检查（只警告，不让检查失败）"
node scripts/check-voice-placeholder.mjs

step "官方文案敏感词扫描"
node scripts/copy-scan.mjs

step "叙事文案自检（刘韧体 L1 + 行业常识 + 占位符白名单）"
node scripts/narrative-lint.mjs
node --test scripts/narrative-lint.test.mjs

step "确定性检查：原生 sim_hash 与 WASM 逐条比对"
node scripts/determinism.mjs

step "小游戏包：mvp wasm 构建 + 包体校验 + 确定性比对"
(
  cd apps/minigame
  npm ci --no-audit --no-fund
  npm run build
  npm run check
)

step "黄金用例检查（golden）"
(cd server && cargo test --release -p daijia --test golden)

step "平衡目标检查（500 种子 × 40 晚）"
(cd server && cargo run --release -p daijia --bin sim_balance)

printf '\ncheck.sh: all steps passed\n'
