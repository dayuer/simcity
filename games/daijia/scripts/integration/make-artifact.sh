#!/bin/sh
# DS-460：构建 daijia wasm（nodejs 目标）并打包成 ops-hub 回放归档。
# 产物写进 $ARTIFACTS_DIR/incoming/daijia/<git sha>/，最后放 READY 标记。
# 格式对齐 ops/hub/src/artifacts.rs 的 REQUIRED_FILES：
#   sim.js、sim_bg.wasm、gameplay.jsonc、meta.json、READY
# 用法：sh scripts/integration/make-artifact.sh   （stdout 打印归档目录）
set -eu
. "$(dirname -- "$0")/common.sh"

command -v cargo >/dev/null || { echo "缺少 cargo" >&2; exit 2; }
WBG=${WASM_BINDGEN:-wasm-bindgen}
command -v "$WBG" >/dev/null || {
  echo "缺少 wasm-bindgen（cargo install wasm-bindgen-cli --version 0.2.130 --locked）" >&2
  exit 2
}
command -v node >/dev/null || { echo "缺少 node（nvm v22.22.1）" >&2; exit 2; }

GAME_ID=daijia
SHA=$(git -C "$REPO_ROOT" rev-parse HEAD)
WASM_OUT=$REPO_ROOT/target/wasm32-unknown-unknown/release/daijia.wasm

echo "构建 wasm（--release，和 scripts/determinism.mjs 同一条路）…"
(cd "$REPO_ROOT" && cargo build --release --target wasm32-unknown-unknown -p daijia --lib)
[ -f "$WASM_OUT" ] || { echo "缺少构建产物 $WASM_OUT" >&2; exit 1; }

STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
"$WBG" --target nodejs --out-dir "$STAGE" "$WASM_OUT"

DEST=$ARTIFACTS_DIR/incoming/$GAME_ID/$SHA
rm -rf "$DEST"
mkdir -p "$DEST"

# nodejs 产物按自身文件名找 wasm（`${__dirname}/daijia_bg.wasm`）。
# 归档要求叫 sim.js/sim_bg.wasm，所以改名的同时把 JS 里的引用一起改掉。
sed 's/daijia_bg\.wasm/sim_bg.wasm/g' "$STAGE/daijia.js" >"$DEST/sim.js"
cp "$STAGE/daijia_bg.wasm" "$DEST/sim_bg.wasm"
# 两份配置：玩法数值（gameplay.jsonc，归档必需文件）+ 城市事实（city.jsonc）。
# daijia wasm 的 install_config(city, game) 要两份；replay-worker 会从归档目录读 city.jsonc。
cp "$REPO_ROOT/games/daijia/config/daijia.jsonc" "$DEST/gameplay.jsonc"
cp "$REPO_ROOT/platform/config/city.jsonc" "$DEST/city.jsonc"

# meta.json：用刚构建的 wasm 算真实 simVersion 和合成配置哈希（city + game）。
DEST_DIR=$DEST SHA=$SHA REPO_ROOT=$REPO_ROOT node -e '
const fs = require("node:fs");
const path = require("node:path");
const sim = require(path.join(process.env.DEST_DIR, "sim.js"));
const city = fs.readFileSync(path.join(process.env.REPO_ROOT, "platform/config/city.jsonc"), "utf8");
const game = fs.readFileSync(path.join(process.env.REPO_ROOT, "games/daijia/config/daijia.jsonc"), "utf8");
const configHash = sim.install_config(city, game);
const meta = {
  game: "daijia",
  buildSha: process.env.SHA,
  simVersion: sim.sim_version(),
  configHash,
  builtAt: new Date().toISOString(),
};
fs.writeFileSync(path.join(process.env.DEST_DIR, "meta.json"), JSON.stringify(meta, null, 2) + "\n");
'

# 目录完整后才放 READY，ops-hub 下一轮扫描（60s）就会登记进 artifacts 表
: >"$DEST/READY"

echo "$DEST"
