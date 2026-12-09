#!/bin/sh
# 手动退回到之前的版本：只换 ops-hub 程序，数据库不动。
#
#   rollback.sh            退回最近一个上线成功、且不是当前版本的版本（按 data/release.log）
#   rollback.sh <短提交>    退回指定版本（镜像 ops-hub:<短提交> 必须还在）
#   加 --yes 跳过确认。
set -eu
DIR=${OPS_DIR:-/opt/ops}
cd "$DIR"
target=""; yes=0
for a in "$@"; do
  case $a in
    --yes) yes=1 ;;
    -h|--help) sed -n '2,7p' "$0"; exit 0 ;;
    *) target=$a ;;
  esac
done

log() { echo "$(date '+%F %T') $*"; }
if command -v flock > /dev/null 2>&1; then
  exec 9> "$DIR/.release.lock"
  flock -n 9 || { log "另一个发布正在进行，退出" >&2; exit 1; }
fi

cur=$(cat REVISION 2>/dev/null || true)
if [ -z "$target" ]; then
  target=$(awk -v cur="$cur" '$3 == "release" && $5 == "ok" { s = substr($4, 1, 12); if (s != cur) t = s } END { print t }' data/release.log 2>/dev/null || true)
  [ -n "$target" ] || { log "release.log 里没有别的上线成功的版本可退" >&2; exit 1; }
fi
[ "$target" != "$cur" ] || { log "当前已经是 $target" >&2; exit 1; }
docker image inspect "ops-hub:$target" > /dev/null 2>&1 || { log "主机上已经没有镜像 ops-hub:$target" >&2; exit 1; }
docker image inspect "replay-worker:$target" > /dev/null 2>&1 || { log "主机上已经没有镜像 replay-worker:$target" >&2; exit 1; }

if [ "$yes" != 1 ]; then
  printf '将从 %s 退回到 %s（只换程序，数据库不动）。输入 yes 确认：' "${cur:-无}" "$target" >&2
  read -r answer
  [ "$answer" = yes ] || { log "已取消" >&2; exit 1; }
fi

healthy() {
  i=0
  while [ "$i" -lt 30 ]; do
    worker_running=$(docker inspect -f '{{.State.Running}}' replay-worker 2>/dev/null || true)
    if docker exec ops-hub wget -qO- -T 5 http://127.0.0.1:8090/api/health > /dev/null 2>&1 && [ "$worker_running" = "true" ]; then
      return 0
    fi
    i=$((i + 1)); sleep 2
  done
  return 1
}

log "退回 ${target}（当前 ${cur:-无}）"
OPS_IMAGE="ops-hub:$target" REPLAY_WORKER_IMAGE="replay-worker:$target" docker compose up -d --remove-orphans
if healthy; then
  echo "$target" > REVISION
  log "release $target ok rollback-from:${cur:-none}" >> data/release.log
  log "已退回 ${target}，健康检查通过"
else
  log "release $target fail: rollback target unhealthy" >> data/release.log
  docker logs --tail 30 ops-hub >&2 2>&1 || true
  docker logs --tail 30 replay-worker >&2 2>&1 || true
  [ -n "$cur" ] || { log "退回 $target 后健康检查没通过，也没有原版本可切回" >&2; exit 1; }
  log "退回 $target 后健康检查没通过，切回原来的 $cur" >&2
  OPS_IMAGE="ops-hub:$cur" REPLAY_WORKER_IMAGE="replay-worker:$cur" docker compose up -d --remove-orphans >&2
  if healthy; then
    log "已切回 ${cur}，服务正常；没有退回成功" >&2
  else
    log "切回 $cur 后也不健康，需要人工处理" >&2
  fi
  exit 1
fi
