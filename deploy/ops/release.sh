#!/bin/sh
# 发布 ops-hub 到生产机。在 Mac 上执行（ops/ 与 deploy/ops/ 工作区必须干净，且当前提交必须在 origin/main 上）：
#   deploy/ops/release.sh
# 步骤：构建前端 ops/web/dist → 交叉编译静态 ops-hub → 打包 deploy/、二进制与 dist 传到主机
#       → 主机上 remote.sh：备份、建 ops-net、打镜像、启动、健康检查，失败自动回滚到上一版。
set -eu
HOST=${DEPLOY_HOST:-root@1.12.75.218}
DIR=/opt/ops
TARGET=x86_64-unknown-linux-musl
# 构建与上传时长时间没输出，国内链路会掐掉空闲连接：加保活
ssh() { command ssh -o ServerAliveInterval=20 -o ServerAliveCountMax=6 "$@"; }

# simcity 单仓：以仓库根为基准，git 检查只看 ops/ 与 deploy/ops/
cd "$(dirname "$0")/../.."
if [ -n "$(git status --porcelain -- ops deploy/ops Cargo.toml Cargo.lock)" ]; then
  echo "工作区有未提交的改动：只发布已提交的代码" >&2
  exit 1
fi
# 只从 main 发布：要发的提交必须已经在 origin/main 上（可以是 main 的旧提交，用于回滚）。
# 功能分支、Beluga 任务分支一律不许直接发到生产机——先合进 main、推上去，再从 main 发。
git fetch -q origin main
if ! git merge-base --is-ancestor HEAD origin/main; then
  echo "拒绝发布：$(git rev-parse --short HEAD) 不在 origin/main 上。只从 main 发布（先合进 main 并推送）。" >&2
  exit 1
fi
SHA=$(git rev-parse HEAD)
SHORT=$(git rev-parse --short=12 HEAD)
echo "发布 $SHORT 到 $HOST"

# 1. 构建前端静态资源
(cd ops/web && npm ci --no-audit --no-fund && npm run build)
HTML_BYTES=$(wc -c < ops/web/dist/index.html | tr -d ' ')
ENTRY_JS=$(ls ops/web/dist/assets/index-*.js 2>/dev/null | head -n 1 || true)
JS_BYTES=0
[ -n "$ENTRY_JS" ] && JS_BYTES=$(wc -c < "$ENTRY_JS" | tr -d ' ')
if [ "$HTML_BYTES" -lt 200 ] || [ "$JS_BYTES" -lt 1024 ]; then
  echo "拒绝发布空壳页面：index.html=${HTML_BYTES}B entry_js=${JS_BYTES}B" >&2
  exit 1
fi

# 2. 交叉编译静态链接的 ops-hub
cargo zigbuild --release --locked --target "$TARGET" -p ops-hub
BIN="target/$TARGET/release/ops-hub"
file "$BIN" | grep -q 'statically linked' || { echo "$BIN 不是静态链接，主机上的 alpine 跑不了" >&2; exit 1; }

# 3. 本地构建 replay-worker（主机不联网执行 npm ci）
(cd ops/replay-worker && npm ci --no-audit --no-fund && npm run build)
if [ ! -f ops/replay-worker/dist/main.js ] || [ ! -f ops/replay-worker/dist/night_worker.mjs ]; then
  echo "拒绝发布：replay-worker 构建产物缺失（dist/main.js 或 dist/night_worker.mjs）" >&2
  exit 1
fi

# 4. 打包上传（git archive 只含已提交的 deploy/，再拷入二进制、dist 与 replay-worker 产物及生产依赖）
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
mkdir "$STAGE/deploy"
git archive "$SHA:deploy/ops" | tar -x -C "$STAGE/deploy"
cp "$BIN" "$STAGE/deploy/ops-hub"
cp -R ops/web/dist "$STAGE/deploy/dist"
mkdir -p "$STAGE/deploy/replay-worker"
cp ops/replay-worker/package.json ops/replay-worker/package-lock.json "$STAGE/deploy/replay-worker/"
cp -R ops/replay-worker/dist "$STAGE/deploy/replay-worker/dist"
(cd "$STAGE/deploy/replay-worker" && npm ci --omit=dev --no-audit --no-fund)
(cd "$STAGE/deploy" && shasum -a 256 ops-hub replay-worker/dist/main.js replay-worker/dist/night_worker.mjs > ops-hub.sha256)
COPYFILE_DISABLE=1 tar --no-xattrs -czf "$STAGE/release.tgz" -C "$STAGE" deploy

REL=$DIR/releases/$SHORT
ssh "$HOST" "rm -rf $REL && mkdir -p $REL && tar -xz -C $REL --strip-components=1 && cd $REL && sha256sum -c ops-hub.sha256 >/dev/null" \
  < "$STAGE/release.tgz"

# 5. 确保主机具备固定版本的监控栈镜像（主机无法直连 Docker Hub，缺失时在 Mac 拉取 linux/amd64 并推送）
MON_IMAGES="prom/prometheus:v3.16.0 prom/node-exporter:v1.13.1 grafana/grafana:12.4.16"
for img in $MON_IMAGES; do
  if ! ssh "$HOST" "docker image inspect '$img' >/dev/null 2>&1"; then
    echo "主机缺少监控镜像 ${img}，正在本机拉取 linux/amd64 并上传..."
    docker pull --platform linux/amd64 "$img"
    docker save "$img" | gzip -1 | ssh "$HOST" "gunzip -c | docker load"
  fi
done

ssh "$HOST" "DIR=$DIR SHA=$SHA SHORT=$SHORT sh $REL/remote.sh"
