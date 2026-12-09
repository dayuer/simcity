#!/usr/bin/env bash
# 仓库总检查入口。任一步失败即退出非 0。
#   scripts/check.sh          全量（含 daijia 约 25–30 分钟的平衡探针）
#   scripts/check.sh --fast   跳过各副本的慢项，只做边界、编译、单测
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
FAST=0
[ "${1:-}" = "--fast" ] && FAST=1

step() { printf '\n==> %s\n' "$1"; }

step "分层边界检查"
node --test scripts/check-boundaries.test.mjs
node scripts/check-boundaries.mjs

if [ "$FAST" = 1 ]; then
  step "cargo test（根 workspace，--fast 跳过平衡与压测）"
  cargo test --workspace --exclude balance --exclude loadtest
  step "前端 apps/web：typecheck + vitest"
  (cd apps/web && npm ci --no-audit --no-fund && npx tsc --noEmit && npx vitest run)
else
  step "副本 daijia"
  bash games/daijia/scripts/check.sh
fi

step "运营中台 ops"
bash ops/scripts/check.sh

printf '\ncheck.sh: all steps passed\n'
