#!/bin/sh
# DS-460：清掉 up.sh 拉起的所有本地容器和进程。
# 停 sim-server / ops-hub / replay-worker（先 TERM 再 KILL），删两个 Postgres 容器。
# 不动本机其他容器（比如无关的 daijia-pg）。--keep-db 时只停进程不删库。
set -eu
. "$(dirname -- "$0")/common.sh"

KEEP_DB=${1:-}

# 1. 停进程（按 pid 文件；没有 pid 文件的残留靠端口进程兜底）
for name in sim-server ops-hub replay-worker; do
  pidfile=$PID_DIR/$name.pid
  if [ -f "$pidfile" ]; then
    pid=$(cat "$pidfile")
    if kill -0 "$pid" 2>/dev/null; then
      kill -TERM "$pid" 2>/dev/null || true
      i=0
      while [ $i -lt 10 ] && kill -0 "$pid" 2>/dev/null; do
        i=$((i + 1))
        sleep 1
      done
      kill -0 "$pid" 2>/dev/null && kill -KILL "$pid" 2>/dev/null || true
      echo "已停 $name (pid $pid)"
    fi
    rm -f "$pidfile"
  fi
done

# 2. 兜底：按端口找还活着的（比如 pid 文件丢了）
for p in $SIM_PORT $GM_PORT $METRICS_PORT $OPS_PORT; do
  pids=$(lsof -ti tcp:"$p" -sTCP:LISTEN 2>/dev/null || true)
  [ -z "$pids" ] && continue
  # shellcheck disable=SC2086
  kill -KILL $pids 2>/dev/null || true
  echo "已强停占用 $p 的进程：$pids"
done

# 3. 删容器（数据全在容器里，删了就是干净库；不影响生产）
if [ "$KEEP_DB" != "--keep-db" ]; then
  for c in $SIM_PG_CONTAINER $OPS_PG_CONTAINER; do
    if docker rm -f "$c" >/dev/null 2>&1; then
      echo "已删容器 $c"
    fi
  done
fi

echo "清理完成（日志和归档仍保留在 scripts/integration/run/）"
