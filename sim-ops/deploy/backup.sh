#!/bin/sh
# ops-hub 数据库备份：pg_dump -Fc → 校验能读 → （可选）加密 → 删除 14 天前的备份 → （可选）传到主机之外。
# 生产定时任务：/etc/cron.d/ops（每天 03:30，由 remote.sh 安装）。
#
# 用法：backup.sh [标签]
# 本地测试模式：设置 DATABASE_URL（与可选 BACKUP_DIR）时直接对本机库运行 pg_dump / pg_restore。
set -eu
DIR=${OPS_DIR:-/opt/ops}
BACKUP_DIR=${BACKUP_DIR:-$DIR/data/backups}
label=${1:+-$1}
umask 077
mkdir -p "$BACKUP_DIR"
base="$BACKUP_DIR/ops-$(date +%Y%m%d-%H%M%S)$label.dump"
dc() { OPS_IMAGE=unused docker compose "$@"; }
trap 'rm -f "$base.tmp"' EXIT

if [ -n "${DATABASE_URL:-}" ]; then
  pg_dump -Fc "$DATABASE_URL" > "$base.tmp"
  [ -s "$base.tmp" ] || { echo "备份文件是空的" >&2; exit 1; }
  pg_restore --list < "$base.tmp" > /dev/null || { echo "备份文件无法读取" >&2; exit 1; }
else
  cd "$DIR"
  if [ -f backup.env ]; then . ./backup.env; fi
  dc exec -T ops-db pg_dump -Fc -U ops ops > "$base.tmp"
  [ -s "$base.tmp" ] || { echo "备份文件是空的" >&2; exit 1; }
  dc exec -T ops-db pg_restore --list < "$base.tmp" > /dev/null || { echo "备份文件无法读取" >&2; exit 1; }
fi

if [ -n "${BACKUP_PASSPHRASE_FILE:-}" ]; then
  out="$base.enc"
  openssl enc -aes-256-cbc -pbkdf2 -iter 200000 -salt \
    -in "$base.tmp" -out "$out" -pass "file:$BACKUP_PASSPHRASE_FILE"
  rm -f "$base.tmp"
else
  out=$base
  mv "$base.tmp" "$out"
fi
chmod 600 "$out"
find "$BACKUP_DIR" -maxdepth 1 -name 'ops-*.dump*' -mtime +14 -delete
echo "备份完成：$out"

if [ -z "${OFFSITE_UPLOAD_CMD:-}" ]; then
  echo "警告：未配置 OFFSITE_UPLOAD_CMD，备份仅保存在本机" >&2
  exit 0
fi
if sh -c "$OFFSITE_UPLOAD_CMD" _ "$out"; then
  echo "已传到主机之外"
else
  echo "错误：传到主机之外失败" >&2
  exit 1
fi
