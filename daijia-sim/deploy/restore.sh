#!/bin/sh
# 从备份恢复 sim 数据库。
#
#   restore.sh <备份文件>              演练（默认，不动线上库）：恢复到临时库，打印几张表的行数
#                                      和迁移版本，与线上库对照，然后删掉临时库。
#   restore.sh <备份文件> --replace    正式恢复：覆盖线上库，备份之后的数据全部丢失。
#                                      先备份现在的库，再停 server、恢复、启动、健康检查。
#                                      要输入 sim 确认；在脚本里调用加 --yes。
#
# 加密的 .enc 备份需要 /opt/sim/backup.env 里的 BACKUP_PASSPHRASE_FILE。
set -eu
DIR=${SIM_DIR:-/opt/sim}
[ $# -ge 1 ] || { sed -n '2,11p' "$0"; exit 1; }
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
dc() { SIM_IMAGE=unused docker compose "$@"; }
psql_in() { dc exec -T db psql -v ON_ERROR_STOP=1 -U sim -d "$1" -tA -c "$2"; }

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

umask 077
plain=$(mktemp)
drill_db=""
cleanup() {
  rm -f "$plain"
  if [ -n "$drill_db" ]; then psql_in sim "DROP DATABASE IF EXISTS $drill_db" > /dev/null || true; fi
}
trap cleanup EXIT

case $file in
  *.enc)
    [ -r "${BACKUP_PASSPHRASE_FILE:-}" ] || { echo "加密的备份需要 BACKUP_PASSPHRASE_FILE" >&2; exit 1; }
    openssl enc -d -aes-256-cbc -pbkdf2 -iter 200000 -in "$file" -out "$plain" -pass "file:$BACKUP_PASSPHRASE_FILE"
    ;;
  *) cp "$file" "$plain" ;;
esac
dc exec -T db pg_restore --list < "$plain" > /dev/null || { echo "备份文件无法读取" >&2; exit 1; }

summary() {
  # 夜晚表在迁移 0020 改名 nights → runs；发版前的那份备份（remote.sh 迁移前拍的）里还是 nights
  runs=runs
  [ "$(psql_in "$1" "SELECT to_regclass('public.runs') IS NOT NULL")" = t ] || runs=nights
  for t in players saves $runs ledger; do
    printf '  %-8s %s 行\n' "$t" "$(psql_in "$1" "SELECT count(*) FROM $t")"
  done
  printf '  迁移版本 %s\n' "$(psql_in "$1" "SELECT max(version) FROM _sqlx_migrations")"
}

if [ "$mode" = drill ]; then
  drill_db="sim_drill_$$"
  psql_in sim "CREATE DATABASE $drill_db" > /dev/null
  dc exec -T db pg_restore --no-owner -U sim -d "$drill_db" < "$plain"
  echo "演练恢复成功（临时库 $drill_db，结束后删除）："
  summary "$drill_db"
  echo "现在的线上库，供对照："
  summary sim
  exit 0
fi

if [ "$yes" != 1 ]; then
  printf '这会用 %s 覆盖线上数据库，备份之后的数据全部丢失。\n输入 sim 确认：' "$file" >&2
  read -r answer
  [ "$answer" = sim ] || { echo "没有确认，已取消" >&2; exit 1; }
fi

echo "先备份现在的库"
SIM_DIR=$DIR sh "$DIR/backup.sh" pre-restore || [ $? -eq 3 ] || { echo "恢复前的备份失败，已取消" >&2; exit 1; }
echo "停止 server"
dc stop server
dc exec -T db pg_restore --clean --if-exists --no-owner -U sim -d sim < "$plain"
echo "恢复完成："
summary sim
dc start server
healthy || { echo "恢复后健康检查没通过，看 docker logs sim-server" >&2; exit 1; }
echo "服务已恢复"
