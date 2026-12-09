#!/bin/sh
# sim 数据库备份：容器内 pg_dump -Fc → 校验能读 → （可选）加密 → 写 textfile 指标 → （可选）传到主机之外 → 删除 14 天前的。
# cron：/etc/cron.d/sim（remote.sh 安装）。恢复用 restore.sh，见 games/daijia/docs/ops/launch-checklist.md。
#
# 用法：backup.sh [标签]        标签会加进文件名，如 pre-restore
# 退出码：0 成功；1 失败；3 备份成功但没有传到主机之外（没配置或上传失败）。
#
# 可选配置 /opt/sim/backup.env（600，只在主机上）：
#   BACKUP_PASSPHRASE_FILE=/opt/sim/backup.pass        设置后用 AES-256 加密，文件名以 .enc 结尾
#   OFFSITE_UPLOAD_CMD='coscli cp "$1" cos://<桶>/sim/'  把备份传到主机之外，备份的完整路径是 $1
#   TEXTFILE_DIR=/opt/node-exporter/textfile           node-exporter textfile collector 目录
#   BACKUP_METRICS_FILE=.../sim_backup.prom            直接覆盖指标文件完整路径（默认 $TEXTFILE_DIR/sim_backup.prom）
#   BACKUP_PG_DUMP_CMD / BACKUP_PG_RESTORE_LIST_CMD    覆盖 pg_dump / pg_restore --list 命令（本地测试用）
# 加密口令和 RECOVERY_PEPPER 都要另存到主机之外，并且不要和备份放在一起。
set -eu
DIR=${SIM_DIR:-/opt/sim}
cd "$DIR"
if [ -f backup.env ]; then . ./backup.env; fi
PROM_DIR=${TEXTFILE_DIR:-/opt/node-exporter/textfile}
PROM_FILE=${BACKUP_METRICS_FILE:-$PROM_DIR/sim_backup.prom}
label=${1:+-$1}
umask 077
mkdir -p data/backups
base="data/backups/sim-$(date +%Y%m%d-%H%M%S)$label.dump"
dc() { SIM_IMAGE=unused docker compose "$@"; }
run_pg_dump() {
  if [ -n "${BACKUP_PG_DUMP_CMD:-}" ]; then
    sh -c "$BACKUP_PG_DUMP_CMD"
  else
    dc exec -T db pg_dump -Fc -U sim sim
  fi
}
run_pg_restore_list() {
  if [ -n "${BACKUP_PG_RESTORE_LIST_CMD:-}" ]; then
    sh -c "$BACKUP_PG_RESTORE_LIST_CMD"
  else
    dc exec -T db pg_restore --list
  fi
}
prom_tmp=""
trap 'rm -f "$base.tmp" "${prom_tmp:-}"' EXIT

run_pg_dump > "$base.tmp"
[ -s "$base.tmp" ] || { echo "备份文件是空的" >&2; exit 1; }
# 能列出目录，说明文件完整、格式正确。
run_pg_restore_list < "$base.tmp" > /dev/null || { echo "备份文件无法读取" >&2; exit 1; }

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
find data/backups -maxdepth 1 -name 'sim-*.dump*' -mtime +14 -delete
echo "备份完成：$DIR/$out"

prom_dir=$(dirname "$PROM_FILE")
(umask 022 && mkdir -p "$prom_dir")
prom_tmp="${PROM_FILE}.tmp"
backup_ts=$(date +%s)
backup_size=$(LC_ALL=C wc -c < "$out" | tr -d ' \t')
printf '%s\n' \
  '# HELP sim_backup_last_success_timestamp_seconds 最近一次备份成功的时间' \
  '# TYPE sim_backup_last_success_timestamp_seconds gauge' \
  "sim_backup_last_success_timestamp_seconds $backup_ts" \
  '# HELP sim_backup_last_size_bytes 最近一次备份文件的大小（字节）' \
  '# TYPE sim_backup_last_size_bytes gauge' \
  "sim_backup_last_size_bytes $backup_size" \
  > "$prom_tmp"
chmod 644 "$prom_tmp"
mv "$prom_tmp" "$PROM_FILE"

if [ -z "${OFFSITE_UPLOAD_CMD:-}" ]; then
  echo "警告：没有配置 OFFSITE_UPLOAD_CMD，备份只在本机，主机坏了会和数据库一起丢" >&2
  exit 3
fi
if sh -c "$OFFSITE_UPLOAD_CMD" _ "$DIR/$out"; then
  echo "已传到主机之外"
else
  echo "警告：传到主机之外失败" >&2
  exit 3
fi
