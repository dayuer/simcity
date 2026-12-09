#!/bin/sh
# 主机上的发布步骤。release.sh 把这次的二进制和 deploy/ 解到 $DIR/releases/$SHORT 后调用：
#   DIR=/opt/sim SHA=<提交> SHORT=<短提交> sh $DIR/releases/$SHORT/remote.sh
# 顺序：加锁 → 检查配置 → 备份 → 打镜像 → 换编排文件 → 启动 → 健康检查（失败回滚上一版）→ 装定时备份 → 清理旧版本。
# 数据库不回滚（迁移回不去），需要时用这次的备份恢复（games/daijia/docs/ops/launch-checklist.md）。
set -eu
: "${DIR:?}" "${SHA:?}" "${SHORT:?}"
REL=$DIR/releases/$SHORT
DOMAIN=sim.yaodriver.com
log() { echo "$(date '+%F %T') $*"; }
cd "$DIR"
exec 9>"$DIR/.release.lock"
flock -n 9 || { log "另一个发布正在进行，退出" >&2; exit 1; }

# ---- 配置：缺了就在动任何东西之前停下
[ -f .env ] || { log "缺 $DIR/.env（DB_PASSWORD、RECOVERY_PEPPER、ORIGIN）" >&2; exit 1; }
chmod 600 .env
for k in DB_PASSWORD RECOVERY_PEPPER ORIGIN; do
  grep -q "^$k=." .env || { log ".env 缺 $k" >&2; exit 1; }
done
mkdir -p data/backups data/caddy && chmod 700 data data/backups
# node-exporter 文本指标目录（backup.sh 写 sim_backup.prom）
mkdir -p /opt/node-exporter/textfile && chmod 755 /opt/node-exporter/textfile
result() { log "release $SHA $1" >> data/release.log; }

# ---- 备份：新版本启动会跑数据库迁移
# 退出码 3 表示备份成功、只是没传到主机之外，不挡发布。
if [ -n "$(docker ps -q -f name='^sim-db-1$')" ]; then
  SIM_DIR=$DIR sh "$REL/backup.sh" "pre-$SHORT" || [ $? -eq 3 ]
fi

# ---- 打镜像（主机上只做 COPY，不编译）
IMAGE=sim-server:$SHORT
docker build -q -t "$IMAGE" "$REL" >/dev/null
PREV=$(cat REVISION 2>/dev/null || true)
PREV_IMAGE=${PREV:+sim-server:$PREV}

# ---- 换编排和运维脚本（主机上的 /opt/sim 只认这几份）
cp "$REL/docker-compose.yml" docker-compose.yml.new && mv docker-compose.yml.new docker-compose.yml
cat "$REL/Caddyfile" > Caddyfile # 原地写：proxy 容器按文件挂载，换 inode 它看不到
for f in backup.sh restore.sh rollback.sh; do
  cp "$REL/$f" "$f" && chmod 700 "$f"
done

# 健康检查直接进 server 容器，不经过 proxy：首次发布时证书可能还没签下来，不能因此判失败。
healthy() {
  i=0
  while [ "$i" -lt 30 ]; do
    if docker exec sim-server wget -qO- -T 5 http://127.0.0.1:8080/api/health >/dev/null 2>&1; then
      html=$(docker exec sim-server wget -qO- -T 5 http://127.0.0.1:8080/ 2>/dev/null || true)
      js_path=$(printf '%s' "$html" | sed -n 's/.*src="\(\/assets\/index-[^"]*\.js\)".*/\1/p' | head -n 1)
      if [ -n "$js_path" ]; then
        # 入口只是首页和剧本加载器（约 5 KB），剧本代码在按需加载的 chunk 里；构建出空壳时入口不到 1 KB。
        js_bytes=$(docker exec sim-server wget -qO- -T 5 "http://127.0.0.1:8080$js_path" 2>/dev/null | wc -c | tr -d ' ')
        [ "${js_bytes:-0}" -ge 2048 ] && return 0
      fi
    fi
    i=$((i + 1)); sleep 2
  done
  return 1
}

rollback() {
  log "发布失败：$1" >&2
  docker logs --tail 30 sim-server >&2 2>&1 || true
  result "fail: $1"
  if [ -z "$PREV_IMAGE" ]; then log "没有上一版可回滚" >&2; exit 1; fi
  SIM_IMAGE=$PREV_IMAGE docker compose up -d --remove-orphans >&2
  if healthy; then
    log "已回滚到 $PREV，健康检查通过" >&2
    result "rolled back to $PREV"
  else
    log "回滚后仍不健康，需要人工处理" >&2
    result "rollback unhealthy"
  fi
  exit 1
}

docker network inspect ops-net >/dev/null 2>&1 || docker network create ops-net >/dev/null
SIM_IMAGE=$IMAGE docker compose up -d --remove-orphans || rollback "compose up 出错"
healthy || rollback "健康检查 60 秒内未通过"
docker exec sim-proxy caddy reload --config /etc/caddy/Caddyfile >/dev/null 2>&1 || log "proxy 重载 Caddyfile 失败（首次启动时可忽略）" >&2
echo "$SHORT" > REVISION
result ok

# ---- 每天 03:10 备份
cat > /etc/cron.d/sim <<CRON
# 由 sim 的 deploy/remote.sh 生成，改这里没用，改仓库里的 remote.sh
PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
10 3 * * * root sh $DIR/backup.sh >> $DIR/data/backup.log 2>&1
CRON
chmod 644 /etc/cron.d/sim

# ---- 只留最近 3 个版本（目录和镜像），当前版本和上一版总在其中
ls -1t releases | tail -n +4 | while read -r old; do
  rm -rf "releases/$old"
  docker rmi "sim-server:$old" >/dev/null 2>&1 || true
done
log "发布完成：https://$DOMAIN（$SHORT）"
