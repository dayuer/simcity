# 上线与运维（sim · 夜鹰代驾服务端）

生产：`https://sim.yaodriver.com`，主机 `1.12.75.218`（Debian 13，腾讯云）。这台机器只跑 sim，所有服务都在 docker 容器里，**主机上不装 nginx、certbot 等独立服务**。2026-11 从旧机 123.207.79.205 迁来，旧库没有搬，新机是全新数据库。

## 0. 结构

- `/opt/sim`：一个 docker compose 项目（项目名 `sim`），三个容器：
  - `db`：`postgres:17-alpine`，数据在 `/opt/sim/data/postgres`；
  - `server`（容器名 `sim-server`）：镜像 `sim-server:<提交>`，以 uid 10001 运行，**不发布端口**；
  - `proxy`（容器名 `sim-proxy`）：`caddy:2-alpine`，占宿主机 80/443，自动向 Let's Encrypt 申请并续期 `sim.yaodriver.com` 的证书（存在 `/opt/sim/data/caddy`），转给 `sim-server:8080`。配置是 `deploy/Caddyfile`。
- 对外：域名 `sim.yaodriver.com` 解析到本机；腾讯云安全组和主机防火墙要放行 TCP 80、443。
- 配置：`/opt/sim/.env`（600，只在主机上）：`DB_PASSWORD`、`RECOVERY_PEPPER`（**丢了或改了，已有恢复码全部失效**）、`ORIGIN=https://sim.yaodriver.com`、可选 `RUST_LOG`。
- 版本：`/opt/sim/REVISION` 是当前版本，`/opt/sim/releases/` 保留最近 3 个版本，`/opt/sim/data/release.log` 记每次发布结果。

## 1. 发布（每次上线）

在 Mac 上、仓库根目录、工作区干净时：

```sh
deploy/release.sh
```

它会：构建前端 → `cargo zigbuild` 交叉编译静态链接的 `server`（嵌入 `apps/web/dist`）→ 连同 `deploy/` 传到主机 `/opt/sim/releases/<提交>` 并校验 sha256 → 在主机上执行 `deploy/remote.sh`：

1. 加锁，检查 `.env` 三项，缺了就在动任何东西之前退出；
2. `backup.sh` 先备份数据库（新版本启动会跑迁移）；
3. 用主机本地的 `alpine:3.22` 打镜像 `sim-server:<提交>`（主机拉不到 Docker Hub，也不在 2 核主机上编译）；
4. 换 `/opt/sim/docker-compose.yml`、`backup.sh`，`docker compose up -d`；
5. 60 秒内 `sim-server` 容器内的 `/api/health` 和首页资源不通（不经 proxy，首次发布时证书可能还没签下来）就**自动回滚到上一版镜像**；数据库不回滚，需要时用第 2 步的备份恢复（第 3.1 节）。
6. 把 `backup.sh`、`restore.sh`、`rollback.sh` 装到 `/opt/sim`。

镜像里还带一个一次性工具 `reset_daijia_saves`：把所有代驾存档换成新开局（每人重抽地图，保留排行榜累计、夜晚储备、出车令，作废进行中的夜晚）。存档结构不兼容的那次发版（历史线 v63）成功后、由负责人手动跑：先不带参数干跑看行数，再加 `--yes`：

```sh
docker exec sim-server reset_daijia_saves
docker exec sim-server reset_daijia_saves --yes
```

需要的本机工具：`cargo-zigbuild`、`zig`、rust 目标 `x86_64-unknown-linux-musl`、node/npm。

## 2. 回滚

发版失败时 `remote.sh` 会自动退回上一版。上线成功之后才发现问题，手动退回：

```sh
/opt/sim/rollback.sh              # 退回最近一个上线成功、且不是当前版本的版本
/opt/sim/rollback.sh <短提交>     # 退回指定版本；releases/ 只留最近 3 个，更早的镜像已删
```

要输入 `yes` 确认。只换程序，数据库不动。退回的版本起不来时，会自动切回原来的版本。

**不能退回的情况**：这两个版本之间升过 `SIM_VERSION`，或者有删列、改类型的迁移。这时旧程序读新数据不安全，只能往前修。

## 3. 备份

`/etc/cron.d/sim` 每天 03:10 执行 `/opt/sim/backup.sh`；每次发版前 `remote.sh` 也会先备份一次（文件名带 `pre-<提交>`）。

`backup.sh` 做的事：

1. 容器内 `pg_dump -Fc` 到 `/opt/sim/data/backups/sim-*.dump`，权限 600。
2. 校验备份能读。
3. 可选：加密。
4. 原子写出 `/opt/node-exporter/textfile/sim_backup.prom`（`sim_backup_last_success_timestamp_seconds` 与 `sim_backup_last_size_bytes`），供中台 `/opt/ops` 的 `node-exporter` textfile collector 采集并用于「备份超过 26 小时未成功」告警；若备份失败则保持该文件不动，使时间戳变旧以触发告警。
5. 可选：传到主机之外。
6. 删除 14 天前的备份。

退出码：0 成功；3 备份成功但没传到主机之外；其他是失败。发版时遇到退出码 3 不会挡住发布。日志在 `/opt/sim/data/backup.log`。

**备份现在只在这台主机上，主机坏了会和数据库一起丢。** 在 `/opt/sim/backup.env`（权限 600，只在主机上）里配置：

```sh
# 把备份传到主机之外。备份文件的完整路径是 $1。腾讯云对象存储的例子（先装好并配置 coscli）：
OFFSITE_UPLOAD_CMD='coscli cp "$1" cos://<桶名>/sim/'
# 可选：加密。口令文件权限 600
BACKUP_PASSPHRASE_FILE=/opt/sim/backup.pass
```

- [ ] `RECOVERY_PEPPER`（在 `/opt/sim/.env`）另存一份到主机之外，并且不要和数据库备份放在一起。丢了它，所有恢复码作废，备份也救不回来。
- [ ] 配了加密的话，口令文件同样另存一份到主机之外。

迁到容器之前的旧数据和配置归档在 `/opt/sim/data/backups/legacy/`。没有 WAL 归档，只能恢复到最近一次备份。

## 3.1 恢复

**演练**（不动线上库）：

```sh
/opt/sim/restore.sh "$(ls -t /opt/sim/data/backups/sim-*.dump* | head -1)"
```

它把备份恢复到临时库，打印 `players`、`saves`、`runs`（迁移 0020 之前的备份里叫 `nights`）、`ledger` 的行数和迁移版本，再列出线上库的同样数字供对照，最后删掉临时库。

**正式恢复**（覆盖线上库，备份之后的数据全部丢失，最后手段）：

```sh
/opt/sim/restore.sh <备份文件> --replace
```

要输入 `sim` 确认。它的顺序是：

1. 先备份现在的库（文件名带 `pre-restore`）。
2. 停 server。
3. 恢复。
4. 启动 server。
5. 等健康检查通过。

加密的 `.enc` 备份会用 `backup.env` 里的口令自动解密。

## 4. 验收（每次上线都看）

- `cd /opt/sim && SIM_IMAGE=unused docker compose ps`：`db` 为 healthy，`server` 为 Up。
- `curl -s https://sim.yaodriver.com/api/health` 返回 `{"ok":true}`；浏览器打开 `https://sim.yaodriver.com/` 能登录。
- `cat /opt/sim/REVISION` 等于这次发布的提交。
- 日志无 `ERROR`：`docker logs --since 10m sim-server`。

## 5. 注意

- 不要 `docker compose down -v`，不要 `docker volume prune` / `system prune`。
- 主机直连 Docker Hub 不通，走腾讯云镜像源（`/etc/docker/daemon.json`），`docker pull postgres:17-alpine` 等可以直接拉。
- 改 `deploy/Caddyfile` 后随下一次发布生效（`remote.sh` 会让 proxy 重载）。

## 6. 运营中台（GM 接口与 ops.yaodriver.com）

- **GM_SECRET 生成、存放与轮换**：
  - 使用 `openssl rand -hex 32` 生成 32 字节（64 个十六进制字符）密钥。
  - 同时写入主机的 `/opt/sim/.env`（`GM_SECRET=<hex>`）与 `/opt/ops/.env`（`GM_SECRET_DAIJIA=<hex>`），两边必须一致。
  - 建议每季度轮换一次（更新两边 `.env` 后重启 `sim-server` 与 `ops-hub`）。
- **OPS_ALLOW_IPS 白名单配置**：
  - 在主机 `/opt/sim/.env` 中填写 `OPS_ALLOW_IPS`，多个 IP 或 CIDR 用空格分隔（例如 `OPS_ALLOW_IPS="1.2.3.4/32 5.6.7.0/24"`）。
  - 未设置时默认仅放行 `127.0.0.1/32`（外网默认全部返回 `403`）。
  - 修改 `/opt/sim/.env` 后需重建 `proxy` 容器使环境变量生效：`cd /opt/sim && SIM_IMAGE=sim-server:$(cat REVISION) docker compose up -d proxy`。
- **合并前核对项**：
  - 合入 `main` 前，确认 `sim-ops` 已推送 `ops-protocol-v0.1.0` tag，并将 `server/crates/server/Cargo.toml` 中的 `ops-protocol` 依赖从本地路径切回 `git = "https://github.com/dayuer/sim-ops.git", tag = "ops-protocol-v0.1.0"`。
