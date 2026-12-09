# 本地双栈联调（DS-460）

一条命令把 daijia-sim 的 sim-server 和 sim-ops 的 ops-hub + replay-worker
用各自的本地 Postgres 在本机连起来，共享 GM 密钥，验证整条接入链路。

## 用法

```console
$ sh scripts/integration/up.sh           # 拉起（首次会编译，几分钟）
$ sh scripts/integration/verify-chain.sh # 数据链核对（环境没起会自动 up）
$ sh scripts/integration/down.sh         # 全部清掉（进程 + 两个本地库容器）
```

可覆盖的环境变量：

- `SIM_OPS_DIR`：sim-ops checkout 路径。默认 `<本仓库>/../sim-ops`，
  不存在则回落到 `~/Beluga/liyuqing/sim-ops`。

## 拉起了什么

| 组件 | 怎么跑 | 地址 |
|---|---|---|
| sim 侧 Postgres | docker `postgres:17-alpine`（容器 `ds460-sim-pg`） | 127.0.0.1:15441 |
| ops 侧 Postgres | docker `postgres:17-alpine`（容器 `ds460-ops-pg`） | 127.0.0.1:15442 |
| sim-server | `cargo build -p server` 后跑 debug 二进制 | 主 127.0.0.1:18080 · GM 127.0.0.1:18081 · 指标 127.0.0.1:19100 |
| ops-hub | `cargo build -p ops-hub` 后跑 debug 二进制，`OPS_CONFIG` 指向 run/ops-hub.toml | 127.0.0.1:18090 |
| replay-worker | `npm run build` 后跑 `node dist/main.js` | 无监听（轮询 ops 库） |

端口避开了本机已有的 `daijia-pg`(5440) 和占用 8080 的其他进程。
GM 密钥是固定本地值（`common.sh` 里的 `GM_SECRET_HEX`），sim-server 的
`GM_SECRET` 与 ops-hub 的 `GM_SECRET_DAIJIA` 同值，仅本机联调用。

## 回放归档

`make-artifact.sh` 走和 `scripts/determinism.mjs` 同一条构建路
（`--release --target wasm32-unknown-unknown` + `wasm-bindgen --target nodejs`），
产物改名成归档要求的 `sim.js` / `sim_bg.wasm`（同时改掉 JS 里对 wasm 文件名的引用），
连同 `gameplay.jsonc`（取 `config/games/daijia.jsonc`）和用 wasm 现算的
`meta.json`（buildSha = 当前 git sha，configHash = city+game 合成哈希）写进
`run/artifacts/incoming/daijia/<sha>/`，最后放 `READY`。ops-hub 每分钟扫描
incoming（启动即扫一轮），登记进 ops 库 `artifacts` 表并把目录搬进归档区。

## up.sh 自带的验收

退出码 0 要求全部成立：

1. 五个组件都监听/开工（replay-worker 打出启动横幅）；
2. ops 库 `artifacts` 表查得到本次构建的 daijia 归档；
3. ops 库 `sync_cursors` 出现 `daijia/events` 游标——说明 ops-hub 用 GM 签名
   拉到了 sim-server 的 `/gm/v1/manifest`（capability 检查通过）并成功调了
   `/gm/v1/events`；
4. ops-hub 日志里没有 401 / 签名失败 / 清单拉取失败。

## 已知噪音

- ops-hub 每隔 30s 会 WARN「拉取 Prometheus 告警失败」：本机没起 ops-prometheus，
  属预期；不影响 GM 链路和归档登记。

## GM 回路核对（DS-462）

```console
$ sh scripts/integration/verify-gm.sh   # 要求 up.sh 已拉起
```

以 ops-hub 管理员身份（本地库自动建号 `verifier` + TOTP 登录，可重复跑）逐类下发
GM 动作并断言：grants 三类发放 + 超上限（charges=6 > 5）被 ops-hub 在调 GM 前拒绝、
rename/ban/unban（玩家侧会话 401 → 恢复码恢复）、walkthrough 玩家走一晚后 restore
（存档回滚 + runs 置 voided）、ops_config 三键（公告进 /api/me、屏蔽词拦公司名、
维护拦玩家写请求），每类动作同时查游戏侧 `gm_actions` 与 ops-hub 侧 `audit_log`
（operator 一致）。共 74 项断言，全过输出 PASS、退出码 0。

注意：审计 target 两侧拼写不同——游戏侧 `ops_config:notice`、ops-hub 侧
`opsConfig:notice`，脚本分别断言。

## 已知断点（留给 DS-461）

~~sim-ops 的 replay-worker 按 `install_config(text)` 单文件喂配置，而 daijia wasm
在 DS-375 后拆成了 `install_config(city, game)` 两份。~~ 已修（见下）。

## 数据链核对（DS-461）

`verify-chain.sh` 走完整条链并逐段 PASS/FAIL，全过退出 0：

1. **玩家流量**：`scripts/curl-walkthrough.sh` 打真服务（含一次篡改 clientHash
   的提交）；walkthrough 的 finish 提交现在带 `checkpoints`（逐 tick 会话按
   `night.checkpoint_ticks` 采样，与服务器 `run_night_with_checkpoints` 同拍）。
2. **事件同步**：等 ops-hub 的 60s ticker 把 events 游标推平后，比对两边库的
   `game_events`（id/kind/data 逐条）和 `sync_cursors` 游标。
3. **回放闭环**：篡改的那晚要有 investigation + 完成的 locate replay_job，
   结果落盘、summary 写回，且回放复现服务器结果（matchesServer=true）。

联调中发现并修掉的断点（记录备查）：

- walkthrough 缺 `checkpoints` 字段，finish 一直 426（DS-372 起必填）。
- sim-ops replay-worker 单文件 `install_config` 喂不了双配置 daijia wasm
  （sim-ops 分支 `beluga/ds-461-replay-two-configs`；归档侧配套带上 `city.jsonc`）。
- sim-ops 的 serde_json 没开 `float_roundtrip`，GM 夜晚记录里 17 位浮点解析差
  1 个 ULP，回放从第一个检查点起与服务器分叉（同上分支修复）。

## 文件

- `common.sh`：端口、容器名、密钥、等待函数（被其余脚本 source）。
- `up.sh` / `down.sh`：拉起 / 清理。
- `make-artifact.sh`：单独重建回放归档。
- `run/`（git 忽略）：日志、pid、生成的 ops-hub.toml、artifacts、replays。
