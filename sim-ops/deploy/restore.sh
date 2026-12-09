#!/bin/sh
# 从备份恢复 ops 数据库。
#
#   restore.sh <备份文件>              演练（默认，不动线上库）：恢复到临时库，对照行数后删除临时库。
#   restore.sh <备份文件> --replace    正式恢复：先备份现状，再停 ops-hub、恢复、启动、健康检查。
#                                      要输入 ops 确认；脚本内调用可加 --yes。
set -eu
DIR=${OPS_DIR:-/opt/ops}
[ $# -ge 1 ] || { sed -n '2,6p' "$0"; exit 1; }
case $1 in /*) file=$1 ;; *) file=$(pwd)/$1 ;; esac
shift
mode=drill; yes=0
for a in "$@"; do
  case $a in
    --replace) mode=replace ;;
    --yes) yes=1 ;;
    *) echo "不认识的参数 $a" >&2; exit 1 ;;
  esac
done
[ -f "$file" ] || { echo "找不到 $file" >&2; exit 1; }
cd "$DIR"
if [ -f backup.env ]; then . ./backup.env; fi
dc() { OPS_IMAGE=unused docker compose "$@"; }
psql_in() { dc exec -T ops-db psql -v ON_ERROR_STOP=1 -U ops -d "$1" -tA -c "$2"; }

healthy() {
  i=0
  while [ "$i" -lt 30 ]; do
    docker exec ops-hub wget -qO- -T 5 http://127.0.0.1:8090/api/health > /dev/null 2>&1 && return 0
    i=$((i + 1)); sleep 2
  done
  return 1
}

umask 077
plain=$(mktemp)
drill_db=""
cleanup() {
  rm -f "$plain"
  if [ -n "$drill_db" ]; then psql_in ops "DROP DATABASE IF EXISTS $drill_db" > /dev/null || true; fi
}
trap cleanup EXIT

case $file in
  *.enc)
    [ -r "${BACKUP_PASSPHRASE_FILE:-}" ] || { echo "加密的备份需要 BACKUP_PASSPHRASE_FILE" >&2; exit 1; }
    openssl enc -d -aes-256-cbc -pbkdf2 -iter 200000 -in "$file" -out "$plain" -pass "file:$BACKUP_PASSPHRASE_FILE"
    ;;
  *) cp "$file" "$plain" ;;
esac
dc exec -T ops-db pg_restore --list < "$plain" > /dev/null || { echo "备份文件无法读取" >&2; exit 1; }

summary() {
  for t in admins games audit_log; do
    printf '  %-10s %s 行\n' "$t" "$(psql_in "$1" "SELECT count(*) FROM $t")"
  done
  printf '  迁移版本 %s\n' "$(psql_in "$1" "SELECT max(version) FROM _sqlx_migrations")"
}

if [ "$mode" = drill ]; then
  drill_db="ops_drill_$$"
  psql_in ops "CREATE DATABASE $drill_db" > /dev/null
  dc exec -T ops-db pg_restore --no-owner -U ops -d "$drill_db" < "$plain"
  echo "演练恢复成功（临时库 ${drill_db}，结束后删除）："
  summary "$drill_db"
  echo "现在的线上库，供对照："
  summary ops
  exit 0
fi

if [ "$yes" != 1 ]; then
  printf '这会用 %s 覆盖线上 ops 数据库，备份之后的数据全部丢失。\n输入 ops 确认：' "$file" >&2
  read -r answer
  [ "$answer" = ops ] || { echo "没有确认，已取消" >&2; exit 1; }
fi

echo "先备份现在的库"
OPS_DIR=$DIR sh "$DIR/backup.sh" pre-restore || { echo "恢复前的备份失败，已取消" >&2; exit 1; }
echo "停止 ops-hub"
dc stop ops-hub
dc exec -T ops-db pg_restore --clean --if-exists --no-owner -U ops -d ops < "$plain"
echo "恢复完成："
summary ops
dc start ops-hub
healthy || { echo "恢复后健康检查没通过，看 docker logs ops-hub" >&2; exit 1; }
echo "服务已恢复"
