#!/bin/sh
# 发布 sim 服务端到生产机。在 Mac 上执行（apps/ games/daijia/ platform/ deploy/sim/ 工作区必须干净，发布的就是当前提交，且必须在 origin/main 上）：
#   deploy/sim/release.sh
# 步骤：构建前端 → 交叉编译静态 server（嵌入 apps/web/dist）→ 打包 deploy/ 与二进制传到主机
#       → 主机上 remote.sh：备份、打镜像、启动、健康检查，失败自动回滚到上一版。
# 主机要求：/opt/sim/.env（DB_PASSWORD、RECOVERY_PEPPER、ORIGIN，600）、本地已有 alpine:3.22、postgres:17-alpine 与 caddy:2-alpine（主机拉不到 Docker Hub，走腾讯云镜像源）、
# 域名 sim.yaodriver.com 已解析到本机、80/443 对外开放（证书由 proxy 容器里的 Caddy 自动申请）。说明见 games/daijia/docs/ops/launch-checklist.md。
set -eu
HOST=${DEPLOY_HOST:-root@1.12.75.218}
DIR=/opt/sim
TARGET=x86_64-unknown-linux-musl
# 构建与上传时长时间没输出，国内链路会掐掉空闲连接：加保活
ssh() { command ssh -o ServerAliveInterval=20 -o ServerAliveCountMax=6 "$@"; }

# simcity 单仓：以仓库根为基准，git 检查只看 sim 服务端涉及的目录
cd "$(dirname "$0")/../.."
if [ -n "$(git status --porcelain -- apps platform games deploy/sim Cargo.toml Cargo.lock)" ]; then
  echo "工作区有未提交的改动：只发布已提交的代码" >&2
  exit 1
fi
# 只从 main 发布：要发的提交必须已经在 origin/main 上（可以是 main 的旧提交，用于回滚）。
# 功能分支、Beluga 的任务分支一律不许直接发到生产机——先合进 main、推上去，再从 main 发。
git fetch -q origin main
if ! git merge-base --is-ancestor HEAD origin/main; then
  echo "拒绝发布：$(git rev-parse --short HEAD) 不在 origin/main 上。只从 main 发布（先合进 main 并推送）。" >&2
  exit 1
fi
SHA=$(git rev-parse HEAD)
SHORT=$(git rev-parse --short=12 HEAD)
echo "发布 $SHORT 到 $HOST"

# 前端先构建：server 编译时用 rust-embed 把 apps/web/dist 嵌进二进制
(cd apps/web && npm ci --no-audit --no-fund && npm run build)
HTML_BYTES=$(wc -c < apps/web/dist/index.html | tr -d ' ')
# 入口 index-*.js 只是首页和剧本加载器，剧本代码在按需加载的 chunk 里，所以数全部 JS 的大小。
ENTRY_JS=$(ls apps/web/dist/assets/index-*.js 2>/dev/null | head -n 1 || true)
JS_BYTES=$(cat apps/web/dist/assets/*.js 2>/dev/null | wc -c | tr -d ' ')
if [ "$HTML_BYTES" -lt 2000 ] || [ -z "$ENTRY_JS" ] || [ "$JS_BYTES" -lt 102400 ]; then
  echo "拒绝发布空壳页面：index.html=${HTML_BYTES}B entry_js=${ENTRY_JS:-无} 全部 JS=${JS_BYTES}B" >&2
  exit 1
fi
cargo zigbuild --release --locked --target "$TARGET" -p server --bin server --bin reset_daijia_saves
BIN=target/$TARGET/release/server
RESET_BIN=target/$TARGET/release/reset_daijia_saves # 一次性旧存档重置工具，随镜像发（负责人在容器里手动跑）
for b in "$BIN" "$RESET_BIN"; do
  file "$b" | grep -q 'statically linked' || { echo "$b 不是静态链接，主机上的 alpine 跑不了" >&2; exit 1; }
done

# 打成一个包再传：二进制 + deploy/（git archive，只含已提交内容）
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
mkdir "$STAGE/deploy"
git archive "$SHA:deploy/sim" | tar -x -C "$STAGE/deploy"
cp "$BIN" "$STAGE/deploy/server"
cp "$RESET_BIN" "$STAGE/deploy/reset_daijia_saves"
(cd "$STAGE/deploy" && shasum -a 256 server reset_daijia_saves > server.sha256)
COPYFILE_DISABLE=1 tar --no-xattrs -czf "$STAGE/release.tgz" -C "$STAGE" deploy # 不带 macOS 扩展属性，主机 tar 不报警告

REL=$DIR/releases/$SHORT
ssh "$HOST" "rm -rf $REL && mkdir -p $REL && tar -xz -C $REL --strip-components=1 && cd $REL && sha256sum -c server.sha256 >/dev/null" \
  < "$STAGE/release.tgz"
ssh "$HOST" "DIR=$DIR SHA=$SHA SHORT=$SHORT sh $REL/remote.sh"

# 归档 sim wasm 与配置到中台 incoming 目录（失败只打警告，不挡发布）
archive_to_ops() {
  mkdir -p "$STAGE/ops-artifact"
  cp games/daijia/web/wasm/node/daijia.js games/daijia/web/wasm/node/daijia_bg.wasm platform/config/city.jsonc games/daijia/config/daijia.jsonc "$STAGE/ops-artifact/"
  (cd "$STAGE/ops-artifact" && SHA="$SHA" node -e '
    const sim = require("./daijia.js");
    sim.install_default_config();
    const meta = {
      game: "daijia",
      buildSha: process.env.SHA,
      simVersion: sim.sim_version(),
      configHash: sim.config_hash(),
      builtAt: new Date().toISOString(),
    };
    process.stdout.write(JSON.stringify(meta, null, 2) + "\n");
  ') > "$STAGE/ops-artifact/meta.json"
  COPYFILE_DISABLE=1 tar --no-xattrs -czf "$STAGE/ops-artifact.tgz" -C "$STAGE/ops-artifact" .
  OPS_INCOMING="/opt/ops/data/artifacts/incoming"
  OPS_DEST="$OPS_INCOMING/daijia/$SHA"
  # 中台容器以 10001 用户运行，登记完要删掉这个目录；READY 之前把目录交给它，否则清理时 Permission denied
  OPS_UID=10001
  ssh "$HOST" "mkdir -p '$OPS_DEST' && tar -xz -C '$OPS_DEST' && chown $OPS_UID:$OPS_UID '$OPS_INCOMING' '$OPS_INCOMING/daijia' && chown -R $OPS_UID:$OPS_UID '$OPS_DEST' && touch '$OPS_DEST/READY'" < "$STAGE/ops-artifact.tgz"
}

if ! archive_to_ops; then
  echo "警告：归档 wasm 到中台失败（不影响本次发布，中台不可达或目录未就绪）" >&2
fi
