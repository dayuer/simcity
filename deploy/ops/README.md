# 运营中台（sim-ops）部署手册

目标主机与游戏服务端同机（`root@1.12.75.218`，游戏位于 `/opt/sim`），中台装在 `/opt/ops`，compose 项目名 `ops`，容器名固定 `ops-hub`，监听容器内 `0.0.0.0:8090` 并接入外部网络 `ops-net`。

> 说明：域名 `ops.yaodriver.com` 的 Caddy 站点配置与 IP 白名单由游戏仓库（`daijia-sim`）维护，不在此仓库配置。

---

## 1. 首次安装与第一次登录

### 1.1 主机环境准备

在生产主机上执行：

```sh
# 确认本地已有基础镜像（国内主机拉不到 Docker Hub，沿用游戏侧同款镜像）
docker images | grep -E 'alpine|postgres'

# 创建运维目录与外部互通网络（ops-net 与游戏侧 Caddy 共享）
mkdir -p /opt/ops/data/postgres /opt/ops/data/backups /opt/ops/data/artifacts /opt/ops/data/replays
chmod 700 /opt/ops/data /opt/ops/data/backups
chown -R 10001:10001 /opt/ops/data/artifacts /opt/ops/data/replays
docker network inspect ops-net >/dev/null 2>&1 || docker network create ops-net
```

确保游戏容器（`sim-server`）也接入 `ops-net` 网络（或能通过 `ops-hub.toml` 中的 `gm_base_url` 访问到游戏的 GM 端口）。

### 1.2 写入主机配置与密钥

1. 创建 `/opt/ops/.env`（权限必须为 `600`，参考 [deploy/.env.example](./.env.example)）：

```sh
cat > /opt/ops/.env <<'EOF'
DB_PASSWORD=<强密码>
GM_SECRET_DAIJIA=<至少64位十六进制密钥，与游戏侧一致>
GRAFANA_ADMIN_PASSWORD=<Grafana 管理员强密码>
GITHUB_TOKEN=
RUST_LOG=info
EOF
chmod 600 /opt/ops/.env
```

2. 创建 `/opt/ops/ops-hub.toml`（参考 [deploy/ops-hub.toml.example](./ops-hub.toml.example)）：

```toml
[grant_caps]
cash = 50000
charges = 5
tokens = 5

[prometheus]
url = "http://ops-prometheus:9090"

[games.daijia]
name = "超级代驾"
gm_base_url = "http://sim-server:8081"
```

容器以 `10001` 用户运行，`ops-hub.toml` 不放密钥，必须对它可读，否则 ops-hub 启动即报 `Permission denied`：

```sh
chmod 644 /opt/ops/ops-hub.toml
```

### 1.3 首次发布

在 Mac 上切到已推送的 `main` 分支（工作区必须干净，且安装有 `cargo-zigbuild`、`zig`、Rust `x86_64-unknown-linux-musl` target）：

```sh
git checkout main
git pull --ff-only origin main
./deploy/ops/release.sh
```

`release.sh` 会自动编译静态二进制与前端 `ops/web/dist`，打包上传并在主机上构建镜像、启动 `ops-db` 和 `ops-hub`、做 `/api/health` 健康检查，同时安装每日 `03:30` 的定时备份 `/etc/cron.d/ops`。

### 1.4 创建管理员并首次登录

1. 在主机上执行创建唯一管理员（会交互式输入两次密码，并在终端打印 `otpauth://` URI 与二维码）：

```sh
cd /opt/ops
docker compose exec -it ops-hub /usr/local/bin/ops-hub admin create --username admin
```

2. 用手机验证器 App（1Password / Google Authenticator / Microsoft Authenticator）扫描终端二维码。
3. 打开中台域名（`https://ops.yaodriver.com`），输入用户名 `admin`、密码与 6 位 TOTP 动态码完成登录。

---

## 2. 日常发布（仅从 main）

- **禁止从功能分支直接发布。** `deploy/ops/release.sh` 会校验 `git status --porcelain -- ops deploy/ops`为空且 `git merge-base --is-ancestor HEAD origin/main` 为真。
- 合并 PR 到 `main` 后，在本地执行：

```sh
git checkout main && git pull --ff-only origin main
./deploy/ops/release.sh
```

---

## 3. 回滚

- **自动回滚**：`remote.sh` 在 `docker compose up -d` 后会等待最多 60 秒检查 `/api/health` 与首页，不健康时自动切回 `REVISION` 记录的上一版镜像。
- **手动回滚**：在主机 `/opt/ops` 下执行：

```sh
cd /opt/ops
./rollback.sh            # 退回上一个 release.log 中成功上线的版本
./rollback.sh <短提交>    # 退回指定版本（仅保留最近 3 个镜像）
```

> 若两版之间有不可逆的数据库表结构变更，需配合备份恢复，不能仅靠换程序回滚。

---

## 4. 备份与恢复

- **每日自动备份**：`/etc/cron.d/ops` 每天 `03:30` 运行 `/opt/ops/backup.sh`（避开游戏侧 `03:10` 备份），使用 `pg_dump -Fc` 输出到 `/opt/ops/data/backups/ops-*.dump`，自动校验 `pg_restore --list` 并清理超过 14 天的本地文件。
- **演练恢复（安全，不改线上库）**：

```sh
cd /opt/ops
./restore.sh data/backups/ops-YYYYMMDD-HHMMSS.dump
```

- **正式覆盖恢复**：

```sh
cd /opt/ops
./restore.sh data/backups/ops-YYYYMMDD-HHMMSS.dump --replace
```

---

## 5. 监控栈（Prometheus、node-exporter、Grafana）

中台 compose 内置三个监控服务（镜像均锁死具体版本 tag，禁止 `latest`；**不发布任何宿主机端口**，仅通过 Docker 内网和 `ops-net` 通信）：

| 服务 | 容器名 | 固定镜像 | 职责与挂载 |
| --- | --- | --- | --- |
| Prometheus | `ops-prometheus` | `prom/prometheus:v3.16.0` | 每 15s 采集 `sim-server:9100` 与 `ops-node-exporter:9100`，加载 `deploy/prometheus/rules.yml`，TSDB 存 `/opt/ops/data/prometheus`（保留 30 天） |
| Node Exporter | `ops-node-exporter` | `prom/node-exporter:v1.13.1` | 挂载宿主机 `/` 只读到 `/host`（`--path.rootfs=/host`），并从 `/opt/node-exporter/textfile` 读取 `sim_backup.prom` 等 textfile 指标 |
| Grafana | `ops-grafana` | `grafana/grafana:12.4.16` | 挂在 `ops-net` 3000 端口，由游戏侧 Caddy 反代 `https://ops.yaodriver.com/grafana/`；关闭注册与匿名访问，自动配置 Prometheus 数据源及总览看板 |

- **镜像离线同步**：主机无法直连 Docker Hub；`deploy/ops/release.sh` 在发布前会检查主机是否已有上述三个镜像，若缺少则自动在 Mac 上 `docker pull --platform linux/amd64` 后通过 SSH `docker save | docker load` 传入主机。
- **告警规则与单测**：规则位于 [deploy/prometheus/rules.yml](./prometheus/rules.yml)（`GameDown`、`High5xx`、`SettleFailures`、`HashMismatchHigh`、`DiskLow`、`BackupStale`），全部带 `severity` 标签与中文 `summary` 注释，不启用 Alertmanager、不外发通知；单测位于 [deploy/prometheus/rules_test.yml](./prometheus/rules_test.yml)，由 `scripts/check.sh` 调用 Prometheus 镜像内的 `promtool` 自动校验。
- **Grafana 登录**：用户名为 `admin`，密码读取 `/opt/ops/.env` 的 `GRAFANA_ADMIN_PASSWORD`。
