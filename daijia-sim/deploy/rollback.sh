#!/bin/sh
# 手动退回到之前的版本：只换程序，数据库不动。
#
#   rollback.sh            退回最近一个上线成功、且不是当前版本的版本（按 data/release.log）
#   rollback.sh <短提交>    退回指定版本（镜像 sim-server:<短提交> 必须还在，releases/ 只留最近 3 个）
#   加 --yes 跳过确认。
#
# 不能用的情况：这两个版本之间升过 SIM_VERSION，或者有删列、改类型的迁移。
# 这时退回旧程序不安全，只能往前修（docs/tech-lead/phase1/04-内容生产与更新方案.md §5.4）。
set -eu
DIR=${SIM_DIR:-/opt/sim}
cd "$DIR"
target=""; yes=0
for a in "$@"; do
  case $a in
    --yes) yes=1 ;;
    -h|--help) sed -n '2,10p' "$0"; exit 0 ;;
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
  # release.log 每行：日期 时间 release <完整提交> <结果>；只认结果是 ok 的。
  target=$(awk -v cur="$cur" '$3 == "release" && $5 == "ok" { s = substr($4, 1, 12); if (s != cur) t = s } END { print t }' data/release.log 2>/dev/null || true)
  [ -n "$target" ] || { log "release.log 里没有别的上线成功的版本可退" >&2; exit 1; }
fi
[ "$target" != "$cur" ] || { log "当前已经是 $target" >&2; exit 1; }
docker image inspect "sim-server:$target" > /dev/null 2>&1 || { log "主机上已经没有镜像 sim-server:$target" >&2; exit 1; }

if [ "$yes" != 1 ]; then
  printf '将从 %s 退回到 %s（只换程序，数据库不动）。\n这两个版本之间如果升过 SIM_VERSION，或有删列、改类型的迁移，不要退回。\n输入 yes 确认：' "${cur:-无}" "$target" >&2
  read -r answer
  [ "$answer" = yes ] || { log "已取消" >&2; exit 1; }
fi

healthy() {
  i=0
  while [ "$i" -lt 30 ]; do
    if [ -n "${HEALTH_URL:-}" ]; then
      curl -fsS -m 5 "$HEALTH_URL" > /dev/null 2>&1 && return 0
    else
      docker exec sim-server wget -qO- -T 5 http://127.0.0.1:8080/api/health > /dev/null 2>&1 && return 0
    fi
    i=$((i + 1)); sleep 2
  done
  return 1
}

log "退回 $target（当前 ${cur:-无}）"
SIM_IMAGE="sim-server:$target" docker compose up -d --remove-orphans
if healthy; then
  echo "$target" > REVISION
  log "release $target ok rollback-from:${cur:-none}" >> data/release.log
  log "已退回 $target，健康检查通过"
else
  log "release $target fail: rollback target unhealthy" >> data/release.log
  docker logs --tail 30 sim-server >&2 2>&1 || true
  [ -n "$cur" ] || { log "退回 $target 后健康检查没通过，也没有原版本可切回，需要人工处理" >&2; exit 1; }
  log "退回 $target 后健康检查没通过，切回原来的 $cur" >&2
  SIM_IMAGE="sim-server:$cur" docker compose up -d --remove-orphans >&2
  if healthy; then
    log "已切回 $cur，服务正常；没有退回成功" >&2
  else
    log "切回 $cur 后也不健康，需要人工处理" >&2
  fi
  exit 1
fi
