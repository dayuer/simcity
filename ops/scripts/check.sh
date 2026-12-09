#!/usr/bin/env bash
# 统一检查：所有任务都靠这个脚本验收。任一步失败即退出非 0。
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

step() { printf '\n==> %s\n' "$1"; }

step "cargo fmt 检查"
cargo fmt -p ops-hub -p ops-protocol -- --check

step "cargo clippy（-D warnings）"
cargo clippy -p ops-hub -p ops-protocol --all-targets -- -D warnings

step "cargo test（workspace）"
cargo test -p ops-hub -p ops-protocol

step "ops-protocol 导出的 TypeScript 类型与 web/src/gen 一致"
TS_RS_EXPORT_DIR="$ROOT/web/src/gen" cargo test -p ops-protocol --features export
git diff --exit-code -- web/src/gen

step "前端 web（安装、typecheck、vitest、vite build）"
(
  cd web
  npm ci --no-audit --no-fund
  npx tsc --noEmit
  npx vitest run
  npx vite build
)

step "replay-worker（安装、typecheck、test）"
(
  cd replay-worker
  npm ci --no-audit --no-fund
  npx tsc --noEmit
  npm test
)

step "Grafana 看板 JSON 与监控编排 / Prometheus 规则校验"
python3 -c "import json; json.load(open('../deploy/ops/grafana/dashboards/game-overview.json', encoding='utf-8'))"
if command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1; then
  COMPOSE_RENDERED=$(docker compose -f ../deploy/ops/docker-compose.yml config)
  if printf '%s\n' "$COMPOSE_RENDERED" | grep -Eq '^[[:space:]]+ports:'; then
    echo "错误：deploy/ops/docker-compose.yml 不允许向宿主机发布 ports" >&2
    exit 1
  fi
  if printf '%s\n' "$COMPOSE_RENDERED" | grep -Eq 'image:[[:space:]]*(prom/|grafana/).*:latest([[:space:]]|$)'; then
    echo "错误：监控镜像禁止使用 latest tag" >&2
    exit 1
  fi
  PROM_IMAGE=$(awk '/image:[[:space:]]*prom\/prometheus:/ {print $2; exit}' ../deploy/ops/docker-compose.yml)
  [ -n "$PROM_IMAGE" ] || { echo "错误：未找到 prom/prometheus 固定版本镜像" >&2; exit 1; }
  docker run --rm --entrypoint promtool \
    -v "$ROOT/../deploy/ops/prometheus:/etc/prometheus:ro" \
    "$PROM_IMAGE" check config /etc/prometheus/prometheus.yml
  docker run --rm --entrypoint promtool \
    -v "$ROOT/../deploy/ops/prometheus:/etc/prometheus:ro" \
    "$PROM_IMAGE" check rules /etc/prometheus/rules.yml
  docker run --rm --entrypoint promtool \
    -v "$ROOT/../deploy/ops/prometheus:/etc/prometheus:ro" \
    "$PROM_IMAGE" test rules /etc/prometheus/rules_test.yml
else
  echo "警告：本机未安装或未启动 Docker，跳过 docker compose config 与 promtool 规则校验（此项不算通过，须在 PR 说明）" >&2
fi

printf '\ncheck.sh: all steps passed\n'
