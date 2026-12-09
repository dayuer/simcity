# 运营中台设计（模拟城市系列 · 第一个接入：超级代驾）

日期：2026-11-29
状态：设计已确认关键选择，待审

## 0. 一句话

中台是一个独立服务 `sim-ops`，通过一套标准 GM 协议去操作各个游戏的服务端。每个游戏在内网开一个 GM 端口，并上报一份「清单」，说明自己能做什么。中台按清单渲染页面。第一期先打通四件事：处理玩家（查人、封号、补偿、改名）、维护模式和公告、回放定位 bug、内容审核，外加在中台里改数值、自动开 PR。监控和告警放第二期。

中台是内部工具。AI 不进玩家能看到的运行时环节：公告、改名、补偿说明这些会出现在玩家眼前的文字，都由运营手写。第一期中台本身也不用 AI。

---

## 1. 已确认的关键选择

每一项列出当时考虑过的方案。标「✔」的是选定的。

| # | 问题 | 选定 | 没选的方案和原因 |
|---|---|---|---|
| 1 | 「官卡」指什么 | ✔ **关卡**，即 sim 的章节（`rules/chapters.rs`，成长阶段和里程碑）。监控看各章人数、过章率、平均晚数和卡关流失 | 晨间经营卡；冒充官方的名字 |
| 2 | 中台和游戏怎么分 | ✔ **独立中台 + 游戏内 GM 接口**。规则仍由游戏执行，中台只发指令 | 嵌进现有 server：第二个游戏来了要拆，等于做一个以后必须推倒的版本。中台直连游戏库：会绕过存档行锁和版本号，中台还得懂每个游戏的表结构 |
| 3 | 多游戏怎么抽象 | ✔ **标准 GM 协议 + 游戏自报清单**。中台里不写任何专属某个游戏的代码 | 每个游戏一个适配模块：每加一个游戏都要改中台、发中台。只做通用能力：配置和修 bug 这两项就不在中台了 |
| 4 | 配置怎么生效 | ✔ **分两条道**。玩法数值：中台里改，自动开 PR 改 `config/gameplay.jsonc`，你合并后从 main 发布。运营配置（维护、公告、屏蔽词）：中台里改，立即生效，留审计 | 数值也按版本热更：sim 得改成同时装多版配置，仓库里的配置也不再是唯一来源。全部随发版走：出事时开维护也得等一次发布 |
| 5 | 权限和审计 | ✔ **第一期只有一个管理员**，不分角色、不设审批，但所有操作写进只追加的审计表 | 多账号 + 角色 + 双人审批：放第三期，登录方式到时再定 |
| 6 | 监控数据从哪来 | ✔ **Prometheus + 业务事件表**（第二期做）。运维指标走 Prometheus 和 Grafana，告警只在中台首页显示，不往外发；业务数据由游戏在同一事务里写事件表，中台去拉 | 中台自己存时序、画图：等于重写 Prometheus。打开页面时现查：看不到趋势，没有告警，扫存档会拖慢游戏 |
| 7 | 怎么修 bug | ✔ **回放定位 + 往前修 + 补偿**。中台归档每个版本的 sim wasm，用夜晚当时的版本和配置精确重放。存档只能回到某一晚开始时的快照，不能手改字段 | 允许手改存档 JSON：改出来的状态 sim 不一定认。只用当前版本重放：一发版，之前的 bug 就复现不了 |
| 8 | 内容审核审什么 | ✔ **玩家生成内容**（公司名）和**官方文案上线前的检查**。玩家举报放第三期 | — |
| 9 | 技术栈和放哪 | ✔ **独立仓库**。后端 Rust/Axum/sqlx，前端 React + Ant Design。先和游戏放在同一台主机上，用单独的 compose 项目和单独的子域名，只对白名单 IP 开放 | 放本仓库：中台的发布会和 daijia-sim 绑在一起。低代码后台：回放对比这类定制页面不好做，还要多维护一个系统 |
| 10 | 第一期范围 | ✔ GM 基础与审计、回放定位、内容审核与数值配置 | 在线和关卡监控、告警放第二期 |

### 参照的成熟做法

| 我们要做的 | 参照 |
|---|---|
| 中台和游戏之间的标准接口 | 腾讯 IDIP：运营平台和游戏服务器之间的标准指令协议，用来查询、封号、发道具。游戏实现协议，平台不碰游戏的库。本设计的 GM 协议就是这个思路，规模缩小到我们需要的程度 |
| 补偿去重 | 各家 GM 工具的「发奖单号」：每次发放带一个全局唯一的单号，重复提交只生效一次。项目里的流水账已经是这个模型（地盘费、赛季奖励） |
| 回放定位不同步 | 确定性锁步游戏（RTS 类）的做法：客户端和服务器隔一段帧数各算一次状态校验和，对不上时二分找出第一次分歧的帧 |
| 配置变更 | 「配置即代码」：数值走 Git PR，评审和校验就在 PR 里。Apollo、Nacos 这类热更配置中心只用在不影响结算的运营开关上。原因见 §1 第 4 项 |
| 监控告警 | Prometheus 和 Grafana，告警规则由 Prometheus 评估。服务端已经用了 `metrics-exporter-prometheus` |
| 按 Schema 渲染配置表单 | `@rjsf/antd`（react-jsonschema-form 的 Ant Design 主题） |
| 改 jsonc 时保留注释 | `jsonc-parser`（微软的库，VS Code 改 settings.json 就用它）的 `modify` + `applyEdits` |

---

## 2. 现状：中台要接的东西

下面都从代码里核对过。

| 方面 | 现状 | 对中台的影响 |
|---|---|---|
| 进程 | 一个 Axum 进程（`app.rs`）。Postgres 17 跑在同一个 compose 里（`deploy/docker-compose.yml`）。生产机只有一台 | GM 端口加在这个进程上，监听容器网络 |
| 封号 | `players.banned` 列已有。登录（`auth.rs`）和会话查询（`session.rs:196`）都会检查它。但没有操作入口，目前只能直接改库 | GM 封号要改这一列，再调 `SessionCache::remove_player` 和 `WsHub::close_player`，否则缓存里的会话还能用 60 秒 |
| 存档 | `saves.data` 是 JSONB，带乐观并发版本号（`save.rs`：`lock_save` / `save_back`） | 一切写存档的 GM 操作都必须走 `lock_save` → `save_back`，和玩家操作串行 |
| 流水账 | `ledger(player_id, amount, kind, night_id, applied_at)`，在两晚之间入账（`apply_pending_ledger`）。**没有去重键列** | 加 `dedup_key TEXT UNIQUE`，现金补偿走这里 |
| 储备和出车令 | `saves.charges` / `saves.tokens`。按时间补充的常量写在 `refill.rs` 里 | 补偿可以直接加，奖励允许超过上限（`refill.rs` 已经这么规定） |
| 夜晚 | `nights` 存了 `seed`、`start_snapshot`（存档 + NightCtx + 商圈归属）、`input_log`、`sim_version`、`client_hash`、`server_hash`、`hash_match`、`result`。**没有记配置哈希** | 精确重放还缺「当时用的哪份配置」，要加 `config_hash` 列 |
| 白天命令 | `cmd_log` 只存幂等键和响应，**不存命令本身**，用途是 24 小时幂等 | 白天的 bug 复现不了，要把命令本身也存下来 |
| 哈希不一致 | 只有一个计数器 `night_hash_mismatch_total`（`metrics.rs`） | 不一致的夜晚自动进中台的排查队列 |
| sim | 确定性内核，`SIM_VERSION = 58`，改动很频繁。wasm 有 node 构建（`apps/web/src/wasm/node`），导出 `install_config`、`run_night_json`，还有逐 tick 的 `new_night` / `tick` / `input_json` / `snapshot_json` / `finish_json` | 回放器直接用 node 构建，能逐 tick 跑 |
| 玩法配置 | 单一来源 `config/gameplay.jsonc`，编译进 sim。服务端可以用 `GAMEPLAY_CONFIG` 覆盖，要重启才生效。生产 compose **没设**这个变量，用的是编译进去的默认值 | 数值改动走「改仓库 → 发版」，和现状一致 |
| 玩家写的文字 | 只有公司名（`names.rs`：2–8 个字，5 个屏蔽词写死在代码里）。微信玩家过 `msg_sec_check`（`routes/name.rs`），H5 匿名玩家只走本地校验。**没有留下审核记录** | 审核队列需要游戏写改名记录 |
| 指标 | Prometheus 监听 `127.0.0.1:9100`，只有请求数、耗时、哈希不一致。没人采集，也没有告警 | 第二期补指标和采集 |
| 发布 | `deploy/release.sh` 只从 `origin/main` 发布。仓库没有 CI，`scripts/check.sh` 在本机跑 | 归档 wasm 的步骤挂在 `release.sh` 上；数值 PR 的校验不能指望 CI |
| 已有设想 | `docs/tech-lead/phase1/04-内容生产与更新方案.md` §6 设想过 `server ops …` 子命令、`ops_config`、`ops_audit`；§5.5 设想过用夜晚回放做发版前检查 | 本设计接过这些设想：子命令换成 GM 协议，审计放进中台，回放做成中台里的功能 |

---

## 3. 架构

```
┌──────────────────────── 同一台主机 ────────────────────────┐
│                                                             │
│  compose: sim（已有）                compose: ops（新）     │
│  ┌──────────────┐                  ┌──────────────────┐    │
│  │ sim-server   │◀─ GM 协议 ───────│ ops-hub (Rust)   │    │
│  │  :8080 玩家  │  HTTP+HMAC       │  :8090           │    │
│  │  :8081 GM ◀──┼── 只在 ops-net ──│                  │    │
│  │  :9100 指标  │                  │  ops-db (PG)     │    │
│  └──────┬───────┘                  │  replay-worker   │    │
│         │                          │   (Node, wasm)   │    │
│      sim-db                        │  归档目录        │    │
│                                    └────────┬─────────┘    │
│  sim-proxy (Caddy)                          │              │
│   sim.yaodriver.com → :8080                 │              │
│   ops.yaodriver.com → :8090（IP 白名单）────┘              │
└─────────────────────────────────────────────────────────────┘
        ▲                                       ▲
   玩家（H5 / 小游戏）                   管理员浏览器（ops-web）
                                         GitHub API（数值 PR）
```

- **ops-net**：一个 Docker 外部网络，`sim-server` 和 `ops-hub` 两个容器都接进来。GM 端口 `:8081` 只在这个网络上监听，不发布到宿主机，也不经过 Caddy。
- **ops.yaodriver.com**：复用现有的 `sim-proxy`（Caddy）。站点块里用 `remote_ip` 匹配器配白名单 IP，白名单之外一律 403。Caddyfile 在 `deploy/` 里，随游戏发布。
- 中台挂了，游戏照常运行，因为运营配置存在游戏自己的库里。游戏挂了，中台照常可以登录、查审计、跑回放。

### 3.1 仓库

新仓库 `sim-ops`：https://github.com/dayuer/sim-ops.git（私有）。结构：

```
crates/ops-protocol   GM 协议的请求/响应类型、清单类型、HMAC 签名与校验（游戏和中台共用）
crates/ops-hub        中台后端（Axum + sqlx + Postgres）
apps/ops-web          中台前端（React + Ant Design + @rjsf/antd + jsonc-parser）
replay-worker         Node 回放进程（加载归档的 sim wasm）
deploy/               compose、发布脚本（和 daijia-sim 一样只从 main 发布）
```

daijia-sim 的 `server/crates/server` 通过 git 依赖引用 `ops-protocol`，用 tag 锁定版本。中台用 `ts-rs` 从这些类型生成前端的 TS 类型，项目里已经用了这个库。

---

## 4. GM 协议 v1

### 4.1 传输和鉴权

- HTTP/JSON，路径前缀 `/gm/v1/`。
- 每个请求带这些头：
  - `X-Ops-Game`：游戏编号，例如 `daijia`。
  - `X-Ops-Operator`：操作人编号，第一期固定是那个管理员。
  - `X-Ops-Request-Id`：UUID，**写操作的幂等键**。游戏在 `gm_actions` 里按它去重，重发时原样返回第一次的结果。
  - `X-Ops-Timestamp`：Unix 毫秒。和游戏时钟相差超过 60 秒就拒绝。
  - `X-Ops-Signature`：`HMAC-SHA256(secret, method \n path \n timestamp \n request_id \n sha256(body))`，十六进制。
- 每个游戏一把共享密钥 `GM_SECRET`（至少 32 字节），两边都只放在主机的 `.env` 里。游戏没配 `GM_SECRET` 就不开 GM 端口。
- 签名和网络隔离两道都要。只靠 ops-net 隔离不够：同一网络里的任何容器都能调。

### 4.2 清单 `GET /gm/v1/manifest`

游戏启动时生成，中台注册游戏时拉一次，之后每次打开相关页面再拉。

```jsonc
{
  "protocol": 1,
  "game": { "id": "daijia", "name": "超级代驾", "build": "<git sha>", "simVersion": 58, "configHash": "…" },
  "capabilities": ["player.search", "player.ban", "player.grant", "player.rename",
                   "player.restoreSnapshot", "night.read", "opsConfig", "moderation.names",
                   "gameplayConfig.validate"],
  "playerSummary": [            // 玩家详情页的卡片字段，中台照着显示
    { "key": "companyName", "label": "公司名", "type": "text" },
    { "key": "day", "label": "第几天", "type": "int" },
    { "key": "chapter", "label": "章节", "type": "int" },
    { "key": "cash", "label": "现金", "type": "money" },
    { "key": "district", "label": "片区", "type": "text" }
  ],
  "grants": [                   // 能发什么补偿
    { "kind": "cash", "label": "现金", "unit": "元" },
    { "kind": "charges", "label": "夜晚储备", "unit": "晚" },
    { "kind": "tokens", "label": "出车令", "unit": "张" }
  ],
  "opsConfig": {                // 运营配置的键和各自的 JSON Schema
    "maintenance": { "schema": { … } },
    "notice": { "schema": { … } },
    "blockedWords": { "schema": { … } }
  },
  "gameplayConfig": {           // 数值配置：仓库、路径、Schema
    "repo": "dayuer/sim-daijia", "path": "config/gameplay.jsonc", "schema": { … }
  },
  "chapters": [ { "n": 1, "title": "…" }, … ]   // 第二期关卡监控用
}
```

`gameplayConfig.schema` 用 `schemars` 从 sim 的配置类型（`crates/sim/src/config`）生成。代码里已有的越界校验仍然以 Rust 为准，Schema 只拿来渲染表单。

### 4.3 接口

| 能力 | 接口 | 说明 |
|---|---|---|
| player.search | `GET /players?q=` | 按玩家编号、公司名（模糊）、wx_openid 查。返回列表，最多 50 条 |
| — | `GET /players/{id}` | 返回 `summary`（字段按清单）、`banned`、注册时间、片区、`charges`/`tokens`、存档版本号、原始存档 JSON，以及待入账和最近 50 条流水 |
| night.read | `GET /players/{id}/nights?before=&limit=` | 夜晚列表：编号、状态、开始/结算时间、`sim_version`、`config_hash`、`hash_match`、净收入 |
| night.read | `GET /nights/{id}` | 整晚记录：`seed`、`start_snapshot`、`input_log`、`checkpoints`、两边的哈希、`result` |
| night.read | `GET /nights?hashMismatch=true&after=` | 按游标拉哈希不一致的夜晚，进排查队列 |
| — | `GET /players/{id}/commands?after=` | 白天命令历史（见 §6.4） |
| player.ban | `POST /players/{id}/ban` `{reason}` / `POST /players/{id}/unban` | 封号：置 `banned`，删该玩家的所有会话，清缓存，断开 WS |
| player.grant | `POST /grants` `{items:[{playerId, kind, amount}], key, note}` | 批量发补偿，每人每 `key` 只生效一次，返回每人的结果。现金写 `ledger`（`kind='gm_grant'`、`dedup_key = key:playerId`），储备和出车令在存档行锁里直接加 |
| player.rename | `POST /players/{id}/rename` `{name, reason}` | 强制改名。照样过 `names::validate`，但不过微信机审（由人工负责）。写一条改名记录，`source='gm'` |
| player.restoreSnapshot | `POST /players/{id}/restore` `{nightId, dryRun}` | 存档回到该晚开始时的快照。`dryRun=true` 只返回预览，见 §6.3 |
| opsConfig | `GET /ops-config` / `PUT /ops-config/{key}` `{value, expectVersion}` | 读写运营配置，用版本号防止并发覆盖 |
| moderation.names | `GET /moderation/names?after=` | 按游标拉改名记录 |
| gameplayConfig.validate | `POST /gameplay-config/validate` `{text}` | 用和启动时完全相同的加载代码校验一份 jsonc，返回 `ok`、`hash` 和错误列表 |

返回失败时沿用服务端现有的错误码风格（`error.rs` 的 `Code`）。

---

## 5. 模块

### 5.1 ops-hub 骨架

**管什么**：登录、注册游戏、代理 GM 请求、审计。

- **登录**：只有一个管理员账号，密码用 argon2（`argon2` crate），两步验证用 TOTP（`totp-rs` crate）。会话放 Cookie（`__Host-` 前缀、HttpOnly、SameSite=Strict），12 小时过期。账号用命令行建：`ops-hub admin create`。网页上不能注册，也不能找回密码。
- **游戏注册**：表 `games(id, name, gm_base_url, created_at)`。密钥不进库，从环境变量 `GM_SECRET_<ID>` 读。
- **GM 代理**：前端只和 ops-hub 通信，由 ops-hub 签名后转发给游戏。每个**写操作**按下面的顺序执行：
  1. 生成 `request_id`；
  2. 写一条审计，`status='pending'`，同时记下请求内容和操作前的值（先调对应的 GET 取）；
  3. 调用 GM 接口；
  4. 把审计更新成 `ok` 或 `failed`，记下操作后的值。

  第 3 步超时或连接断开时，审计保持 `pending`。页面上有一个「重试」按钮，用**同一个** `request_id` 重发，游戏会按幂等键返回第一次的结果。

  这是审计表唯一允许的更新：把 `pending` 改成终态。其余列都不能改。
- **审计表** `audit_log(id, at, operator, game, action, target, request_id UNIQUE, request JSONB, before JSONB, after JSONB, status, error)`。用数据库触发器拒绝 DELETE，也拒绝把已经是终态的行再改掉。页面上可以按玩家、动作、时间筛选。
- **单管理员的防误操作**：第一期没有第二个人审批，所以高危操作（封号、发补偿、回档、开维护）要在确认框里**手动输入目标**：玩家编号，或者「维护」两个字。
- **补偿上限**：每人每次的硬上限是现金 ¥50,000、储备 8 晚、出车令 5 张。超过上限直接拒绝，不提供「确认后照发」。储备和出车令的上限正好是各自的满额（`refill.rs` 的 `CHARGE_CAP`、`TOKEN_CAP`）。上限写在中台配置 `ops-hub.toml` 里，和游戏数值无关。

### 5.2 玩家与 GM 页面

- **搜索页**：一个搜索框，接 `player.search`。
- **玩家详情页**：按清单 `playerSummary` 显示一组卡片；可以展开原始存档 JSON（只读）；下面是流水、夜晚列表和改名记录；右上角是操作按钮，按 `capabilities` 决定显示哪些。
- **批量补偿页**：玩家编号可以粘贴进来，也可以从回放页的查询结果导入。填补偿种类、数量、单号 `key`（必填，比如 `incident-20261129-settle`）和备注。先预览每人发多少，确认后提交。同一个 `key` 再提交一次，已经发过的玩家显示「已发过」，不会多发。
- **运营配置页**：按清单里每个键的 Schema 渲染表单。保存前和当前值做 diff，保存时带上 `expectVersion`。

### 5.3 回放与排查

**管什么**：按夜晚当时的版本精确重放；定位客户端和服务器在哪一刻分歧；验证修复。

**归档**
- 表 `artifacts(game, sim_version, build_sha, config_hash, wasm_path, config_path, created_at)`，文件放在 `ops` 主机目录 `/opt/ops/data/artifacts/<game>/<build_sha>/`。
- 归档 wasm 的步骤挂在 `deploy/release.sh` 上：构建完成后，把 node 构建的 `sim.js` 和 `sim_bg.wasm`，连同这次实际生效的配置文件，经 `scp` 放进归档目录，再调 ops-hub 的 `POST /api/artifacts` 登记。

  上传失败时发布**不中止**，因为生产发布不能依赖中台。但会打出醒目警告，之后可以用 `ops-hub artifacts backfill <sha>` 补登。
- **补齐历史版本**：写一个一次性脚本 `tools/backfill-artifacts`（放 sim-ops 仓库），从 git 历史里找出每个 `SIM_VERSION` 变化的提交，逐个构建 node wasm 并归档。生产库里实际出现过哪些 `sim_version`，就只补这些。**旧夜晚没记配置哈希**，回放时就用那个提交里的 `config/gameplay.jsonc`，因为生产没设 `GAMEPLAY_CONFIG`，用的就是这份。

**回放器** `replay-worker`
- 一个常驻的 Node 进程，从 ops-db 的 `replay_jobs` 表领任务（`SELECT … FOR UPDATE SKIP LOCKED`），按任务里的 `(build_sha 或 sim_version, config_hash)` 加载对应的 wasm（进程内按版本缓存实例），先 `install_config`，再执行。
- 任务有三种：
  1. **单晚复现**：`new_night` → 按 `input_log` 逐 tick 喂 `input_json` → 每 tick 取 `snapshot_json` 的摘要（订单、司机、现金）→ `finish_json`，然后核对 `server_hash`。产出一条时间线，存成 JSONL 文件，页面上可以拖动查看。
  2. **分歧定位**：用夜晚里的 `checkpoints`（见 §6.2）逐个比对，找到第一个对不上的检查点，再在这一段内逐 tick 输出完整快照。
  3. **批量对比**：同一批夜晚用两个 `(版本, 配置)` 各跑一遍，比较哈希和净收入分布。两个用途：修完 bug 后确认「只改了该改的」；改数值前预估影响（§5.5）。
- 每晚设 CPU 时间上限（10 秒）。超时就记为失败，不拖住整个队列。

**排查队列**
- ops-hub 每分钟用 `GET /nights?hashMismatch=true&after=` 拉一次，新拉到的不一致夜晚自动建一个「单晚复现 + 分歧定位」任务。
- 页面列出每一晚：玩家、版本、分歧落在哪个 tick、当时在发生什么（这个 tick 前后的输入和事件）。处理结论分三种：「代码 bug，已开 issue」「客户端环境问题」「已补偿」。结论和链接记在 `investigations` 表。

**修复**
- 代码问题：走正常的 PR，从 main 发布。PR 描述里附上批量对比任务的链接，作为修复验证。
- 玩家损失：走批量补偿（§5.2）。
- 存档已经坏到不能继续玩：回档（§6.3）。

### 5.4 内容审核

**玩家生成内容（公司名）**
- 游戏每次改名都写一条 `name_changes` 记录（§6.5），带上机审结果：`pass`、`risky` 被拒（被拒的也记，用来看有人在试探什么）、`unchecked`（H5 匿名玩家，或者没配 AppSecret）。
- ops-hub 按游标拉取，存进自己的 `moderation_items`。**`unchecked` 的和微信判为可疑的**进人工队列，`pass` 的只留痕。
- 人工处理有三种：通过；强制改名（调 `player.rename`，名字由运营手写，不自动生成）；封号。处理结果写审计。
- **屏蔽词表**从 `names.rs` 的常量挪到运营配置 `blockedWords`。在中台编辑，游戏读运营配置时一起生效。代码里的常量直接删除。初始的 5 个词由迁移写进 `ops_config`。

**官方文案上线前检查**
- 官方文案写在代码里（`rules/*.rs` 和 `apps/web/src/core/day/tables.ts` 等）。所以检查放在 daijia-sim 仓库的 `scripts/check.sh` 里，和其他检查一起跑：
  - 新增 `scripts/copy-scan.mjs`：从约定的文案文件里提取字符串字面量，和 `config/copy-words.txt`（敏感词，一行一个）比对，命中就让 check.sh 失败，并指出文件和行号。
  - 同一个脚本加 `--diff origin/main` 参数时，输出这次改动新增或修改了哪些文案。改了文案的 PR 在描述里贴上这份清单，供人工过目。
- 这一块中台第一期不参与：词表在仓库里，跟着代码评审走。等文案搬进 `content/` 目录、可以单独发布以后（文档 04 §5.3），再挪进中台。

### 5.5 玩法数值配置

**数据流**

```
中台：选游戏 → 读清单里的 repo/path/schema
     → 用 GitHub API 取 main 上的 config/gameplay.jsonc 原文
     → 表单编辑（@rjsf/antd，按 Schema）
     → 浏览器里用 jsonc-parser 的 modify/applyEdits 改原文（注释和格式都保留）
     → 预览文本 diff
     → [校验] POST /gm/v1/gameplay-config/validate（游戏用启动时的同一份代码校验）
     → [影响预估] replay-worker 批量对比：当前版本 wasm，配置分别用 main 和改后的，跑最近 2,000 晚
     → [提交] ops-hub 用 GitHub API 建分支 ops/config-<日期>-<短描述>、提交、开 PR
           PR 描述 = 改了哪些键（旧值→新值）+ 影响预估（净收入、破产率、各章晚数的分布变化）+ 审计编号
你：本机跑 scripts/check.sh → 合并 → 从 main 发布（release.sh，流程不变）
```

- 仓库没有 CI，所以 check.sh 由合并的人在本机跑，和 CLAUDE.md 现在的规定一样。中台**不替代** check.sh，只把校验和影响预估提前做掉。
- GitHub 凭据：fine-grained PAT，只授权这一个仓库的 contents 和 pull requests 写权限，放在 ops 主机的 `.env` 里。
- 影响预估的局限：只回放已经发生过的夜晚的开局，不模拟玩家在新数值下会做出不同选择。PR 描述里要写明这一点。长期的平衡仍然看 `sim_balance`。

---

## 6. 游戏这边要改的（daijia-sim）

都在 `server/crates/server` 里，另外有少量客户端改动。

### 6.1 GM 模块

- 新增 `src/gm/` 模块，`mod.rs` 放路由，每个能力一个文件。在 `main.rs` 里单独绑定 `GM_LISTEN` 端口（默认不开；compose 里设成 `0.0.0.0:8081`，只接 ops-net）。它和玩家路由共用同一个 `AppState`，但**不挂**玩家路由的那些中间件（Origin、IP 限流、Cookie），换成 HMAC 校验中间件。
- `Config` 加 `gm_listen: Option<SocketAddr>` 和 `gm_secret: Option<GmSecret>`。`GmSecret` 和 `WxSecret` 一样，不能出现在 Debug 输出里。
- 新表 `gm_actions(request_id UUID PRIMARY KEY, operator, action, target, response JSONB, created_at)`。写操作和业务改动在**同一个事务**里写入，用来去重。
- 封号复用现有能力：`UPDATE players SET banned` → `DELETE FROM sessions WHERE player_id` → `state.sessions.remove_player` → `state.ws.close_player`。

### 6.2 夜晚记录补齐

- `nights` 加 `config_hash TEXT`。开夜时（`routes/night.rs` start、批量跑、过期结算）写入当时的 `sim::config::config_hash()`。
- `nights` 加 `checkpoints JSONB`：客户端提交结算（`/api/night/finish`）时，带上每 `checkpoint_ticks` 个 tick 算一次的 `state_hash` 列表。服务器重算时也按同样的间隔算一遍，两份都存下来。`checkpoint_ticks` 写进 `config/gameplay.jsonc` 的 `night` 分组，不写死在代码里。
  - 这需要 sim 的 Stepper 提供「当前状态哈希」。wasm 加一个 `state_hash_now()` 导出，web 和小游戏客户端在夜里按间隔调用并记下来。
  - 升 `SIM_VERSION` 吗？不改模拟结果，不升。但 `finish` 请求体的格式变了，前后端要一起发布（不保留向后兼容，旧客户端会收到 426 reload）。
- 开夜快照 `start_snapshot` 加一项 `cumulativeEarned`（开夜时的 `saves.cumulative_earned`），回档时要用（§6.3）。
- 旧夜晚的 `config_hash`、`checkpoints` 留空，不回填。

### 6.3 回档

`POST /players/{id}/restore {nightId, dryRun}`：

- 前提：该玩家没有进行中的夜晚；`nightId` 属于这个玩家，并且是最近 `restore_max_nights` 晚之一（写进中台配置，默认 7）。
- 预览（`dryRun`）返回：
  - 回档后的存档摘要，和当前存档对比；
  - 这一晚之后的所有夜晚和流水，列出哪些已经入账；
  - 这期间赛季占领分钟和地盘的变化，**这些不回滚**。
- 执行：在存档行锁里，用快照里的存档替换 `saves.data`，版本号加 1。`cumulative_earned` 也回到快照时刻的值：现在开夜快照里没有这个值，所以 §6.2 改开夜时要顺手把它记进快照。这一晚之后的夜晚标成 `voided`（`status` 的 CHECK 约束加上这个值），排行榜按新存档刷新。
- 流水：这一晚之后已经入账的金额，已经算进了被替换掉的存档里，回档后随存档一起消失。流水记录本身保留，并标记 `voided_by_restore`。如果其中有 GM 补偿，预览时会单独列出来，由运营决定要不要用新的单号重发。还没入账的流水保留，下次照常入账。
- 回档是有损操作：这期间玩家在地盘和赛季上的收获不撤销。所以它只在存档坏到玩不下去的时候用，一般的损失用补偿处理。

### 6.4 白天命令历史

- `cmd_log` 加 `cmd JSONB`（命令本身）和 `base_version BIGINT`。
- 清理期从 24 小时改成 30 天，天数写进 `config/gameplay.jsonc` 的一个运营分组。幂等语义不变：主键还是 `(player_id, cmd_id)`。
- 有了它，加上前一晚的 `result` 和后一晚的 `start_snapshot`，就能用 `apply_command_json` 把一整个白天重放出来。

### 6.5 改名记录

- 新表 `name_changes(id, player_id, old_name, new_name, source: player|gm, verdict: pass|risky|unchecked, operator, created_at)`。
- `routes/name.rs` 在每一种结局都写一条，包括被拒的。`gm` 改名也写。

### 6.6 运营配置

- 新表 `ops_config(key TEXT PRIMARY KEY, value JSONB, version BIGINT, updated_at)`。服务端在内存里缓存，GM 写入时直接刷新。没有多实例，所以不需要通知机制。
- 第一期三个键：
  - `maintenance` `{on, until, text}`：打开后所有写接口返回 503，带上 `until` 和 `text`；读接口照常。web 和小游戏显示维护页，进行中的夜晚留在本机（文档 02 §7 的设计）。
  - `notice` `{id, text, until}`：`/api/me` 返回给前端，前端显示一次，按 `id` 记住已读。
  - `blockedWords` `{words: []}`：`names::validate` 改成从这里取词表。
- 运营配置**不影响结算**。不往里放任何玩法数值。

### 6.7 不改的

- 玩法规则、`config/gameplay.jsonc` 的现有键、发布流程（`release.sh` 只多一步归档上传，见 §5.3），都不改。

---

## 7. 中台数据模型（ops-db）

| 表 | 主要列 | 说明 |
|---|---|---|
| `admins` | id, username, password_hash, totp_secret, created_at | 第一期只有一行 |
| `admin_sessions` | token_hash, admin_id, expires_at | 只存 Cookie 值的哈希 |
| `games` | id, name, gm_base_url, created_at | 密钥在环境变量里 |
| `audit_log` | 见 §5.1 | 只追加；唯一允许的更新是 pending 转终态 |
| `artifacts` | game, sim_version, build_sha, config_hash, wasm_path, config_path | 回放用的归档 |
| `replay_jobs` | id, game, kind, params JSONB, status, result_path, error, created_at, finished_at | 回放任务队列 |
| `investigations` | id, game, night_id, player_id, divergence_tick, conclusion, link, audit_id | 哈希不一致的排查记录 |
| `moderation_items` | id, game, source_id, player_id, old_name, new_name, verdict, status: pending/approved/renamed/banned, audit_id | 审核队列 |
| `sync_cursors` | game, stream, cursor | 记录拉到哪了：不一致夜晚、改名记录 |
| `config_proposals` | id, game, base_sha, diff, impact_job_id, pr_url, status, audit_id | 数值改动的 PR |

迁移和游戏一样用 sqlx 的运行时迁移器，SQL 编进二进制。

---

## 8. 分期

### 第一期：最小可用版

以 daijia-sim 为唯一接入方，做完下面这些：

**A. 中台骨架**（sim-ops）
1. 仓库、compose（ops-hub、ops-db、replay-worker）、ops-net、Caddy 的 `ops.yaodriver.com` 站点块和 IP 白名单。
2. 管理员登录（argon2 + TOTP）、会话、`ops-hub admin create`。
3. 游戏注册、拉清单、GM 代理和签名、审计表（带触发器）、审计页。
4. ops-db 每日备份，沿用游戏 `backup.sh` 的做法。

**B. GM 基础**（daijia-sim §6.1、§6.6 + 中台 §5.2）
1. GM 端口、HMAC 中间件、`gm_actions`。
2. 查玩家、玩家详情、夜晚列表和详情、流水。
3. 封号和解封。
4. 发补偿：现金、储备、出车令，可以批量，有去重。`ledger.dedup_key` 的迁移在这里做。
5. 强制改名。
6. `ops_config` 以及 `maintenance`、`notice` 两个键，前端的维护页和公告。

**C. 回放定位**（daijia-sim §6.2、§6.4 + 中台 §5.3）
1. `nights.config_hash`、`nights.checkpoints`（含 wasm 导出、两个客户端的记录）、`cmd_log.cmd`。
2. `release.sh` 归档上传；补齐历史版本的一次性脚本。
3. replay-worker 的三种任务；单晚时间线页面；排查队列。
4. 回档（预览 + 执行）。

**D. 内容审核**（daijia-sim §6.5、§5.4）
1. `name_changes` 和中台审核队列，三种处理动作。
2. `blockedWords` 挪进运营配置，删掉代码里的常量。
3. `scripts/copy-scan.mjs`、`config/copy-words.txt`，并接进 check.sh。

**E. 数值配置**（中台 §5.5）
1. 清单里加上 `gameplayConfig.schema`（schemars），以及 validate 接口。
2. 表单编辑、保留注释的改写、diff、影响预估、自动开 PR。

**建议的落地顺序**：A → B → C → D → E。其中 B 和 A 可以并行：游戏这边的 GM 接口先用 curl 加签名脚本测。C 第 1 步改的是夜晚记录格式，越早上线，能完整复现的夜晚越多，所以可以提前到 B 之前单独发一版。

**第一期验收**
- 在中台里搜到一个测试玩家，封号后这个玩家 60 秒内的请求和 WS 都被断开（不等缓存过期）；解封后可以重新登录。
- 同一个 `key` 的批量补偿提交两次，每人只到账一次。审计里有两条记录，第二条显示「已发过」。
- 打开维护，玩家的写接口返回 503 和维护文案，`/api/me` 照常；关掉后马上恢复。
- 人为造一晚哈希不一致（测试环境里改客户端），中台 1 分钟内建好排查任务，并指出第一个对不上的检查点和那段的逐 tick 快照。
- 任取一晚第一期上线前的历史夜晚（已补齐版本），回放后得到的哈希和当时的 `server_hash` 相同。
- H5 玩家改名后，这条记录出现在审核队列；在中台强制改名后，片区榜上的名字跟着变。
- 在中台里改一个数值，生成的 PR 只改了那一行，注释都在；PR 描述里有影响预估。
- 所有写操作都能在审计页查到，有操作前后的值；直接对 `audit_log` 执行 DELETE 会被数据库拒绝。

### 第二期：在线和关卡监控、告警

- 游戏补指标：`ws_connections`（WsHub 当前连接数）、`nights_running`、`settle_failures_total`、`gm_actions_total`、`save_conflicts_total`、5xx 比例。
- ops compose 加 Prometheus（经 ops-net 采集 `sim-server:9100`。`METRICS_LISTEN` 改成监听容器网络）和 Grafana。告警**不往外发**，只在中台首页显示：告警规则写在 Prometheus 的规则文件里，由 Prometheus 评估；ops-hub 每 30 秒读一次 Prometheus 的 `/api/v1/alerts`，把正在触发的告警列在首页最上面，标明从什么时候开始、当前值是多少，恢复后自动消失。告警的开始和恢复写进 ops-db 的 `alert_events` 表，首页能看到最近 7 天的历史。不装 Alertmanager，因为不需要往外路由告警。告警规则：进程不可用、5xx 比例、结算失败、哈希不一致比例、磁盘、备份失败。
- 业务事件表：游戏在同一事务里写 `game_events(id, player_id, kind, data, at)`。kind 包括：`run_started`、`night_settled`（章节、净收入、是否破产）、`chapter_completed`、`run_reset`、`ad_claimed`。中台按游标拉进 ops-db。
- 关卡页：每章现有人数、到达人数、过章率、过章平均晚数、在这一章停留超过 N 天没再上线的人数（卡关流失）、破产分布。在线页：当前在线人数，以及按小时的趋势（来自 Prometheus）。

### 第三期：多游戏和多人

- 第二个游戏按 GM 协议接入。接入时对着清单逐项检查中台页面能不能正常渲染，验证有没有地方写死了超级代驾。
- 多账号：中台自己管账号（argon2 + TOTP，沿用第一期的做法），固定角色（只读、客服、运营、管理员）按游戏授权。高危操作要双人审批，审批在中台里完成：待审批的操作列在首页，另一个人登录后批准或驳回。
- 功能开关和灰度：运营配置加 `features`，按玩家编号取模放量（文档 04 §5.2 的设想）。只对新功能用，规则对所有人必须是同一套。
- 玩家举报入口，举报进同一个审核队列。
- 等文案搬进 `content/`、能单独发布以后，内容包的发布和回滚也挪进中台。

---

## 9. 风险

| 风险 | 影响 | 对策 |
|---|---|---|
| GM 端口等于整个游戏的控制权 | 一旦泄露，任何人都能封号、发钱 | 端口只在 ops-net 上，不发布到宿主机；HMAC 签名 + 60 秒时间窗 + 请求编号去重；中台域名只对白名单 IP 开放，登录还要过 TOTP；GM 密钥每季度轮换一次（两边一起改 `.env`，然后重启） |
| 只有一个管理员，没有审批 | 手滑就会误封、多发 | 高危操作要手动输入目标才能确认；补偿每人每次有硬上限（¥50,000 / 8 晚 / 5 张）；所有操作都有审计和操作前的值，可以照着撤回（解封、反向补偿） |
| 同一台主机资源紧 | 中台和回放抢 CPU，拖慢游戏 | replay-worker 在 compose 里限制 CPU（`cpus: 1`）、单晚 10 秒上限、串行执行；批量对比放在低峰时段跑；第二期加了 Prometheus 再看资源占用，不够就把 ops compose 挪到另一台机器（只需要把 ops-net 换成内网地址） |
| 告警只在中台首页显示 | 没人打开中台的时候，出了事没人知道，比如半夜进程挂了 | 这是你定的取舍。首页按严重程度排序，`alert_events` 留有历史，事后能查到问题是什么时候开始的。以后要往外发，只需要加一个 Alertmanager，规则文件不用改 |
| 历史版本补齐不完整 | 某些旧夜晚复现不了 | 补齐脚本只补生产库里出现过的 `sim_version`，构建失败的版本列出来。这些夜晚在中台里标「无法精确回放」，不假装能复现 |
| 旧夜晚没有配置哈希 | 那段时间如果有人用 `GAMEPLAY_CONFIG` 覆盖过配置，回放会对不上 | 生产 compose 从来没设过这个变量（已核对 `deploy/docker-compose.yml`），所以默认它就是那个提交里的配置。回放对不上时，页面上提示「可能当时配置被覆盖过」 |
| 回档造成不一致 | 地盘和赛季分钟不回滚，玩家等于带着收获回到过去 | 只允许回到最近 7 晚以内；预览时把不回滚的项目逐条列出来；只在存档坏了的时候用，一般损失用补偿 |
| 客户端检查点改了 finish 的格式 | 旧客户端提交失败 | 前后端一起发；旧客户端收到 426 reload，这是现有机制。小游戏要等审核，所以要先发小游戏的新包，等审核通过后再发服务端 |
| 改 jsonc 丢注释或改乱格式 | 配置文件不好读，评审时看不清改了什么 | 只用 `jsonc-parser` 的定点修改，不整体重新序列化；PR 只包含改动的那几行，diff 超出预期就不允许提交 |
| 影响预估被当成平衡结论 | 只回放了历史开局，看不出玩家在新数值下会改变行为 | PR 描述里写明局限；平衡仍然以 `sim_balance` 和 check.sh 为准 |
| 运营配置越长越杂，有人往里放数值 | 违反「数值只在 gameplay.jsonc」的规则 | 运营配置的键由游戏在清单里声明，每个键有 Schema；游戏代码评审时守住「不影响结算」这条线 |

---

## 10. 已定和待定

已定（2026-11-29）：
- 中台域名用 `ops.yaodriver.com`。
- 仓库是 `sim-ops`：https://github.com/dayuer/sim-ops.git。
- 补偿上限按建议定：每人每次现金 ¥50,000、储备 8 晚、出车令 5 张（§5.1）。
- 告警先不发到外部，只在中台首页显示（§8 第二期）。

待你确认（不影响第一期开工）：
1. `ops.yaodriver.com` 的 IP 白名单要放哪些 IP？
