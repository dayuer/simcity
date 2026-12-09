#!/usr/bin/env bash
# 把 daijia 引擎编译成 WASM，产物放进 prototypes/city3d/web/src/wasm/（已 gitignore）
set -euo pipefail
PROTO="$(cd "$(dirname "$0")/.." && pwd)"
REPO="$(cd "$PROTO/../.." && pwd)"
cd "$REPO"
cargo build -p daijia --release --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir "$PROTO/web/src/wasm" --out-name daijia \
  target/wasm32-unknown-unknown/release/daijia.wasm
