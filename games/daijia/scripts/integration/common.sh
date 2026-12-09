#!/bin/sh
# DS-460 本地联调公共配置：目录、端口、容器名、密钥。
# 只被 up.sh / down.sh / make-artifact.sh source，不单独执行。
# 端口刻意避开本机已有服务：daijia-pg 占 5440，别的进程占 8080。

# 仓库根（本文件的上两级）
INTEG_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
GAME_DIR=$(CDPATH= cd -- "$INTEG_DIR/../.." && pwd)      # games/daijia
REPO_ROOT=$(CDPATH= cd -- "$GAME_DIR/../.." && pwd)      # 仓库根

# sim-ops checkout：SIM_OPS_DIR 可覆盖；默认同仓的 ops/ 目录，其次 Beluga 共享目录
SIM_OPS_DIR=${SIM_OPS_DIR:-$REPO_ROOT/ops}
if [ ! -d "$SIM_OPS_DIR" ]; then
  SIM_OPS_DIR=$HOME/Beluga/liyuqing/sim-ops
fi

RUN_DIR=$INTEG_DIR/run
LOG_DIR=$RUN_DIR/logs
PID_DIR=$RUN_DIR/pids
ARTIFACTS_DIR=$RUN_DIR/artifacts # ops-hub ARTIFACTS_DIR（incoming 在它下面）
REPLAYS_DIR=$RUN_DIR/replays     # replay-worker 回放结果目录

# 端口
SIM_PG_PORT=15441 # sim 侧 Postgres
OPS_PG_PORT=15442 # ops 侧 Postgres
SIM_PORT=18080    # sim-server LISTEN（玩家 /api）
GM_PORT=18081     # sim-server GM_LISTEN（ops-hub gm_base_url 指这里）
METRICS_PORT=19100 # sim-server METRICS_LISTEN
OPS_PORT=18090    # ops-hub LISTEN

SIM_PG_CONTAINER=ds460-sim-pg
OPS_PG_CONTAINER=ds460-ops-pg

SIM_DB_URL="postgres://ds460:ds460@127.0.0.1:$SIM_PG_PORT/daijia"
OPS_DB_URL="postgres://ds460:ds460@127.0.0.1:$OPS_PG_PORT/ops"

# 固定本地密钥（64 个十六进制字符 = 32 字节，仅本机联调用，不是任何环境的真密钥）。
# GM_SECRET（sim-server 验签）与 GM_SECRET_DAIJIA（ops-hub 签名）必须是同一个值。
GM_SECRET_HEX=00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff
RECOVERY_PEPPER_HEX=$(printf 'fe%.0s' 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32)

# 本机 homebrew node 是坏的，统一用 nvm 的 v22.22.1
export PATH="$HOME/.nvm/versions/node/v22.22.1/bin:$PATH"

# 等 127.0.0.1:<port> 出现监听；wait_tcp <端口> <名字> [预算秒]
wait_tcp() {
  _port=$1
  _name=$2
  _budget=${3:-120}
  _i=0
  while [ "$_i" -lt "$_budget" ]; do
    nc -z 127.0.0.1 "$_port" 2>/dev/null && return 0
    _i=$((_i + 1))
    sleep 1
  done
  echo "$_name 没在 ${_budget}s 内监听 127.0.0.1:$_port" >&2
  return 1
}

# 等 docker 容器里的 Postgres 就绪：wait_pg <容器名> [预算秒]
wait_pg() {
  _c=$1
  _budget=${2:-60}
  _i=0
  while [ "$_i" -lt "$_budget" ]; do
    docker exec "$_c" pg_isready -U ds460 -d postgres >/dev/null 2>&1 && return 0
    _i=$((_i + 1))
    sleep 1
  done
  echo "Postgres 容器 $_c 没在 ${_budget}s 内就绪" >&2
  return 1
}

# 等日志文件出现某段文本：wait_log <日志> <文本> [预算秒]
wait_log() {
  _log=$1
  _needle=$2
  _budget=${3:-90}
  _i=0
  while [ "$_i" -lt "$_budget" ]; do
    [ -f "$_log" ] && grep -q "$_needle" "$_log" 2>/dev/null && return 0
    _i=$((_i + 1))
    sleep 1
  done
  echo "等了 ${_budget}s，$_log 里没出现「$_needle」" >&2
  return 1
}

# 起/停记录：pid_save <名字> <pid>；进程死了 down.sh 也能容忍
pid_save() {
  printf '%s\n' "$2" >"$PID_DIR/$1.pid"
}
