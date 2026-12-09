# 演练记录（主机 123.207.79.205，DS-35）

本页只记录过程和结果，不含任何密码、密钥或令牌。

## 1. 部署（从零）

- 主机：Debian 13，2 核，3.7 GB 内存。端口 80、443 已被其他项目（容器 tongxuelu-nginx）占用，本服务使用 8443。
- 二进制：在 Mac 上用 `cargo zigbuild --release --target x86_64-unknown-linux-musl -p server` 交叉编译（静态链接，含 client/dist）。
  - 原因：主机上的 cargo 无法完成 crates.io 索引更新（IPv6 与索引的网络问题），也无法在 2 核主机上在合理时间内完成构建。
  - 校验：上传前后的 sha256 一致（`8cf5e0a0…be90`）。
- 上传：主机的上行很慢（约 3–8 KB/s），整包 3.2 MB 分 7 个 512 KB 分片上传，分片级重试；主机上拼接后校验 sha256。
- 配置：`/etc/daijia/env`（权限 640，属组 daijia），密钥在主机上生成，不进仓库。
  - 发现的问题：`/etc/daijia` 原先是 750 root:root，服务用户读不到密钥文件，服务启动失败（日志写明了是 `k1` 公钥读取失败）。修复：目录改为 750 root:daijia。
- Nginx：Debian 默认站点占用 80，已删除该默认站点的软链接（只影响 Nginx 自身，不动其他服务）。本站点监听 8443。
- 防火墙：主机 ufw 默认只放行 22、80、443。已执行 `ufw allow 8443/tcp`。
- 结果：
  - 本机 `curl -sk https://127.0.0.1:8443/api/health` → `{"ok":true}`
  - 本机 `curl -sk https://127.0.0.1:8443/` → 200，`text/html`
  - 从外网访问 `https://123.207.79.205:8443/` 超时：腾讯云控制台的安全组没有放行 8443。**这一步需要你在控制台放行 TCP 8443（来源 0.0.0.0/0）后，我再从外网验收。**

## 2. 数据库恢复演练

时间：2026-11-20 00:03 左右（主机时间）。

| 步骤 | 结果 |
|---|---|
| 1. 测试数据：通过本机 API 建 3 个匿名账号（测试数据，服务刚上线，没有真实玩家） | 3 × 201 |
| 2. `/opt/daijia/bin/backup.sh`（pg_dump -Fc，保留 14 天） | 备份成功，文件权限 600（root） |
| 3. 建临时库 `daijia_restore_drill`，用 `pg_restore` 恢复（以 root 把文件管道输入，保持备份权限不变） | 恢复成功 |
| 4. 行数对比（线上 / 恢复后） | players 3/3，saves 3/3，sessions 3/3，nights 0/0，ledger 0/0 |
| 5. 恢复后的迁移记录 | 1 init、2 anon_accounts |
| 6. 恢复后的恢复码 hash 数量 | 3（与线上一致） |
| 7. 删除临时库 | 完成 |

注意：
- 备份是每日一次的整库快照。**没有开启 WAL 归档，所以只能恢复到最近一次备份，不能按时间点恢复。** 检查单第 7 节已写明。
- 第一次演练时线上没有数据，行数全是 0，所以第二次先建了测试账号。

## 3. 灰度替换二进制（5 秒内恢复）

方法：把当前二进制复制成 `server.next`，用 `mv` 原子替换为 `server`，然后 `systemctl restart daijia`。

- 替换和重启的时间线（来自 `journalctl -u daijia`）：
  - 16:03:30.076 收到停止信号（`收到停止信号，停止接受新连接`）
  - 16:03:30.076 已优雅退出
  - 16:03:30.139 开始监听（`开始监听 127.0.0.1:8080`）
  - 中断时长约 **0.06 秒**，远低于 5 秒。
- 说明：用 0.1 秒间隔的健康检查探测时没有抓到中断，因为这个间隔比中断还粗。以上数字以 journal 为准。
- 替换的是同一个构建产物（这次演练没有新版本），所以检验的是替换和重启流程，不是版本差异。

## 4. 仍未完成

- 外网访问验收（见第 1 节，等待安全组放行 8443）。
- 备案通过后的域名和正式证书切换（检查单第 9 节，未执行，符合要求）。

## DS-97：接上真实 sim 的版本上线（2026-11-20）

- 构建：`cargo zigbuild --release --target x86_64-unknown-linux-musl -p server`（本机），静态链接，sha256 `d59a0e67…2e75`，上传分片 13 个后在主机核对一致。
- 备份：上线前 `backup.sh` 生成 `daijia-20261120-011931.dump`。
- 替换：`install` 到 `server.next` 再 `mv` 原子替换，`systemctl restart daijia`。`Stopped` 到 `Started` 在同一秒内完成（journalctl 01:19:32），远低于 5 秒。
- 迁移：启动时 `0003_drop_driver_side` 执行成功（`_sqlx_migrations` 中 1、2、3 均为成功），`players` 不再有 driver_id、account_source、accepting_orders、busy_ts、revoked_before_iat，`used_tickets` 已删除。
- 配置：从 `/etc/daijia/env` 删除 `TICKET_KEYS`、`ADMIN_SECRET` 两行（未输出任何值）；剩余 `DATABASE_URL`、`LISTEN`、`METRICS_LISTEN`、`ORIGIN`、`RECOVERY_PEPPER`、`RUST_LOG`。
- 验证（主机回环）：`/api/health` 返回 `{"ok":true}`（8080 和经 nginx 的 8443）；根路径 200。
- 验证（经 SSH 隧道走 nginx 8443）：`scripts/curl-walkthrough.sh` 全部通过（登录 201、hire、开夜、诚实提交 hashMatch=true、篡改提交 hashMatch=false、现金与本地 sim 一致）。报告见 `.beluga/reports/b-curl-proof.md`。
- 未完成：从公网 IP:8443 直连需要在腾讯云安全组放行 TCP 8443（DS-96，由用户操作）。
