# 运维脚本的本机验证记录

日期：2026-11-20。对象：`deploy/backup.sh`（改写）、`deploy/restore.sh`、`deploy/rollback.sh`（新增），以及 `deploy/remote.sh` 里调用它们的两处改动。这三个脚本是从 PR 2 那套部署脚本里挑出能用的部分，按生产结构（`/opt/sim`、项目 `sim`、数据库服务 `db`）重写的。

本记录不含任何密码、密钥或令牌。

## 环境

开发机上的一个测试目录，结构和生产相同：

- 编排文件就是 `deploy/docker-compose.yml`，只替换了四处，避免和本机别的东西冲突：
  - 路径 `/opt/sim` 换成测试目录；
  - 项目名 `sim` 换成 `simt`；
  - 容器名 `sim-server` 换成 `simt-server`；
  - 外部网络 `edge` 换成 `simt-edge`。
- 另外给 server 映射了一个只在本机可访问的端口，用来做健康检查。生产上的健康检查走同学录的 Nginx，本机没有。
- 数据库：`postgres:17-alpine`，数据在绑定挂载的目录里，和生产一样。
- 程序镜像：本机已有的 x86_64 后台镜像，改标签成 `sim-server:<12 位>`；另做了一个启动即退出的坏镜像。
- 健康检查地址用 `HEALTH_URL` 指到本机端口；生产上不设这个变量，走 `https://sim.yaodriver.com`。

跑完后已删除测试容器、网络、目录和镜像标签。

## 通过的用例

| # | 操作 | 结果 |
|---|---|---|
| 1 | 没有 `backup.env` 时 `backup.sh` | 生成 `.dump`，校验通过，打印警告，退出码 3 |
| 2 | 配置加密口令和异地命令后 `backup.sh manual` | 生成 `.dump.enc`（文件头 `Salted__`），复制到「异地」目录，退出码 0 |
| 3 | 新建两个账号后，用第 2 步的备份 `restore.sh <备份>` | 演练库 players 1 行、线上 3 行，迁移版本都是 4；演练库随后被删除 |
| 4 | `restore.sh <备份> --replace`，确认时输错 | 取消，线上 players 仍是 3 |
| 5 | `restore.sh <备份> --replace --yes` | 先生成 `pre-restore` 备份 → 停 server → 恢复 → 启 server → 健康检查通过；players 回到 1 |
| 6 | `rollback.sh --yes`（当前 aaa1，release.log 里 aaa2 也是 ok） | 退回 aaa2，`REVISION` 更新，release.log 记一行 ok |
| 7 | `rollback.sh <坏镜像> --yes` | 健康检查失败 → 自动切回 aaa2 → 服务正常；`REVISION` 不变；release.log 记一行 fail |
| 8 | `rollback.sh <不存在的镜像>` | 拒绝，退出码 1 |
| 9 | 第 7 步之后再 `rollback.sh --yes` | 跳过失败过的坏版本，退回 aaa1 |
| 10 | `rollback.sh` 不带 `--yes`，确认时输错 | 取消 |
| — | `shellcheck -s sh` 全部脚本 | 只剩提示级别的信息（主机上才有的配置文件、ssh 里故意在本地展开的变量） |

## 验证中发现并已修好的问题

`rollback.sh` 第一版：退回的目标起不来时只报错，服务会停在坏版本上；而 `REVISION` 还记着原版本，想手动切回去会被「当前已经是这个版本」挡住。改成失败时自动切回原版本。用例 7 验证。

## 没有验证的

- `remote.sh` 的两处改动：发版前备份带标签、退出码 3 不挡发布；把三个脚本装到 `/opt/sim`。原因是 `remote.sh` 要 `flock` 和写 `/etc/cron.d`，开发机上跑不了，只做了静态检查。**下一次真实发版时要看 `/opt/sim` 里有没有出现 `restore.sh` 和 `rollback.sh`，以及发版日志里有没有 `pre-<提交>` 的备份。**
- 在生产主机上跑这三个脚本。
- 真实的对象存储上传（测试用的是复制到另一个目录）。
- 从主机之外取回备份再恢复（异地恢复演练）。
