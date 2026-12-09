#!/bin/sh
# 主机上的发布步骤。release.sh 把二进制、dist 与 deploy/ 解到 $DIR/releases/$SHORT 后调用：
#   DIR=/opt/ops SHA=<提交> SHORT=<短提交> sh $DIR/releases/$SHORT/remote.sh
# 顺序：加锁 → 检查配置 → 确保 ops-net → 备份 → 打镜像 → 换编排文件 → 启动 → 健康检查（失败回滚上一版）→ 装定时备份 → 清理旧版本。
set -eu
: "${DIR:?}" "${SHA:?}" "${SHORT:?}"
REL=$DIR/releases/$SHORT
log() { echo "$(date '+%F %T') $*"; }
cd "$DIR"
exec 9>"$DIR/.release.lock"
flock -n 9 || { log "另一个发布正在进行，退出" >&2; exit 1; }

# ---- 配置检查：缺了就在动任何东西之前停下
[ -f .env ] || { log "缺 $DIR/.env（DB_PASSWORD、GM_SECRET_DAIJIA、GRAFANA_ADMIN_PASSWORD）" >&2; exit 1; }
chmod 600 .env
for k in DB_PASSWORD GM_SECRET_DAIJIA GRAFANA_ADMIN_PASSWORD; do
  grep -q "^$k=." .env || { log ".env 缺 $k" >&2; exit 1; }
done
[ -f ops-hub.toml ] || { log "缺 $DIR/ops-hub.toml（参考 deploy/ops-hub.toml.example）" >&2; exit 1; }

mkdir -p data/postgres data/backups data/artifacts data/replays data/prometheus data/grafana /opt/node-exporter/textfile && chmod 700 data data/backups
chown -R 10001:10001 data/artifacts data/replays
chown -R 65534:65534 data/prometheus
chown -R 472:472 data/grafana
result() { log "release $SHA $1" >> data/release.log; }

# ---- 外部网络 ops-net：与游戏容器互通
docker network inspect ops-net >/dev/null 2>&1 || docker network create ops-net >/dev/null

# ---- 备份：新版本启动可能执行数据库迁移
if [ -n "$(docker ps -q -f name='^ops-ops-db-1$')" ]; then
  OPS_DIR=$DIR sh "$REL/backup.sh" "pre-$SHORT"
fi

# ---- 打镜像（主机上只做 COPY，不编译）
IMAGE=ops-hub:$SHORT
WORKER_IMAGE=replay-worker:$SHORT
docker build -q -t "$IMAGE" "$REL" >/dev/null
docker build -q -f "$REL/Dockerfile.replay-worker" -t "$WORKER_IMAGE" "$REL" >/dev/null
PREV=$(cat REVISION 2>/dev/null || true)
PREV_IMAGE=${PREV:+ops-hub:$PREV}
PREV_WORKER_IMAGE=""
if [ -n "$PREV" ] && docker image inspect "replay-worker:$PREV" >/dev/null 2>&1; then
  PREV_WORKER_IMAGE="replay-worker:$PREV"
fi

# ---- 更新编排、监控配置和运维脚本
cp "$REL/docker-compose.yml" docker-compose.yml.new && mv docker-compose.yml.new docker-compose.yml
mkdir -p prometheus
cp "$REL/prometheus/prometheus.yml" prometheus/prometheus.yml.new && mv prometheus/prometheus.yml.new prometheus/prometheus.yml
cp "$REL/prometheus/rules.yml" prometheus/rules.yml.new && mv prometheus/rules.yml.new prometheus/rules.yml
rm -rf grafana.new && cp -R "$REL/grafana" grafana.new
rm -rf grafana && mv grafana.new grafana
chmod -R a+rX prometheus grafana
for f in backup.sh restore.sh rollback.sh; do
  cp "$REL/$f" "$f" && chmod 700 "$f"
done

healthy() {
  i=0
  while [ "$i" -lt 30 ]; do
    if docker exec ops-hub wget -qO- -T 5 http://127.0.0.1:8090/api/health >/dev/null 2>&1; then
      html=$(docker exec ops-hub wget -qO- -T 5 http://127.0.0.1:8090/ 2>/dev/null || true)
      worker_running=$(docker inspect -f '{{.State.Running}}' replay-worker 2>/dev/null || true)
      if printf '%s' "$html" | grep -q '<div id="root"></div>' && [ "$worker_running" = "true" ]; then
        return 0
      fi
    fi
    i=$((i + 1)); sleep 2
  done
  return 1
}

rollback() {
  log "发布失败：$1" >&2
  docker logs --tail 30 ops-hub >&2 2>&1 || true
  docker logs --tail 30 replay-worker >&2 2>&1 || true
  result "fail: $1"
  if [ -z "$PREV_IMAGE" ]; then log "没有上一版可回滚" >&2; exit 1; fi
  OPS_IMAGE=$PREV_IMAGE REPLAY_WORKER_IMAGE=${PREV_WORKER_IMAGE:-$WORKER_IMAGE} docker compose up -d --remove-orphans >&2
  if healthy; then
    log "已回滚到 ${PREV}，健康检查通过" >&2
    result "rolled back to $PREV"
  else
    log "回滚后仍不健康，需要人工处理" >&2
    result "rollback unhealthy"
  fi
  exit 1
}

OPS_IMAGE=$IMAGE REPLAY_WORKER_IMAGE=$WORKER_IMAGE docker compose up -d --remove-orphans || rollback "compose up 出错"
docker restart ops-prometheus ops-grafana >/dev/null 2>&1 || true
healthy || rollback "健康检查 60 秒内未通过"
echo "$SHORT" > REVISION
result ok

# ---- 每天 03:30 备份（游戏在 03:10，错开 20 分钟）
cat > /etc/cron.d/ops <<CRON
# 由 sim-ops 的 deploy/remote.sh 生成，改这里没用，改仓库里的 remote.sh
PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
30 3 * * * root sh $DIR/backup.sh >> $DIR/data/backup.log 2>&1
CRON
chmod 644 /etc/cron.d/ops

# ---- 只留最近 3 个版本（目录和镜像），当前版本和上一版总在其中
ls -1t releases | tail -n +4 | while read -r old; do
  rm -rf "releases/$old"
  docker rmi "ops-hub:$old" >/dev/null 2>&1 || true
  docker rmi "replay-worker:$old" >/dev/null 2>&1 || true
done
log "发布完成：ops-hub / replay-worker ($SHORT)"
