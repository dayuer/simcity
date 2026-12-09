#!/usr/bin/env bash
# 把 Rust 引擎编译成 WASM，产物放进 web/src/wasm/（已 gitignore）
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT/engine"
cargo build -p daijia --release --target wasm32-unknown-unknown --offline
wasm-bindgen --target web --out-dir "$ROOT/web/src/wasm" --out-name daijia \
  target/wasm32-unknown-unknown/release/daijia.wasm
