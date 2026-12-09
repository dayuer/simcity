#!/bin/sh
# DS-460：一条命令拉起 daijia-sim × sim-ops 本地联调环境。
#   1. 两个本地 postgres:17-alpine 容器（全本地库，不碰生产数据）
#   2. 构建 daijia wasm 回放归档放进 artifacts/incoming 并置 READY
#   3. sim-server（cargo，LISTEN + GM_LISTEN + METRICS_LISTEN）
#   4. ops-hub（cargo，OPS_CONFIG 指向本地 toml，与 sim-server 共享 GM 密钥）
#   5. replay-worker（node dist/main.js）
#   6. 等证据：归档登记进 artifacts 表、GM 签名拉 manifest 无失败
# 清理用 down.sh；重复 up/down 可用。日志和 pid 都在 scripts/integration/run/ 下。
# 可覆盖：SIM_OPS_DIR（sim-ops checkout 路径）。
set -eu
. "$(dirname -- "$0")/common.sh"

command -v docker >/dev/null || { echo "缺少 docker" >&2; exit 2; }
docker info >/dev/null 2>&1 || { echo "docker 守护进程没在跑" >&2; exit 2; }
[ -f "$SIM_OPS_DIR/Cargo.toml" ] || { echo "SIM_OPS_DIR 不是 sim-ops checkout：$SIM_OPS_DIR" >&2; exit 2; }
command -v cargo >/dev/null || { echo "缺少 cargo" >&2; exit 2; }
command -v node >/dev/null || { echo "缺少 node（nvm v22.22.1）" >&2; exit 2; }

mkdir -p "$LOG_DIR" "$PID_DIR" "$ARTIFACTS_DIR" "$REPLAYS_DIR"

# 已有进程在跑就先停，保证可重复
if [ -d "$PID_DIR" ]; then
  sh "$(dirname -- "$0")/down.sh" --keep-db || true
fi

echo "[1/6] 起两个本地 Postgres（$SIM_PG_PORT / $OPS_PG_PORT）…"
for spec in "$SIM_PG_CONTAINER $SIM_PG_PORT daijia" "$OPS_PG_CONTAINER $OPS_PG_PORT ops"; do
  set -- $spec
  c=$1 p=$2 db=$3
  docker rm -f "$c" >/dev/null 2>&1 || true
  docker run -d --name "$c" \
    -e POSTGRES_USER=ds460 -e POSTGRES_PASSWORD=ds460 -e POSTGRES_DB="$db" \
    -p "127.0.0.1:$p:5432" \
    postgres:17-alpine >/dev/null
  wait_pg "$c" || exit 1
done

echo "[2/6] 构建回放归档（wasm nodejs 目标）…"
sh "$(dirname -- "$0")/make-artifact.sh"

echo "[3/6] 编译并启动 sim-server…"
(cd "$REPO_ROOT/server" && cargo build -p server)
SIM_BIN=$REPO_ROOT/server/target/debug/server
DATABASE_URL=$SIM_DB_URL \
ORIGIN=http://127.0.0.1:$SIM_PORT \
RECOVERY_PEPPER=$RECOVERY_PEPPER_HEX \
LISTEN=127.0.0.1:$SIM_PORT \
METRICS_LISTEN=127.0.0.1:$METRICS_PORT \
GM_LISTEN=127.0.0.1:$GM_PORT \
GM_SECRET=$GM_SECRET_HEX \
RUST_LOG=info \
  nohup "$SIM_BIN" >"$LOG_DIR/sim-server.log" 2>&1 &
pid_save sim-server $!
wait_tcp "$SIM_PORT" sim-server || { tail -5 "$LOG_DIR/sim-server.log" >&2; exit 1; }
wait_tcp "$GM_PORT" sim-server-GM || exit 1
wait_tcp "$METRICS_PORT" sim-server-metrics || exit 1

echo "[4/6] 编译并启动 ops-hub…"
cat >"$RUN_DIR/ops-hub.toml" <<EOF
# DS-460 本地联调配置（up.sh 生成；GM 密钥走环境变量 GM_SECRET_DAIJIA）
[grant_caps]
cash = 50000
charges = 5
tokens = 5

[confirm_words]
maintenance = "维护"

[games.daijia]
name = "超级代驾"
gm_base_url = "http://127.0.0.1:$GM_PORT"
prometheus_job = "sim"
EOF
(cd "$SIM_OPS_DIR" && cargo build -p ops-hub)
OPS_BIN=$SIM_OPS_DIR/target/debug/ops-hub
DATABASE_URL=$OPS_DB_URL \
OPS_CONFIG=$RUN_DIR/ops-hub.toml \
GM_SECRET_DAIJIA=$GM_SECRET_HEX \
LISTEN=127.0.0.1:$OPS_PORT \
ARTIFACTS_DIR=$ARTIFACTS_DIR \
REPLAYS_DIR=$REPLAYS_DIR \
RUST_LOG=info \
  nohup "$OPS_BIN" >"$LOG_DIR/ops-hub.log" 2>&1 &
pid_save ops-hub $!
wait_tcp "$OPS_PORT" ops-hub || { tail -5 "$LOG_DIR/ops-hub.log" >&2; exit 1; }

echo "[5/6] 启动 replay-worker…"
RW_DIR=$SIM_OPS_DIR/replay-worker
if [ ! -d "$RW_DIR/node_modules" ]; then
  (cd "$RW_DIR" && npm install --no-audit --no-fund >/dev/null)
fi
(cd "$RW_DIR" && npm run build >/dev/null)
DATABASE_URL=$OPS_DB_URL \
ARTIFACTS_DIR=$ARTIFACTS_DIR \
REPLAYS_DIR=$REPLAYS_DIR \
POLL_INTERVAL_MS=1000 \
  nohup node "$RW_DIR/dist/main.js" >"$LOG_DIR/replay-worker.log" 2>&1 &
pid_save replay-worker $!
wait_log "$LOG_DIR/replay-worker.log" "(artifacts=" 30 || { tail -5 "$LOG_DIR/replay-worker.log" >&2; exit 1; }

echo "[6/6] 等证据（归档登记 + GM manifest 拉取，最长 150s）…"
# ops-hub 启动即扫一轮 incoming，之后每 60s；sync 也是每 60s 一轮
if ! wait_log "$LOG_DIR/ops-hub.log" "incoming 归档扫描完成" 150; then
  tail -20 "$LOG_DIR/ops-hub.log" >&2
  exit 1
fi

# 归档真的进了 artifacts 表（SQL 直查 ops 库）
ART_ROW=$(docker exec "$OPS_PG_CONTAINER" psql -U ds460 -d ops -tAc \
  "SELECT game || ' ' || build_sha || ' v' || sim_version || ' cfg=' || config_hash FROM artifacts WHERE game = 'daijia'")
[ -n "$ART_ROW" ] || { echo "artifacts 表里没有 daijia 归档" >&2; exit 1; }
echo "  artifacts: $ART_ROW"

# sync_cursors 有 events 游标 = ops-hub 用 GM 签名拉到了 manifest（capability 检查通过）
# 并成功调过 /gm/v1/events（每轮都会刷新该行，即使没有新事件）
CURSOR_OK=0
_i=0
while [ "$_i" -lt 90 ]; do
  if docker exec "$OPS_PG_CONTAINER" psql -U ds460 -d ops -tAc \
    "SELECT 1 FROM sync_cursors WHERE game = 'daijia' AND stream = 'events'" | grep -q 1; then
    CURSOR_OK=1
    break
  fi
  sleep 2
  _i=$((_i + 2))
done
[ "$CURSOR_OK" = 1 ] || { echo "sync_cursors 里没有 daijia/events 游标：manifest 拉取没走通" >&2; exit 1; }

# 无签名失败 / 无清单拉取失败
if grep -Eq "401|签名|清单失败|拉取游戏" "$LOG_DIR/ops-hub.log"; then
  echo "ops-hub 日志里有签名或清单拉取失败：" >&2
  grep -E "401|签名|清单失败|拉取游戏" "$LOG_DIR/ops-hub.log" | head -5 >&2
  exit 1
fi

echo
echo "联调环境已就绪："
echo "  sim-server   http://127.0.0.1:$SIM_PORT   GM 127.0.0.1:$GM_PORT   指标 127.0.0.1:$METRICS_PORT"
echo "  ops-hub      http://127.0.0.1:$OPS_PORT"
echo "  sim 库       $SIM_DB_URL（容器 $SIM_PG_CONTAINER）"
echo "  ops 库       $OPS_DB_URL（容器 $OPS_PG_CONTAINER）"
echo "  归档根目录   $ARTIFACTS_DIR"
echo "  日志         $LOG_DIR/（sim-server / ops-hub / replay-worker）"
echo "  清理         sh scripts/integration/down.sh"
