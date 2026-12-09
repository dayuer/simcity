#!/bin/sh
# DS-462：GM 回路核对入口。要求 up.sh 已经拉起本地双栈（sim-server + ops-hub）。
# 全部断言在 verify-gm.mjs 里；这里只带上 common.sh 的端口/容器/sim-ops 路径和 nvm node。
# 退出码：0 全过，1 有失败，2 环境未就绪。
set -eu
. "$(dirname -- "$0")/common.sh"

SIM_OPS_DIR=${SIM_OPS_DIR:-$REPO_ROOT/../sim-ops}
if [ ! -d "$SIM_OPS_DIR" ]; then
  SIM_OPS_DIR=$HOME/Beluga/liyuqing/sim-ops
fi
[ -f "$SIM_OPS_DIR/Cargo.toml" ] || { echo "SIM_OPS_DIR 不是 sim-ops checkout：$SIM_OPS_DIR" >&2; exit 2; }

command -v node >/dev/null || { echo "缺少 node（nvm v22.22.1）" >&2; exit 2; }
[ -x "$SIM_OPS_DIR/target/debug/ops-hub" ] || { echo "ops-hub 二进制不存在，先跑 up.sh（会 cargo build -p ops-hub）" >&2; exit 2; }

export SIM_PORT OPS_PORT SIM_PG_CONTAINER OPS_PG_CONTAINER OPS_DB_URL SIM_OPS_DIR
exec node "$INTEG_DIR/verify-gm.mjs"
