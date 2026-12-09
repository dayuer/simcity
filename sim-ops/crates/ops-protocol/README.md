# ops-protocol（GM 协议 v1）

本 crate 定义运营中台（`ops-hub`）与各接入游戏服务端之间通用的 GM 协议 v1：包含清单（Manifest）、全部请求与响应数据类型、能力标识常量，以及基于 HMAC-SHA256 的请求签名与验签函数。游戏服务端可通过 Git tag（例如 `ops-protocol-v0.2.0`）直接依赖本 crate。

本 crate 不依赖任何 Web 框架，序列化统一使用 JSON + `camelCase` 字段命名；时间统一为 Unix 毫秒整数（`i64`），金额为整数。

---

## 1. 传输与公共请求头

- 传输协议：HTTP + JSON（`Content-Type: application/json`）。
- 路径前缀：`/gm/v1`。
- 每个请求必须携带以下 5 个请求头：
  - `X-Ops-Game`：游戏编号（例如 `daijia`）。
  - `X-Ops-Operator`：操作人编号（管理员用户名）。
  - `X-Ops-Request-Id`：请求幂等键（UUID v4 字符串）。写操作重发时必须保持同一个 `X-Ops-Request-Id`，游戏端据此保证幂等。
  - `X-Ops-Timestamp`：请求发送时的 Unix 毫秒时间戳（十进制整数字符串）。
  - `X-Ops-Signature`：请求签名（64 位小写十六进制字符串）。

---

## 2. 签名与验签规范

### 2.1 密钥要求

- 共享密钥长度 **至少 32 字节**（`MIN_SECRET_LEN = 32`）。
- 若密钥不足 32 字节，`sign()` 返回 `Err(SignError::WeakSecret)`，`verify()` 返回 `Err(VerifyError::WeakSecret)`。

### 2.2 待签名规范字符串

```text
canonical =
    method + "\n" +
    path_and_query + "\n" +
    timestamp_ms + "\n" +
    request_id + "\n" +
    hex(sha256(body))
```

说明：
- `method`：大写 HTTP 方法名，例如 `GET`、`POST`、`PUT`。
- `path_and_query`：以 `/` 开头的完整路径与查询串，例如 `/gm/v1/players?q=abc` 或 `/gm/v1/manifest`（不含协议和域名）。
- `timestamp_ms`：与 `X-Ops-Timestamp` 一致的十进制整数。
- `request_id`：与 `X-Ops-Request-Id` 一致的字符串。
- `body`：原始 HTTP 请求体字节。**`GET` 等无请求体的请求必须传空串 `b""`**（其 `sha256` 为 `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855`）。

签名值：

```text
signature = lowercase_hex(HMAC_SHA256(secret, canonical))
```

### 2.3 验签步骤（`verify`）

1. 检查 `secret.len() >= 32`，不满足返回 `VerifyError::WeakSecret`。
2. 检查时间偏差 `|now_ms - timestamp_ms| <= 60_000`（60 秒），超出返回 `VerifyError::Expired`。
3. 将 `X-Ops-Signature` 解码为字节并用常量时间比较（`hmac::Mac::verify_slice`）校验，失败或非法十六进制返回 `VerifyError::BadSignature`。

---

## 3. 能力清单与能力常量

中台不写死特定游戏的文案或字段结构，游戏在 `GET /gm/v1/manifest` 中声明自己支持的能力（`capabilities`）。协议约定以下能力标识（`ops_protocol::capability`）：

| 常量 | 值 | 说明 |
| --- | --- | --- |
| `PLAYER_SEARCH` | `player.search` | 查询玩家列表、详情与白昼指令记录 |
| `PLAYER_BAN` | `player.ban` | 封禁与解封玩家 |
| `PLAYER_GRANT` | `player.grant` | 批量发放补偿/资源 |
| `PLAYER_RENAME` | `player.rename` | 强制修改玩家公司名 |
| `PLAYER_RESTORE_SNAPSHOT` | `player.restoreSnapshot` | 存档回滚预演与执行 |
| `NIGHT_READ` | `night.read` | 读取玩家夜晚列表、完整夜晚记录及哈希不一致列表 |
| `OPS_CONFIG` | `opsConfig` | 读取与更新运营动态配置 |
| `MODERATION_NAMES` | `moderation.names` | 读取公司名变更审核队列 |
| `GAMEPLAY_CONFIG_VALIDATE` | `gameplayConfig.validate` | 校验玩法数值配置文本并返回哈希 |
| `EVENTS_READ` | `events.read` | 按游标拉取游戏业务事件流 |

---

## 4. 接口清单（`/gm/v1`）

### 4.1 能力清单

- **`GET /gm/v1/manifest`**
  - 响应 `Manifest`：
    ```json
    {
      "protocol": 1,
      "game": {
        "id": "daijia",
        "name": "超级代驾",
        "build": "git-sha",
        "simVersion": 1,
        "configHash": "sha256-hex"
      },
      "capabilities": ["player.search", "night.read"],
      "playerSummary": [
        { "key": "cash", "label": "现金", "type": "money" }
      ],
      "grants": [
        { "kind": "cash", "label": "现金", "unit": "元" }
      ],
      "opsConfig": {
        "announcement": { "schema": {} }
      },
      "gameplayConfig": {
        "repo": "owner/repo",
        "path": "config/gameplay.jsonc",
        "schema": {}
      },
      "chapters": [
        { "n": 1, "title": "第一章" }
      ]
    }
    ```
    其中 `SummaryField.type` 枚举值为 `"text"` | `"int"` | `"money"`，`gameplayConfig` 可为 `null`。

### 4.2 玩家查询与操作

- **`GET /gm/v1/players?q=`**
  - 响应 `Vec<PlayerBrief>`（最多 50 条）：`{ id, companyName, banned, createdAt }`。
- **`GET /gm/v1/players/{id}`**
  - 响应 `PlayerDetail`：`{ id, summary, banned, createdAt, district, charges, tokens, saveVersion, save, pendingLedger, recentLedger }`。
  - 其中 `summary` 为与 `manifest.playerSummary` 对应的键值对映射；`LedgerEntry` 为 `{ id, amount, kind, nightId, dedupKey, createdAt, appliedAt, voidedByRestore }`。
- **`GET /gm/v1/players/{id}/commands?after=&limit=`**
  - 响应 `Vec<CommandEntry>`：`{ cmdId, cmd, baseVersion, response, createdAt }`。
- **`POST /gm/v1/players/{id}/ban`**
  - 请求 `BanRequest`：`{ reason }`；响应 `ActionResult`：`{ ok, message? }`。
- **`POST /gm/v1/players/{id}/unban`**
  - 请求 `UnbanRequest`：`{ reason }`；响应 `ActionResult`：`{ ok, message? }`。
- **`POST /gm/v1/grants`**
  - 请求 `GrantRequest`：`{ items: [{ playerId, kind, amount }], key, note }`。
  - 响应 `Vec<GrantOutcome>`：`{ playerId, status: "granted" | "alreadyGranted" | "refused", reason }`。
- **`POST /gm/v1/players/{id}/rename`**
  - 请求 `RenameRequest`：`{ name, reason }`；响应 `ActionResult`：`{ ok, message? }`。
- **`POST /gm/v1/players/{id}/restore`**
  - 请求 `RestoreRequest`：`{ nightId, dryRun }`。
  - `dryRun: true` 返回 `RestorePreview`：`{ saveSummaryBefore, saveSummaryAfter, voidedNights, ledgerAffected, gmGrantsAffected, notRolledBack }`。
  - `dryRun: false` 返回 `RestoreResult`：`{ applied, saveVersion, saveSummaryBefore, saveSummaryAfter, voidedNights, ledgerAffected, gmGrantsAffected, notRolledBack }`。

### 4.3 夜晚与回放排查

- **`GET /gm/v1/players/{id}/nights?before=&limit=`**
  - 响应 `Vec<NightBrief>`：`{ id, status, startedAt, settledAt, simVersion, configHash, hashMatch, net }`。
- **`GET /gm/v1/nights/{id}`**
  - 响应 `NightRecord`：`{ id, playerId, status, simVersion, configHash, seed, startSnapshot, inputLog, clientCheckpoints, serverCheckpoints, checkpointTicks, clientHash, serverHash, hashMatch, result, startedAt, settledAt }`。
- **`GET /gm/v1/nights?hashMismatch=true&after=<nightId>&limit=`**
  - 按 `id` 升序返回 `Vec<NightBrief>`。

### 4.4 运营配置、审核与玩法校验

- **`GET /gm/v1/ops-config`**
  - 响应 `OpsConfigMap`（键为配置名，值为 `OpsConfigEntry`：`{ value, version, updatedAt }`）。
- **`PUT /gm/v1/ops-config/{key}`**
  - 请求 `PutOpsConfigRequest`：`{ value, expectVersion }`。
  - 响应 `PutOpsConfigResponse`：`{ version }`。
- **`GET /gm/v1/moderation/names?after=&limit=`**
  - 响应 `Vec<NameChange>`：`{ id, playerId, oldName, newName, source: "player" | "gm", verdict: "pass" | "risky" | "unchecked", operator, createdAt }`。
- **`POST /gm/v1/gameplay-config/validate`**
  - 请求 `ValidateGameplayConfigRequest`：`{ text }`。
  - 响应 `ValidateGameplayConfigResponse`：`{ ok, hash, errors }`。

### 4.5 业务事件拉取

需要游戏在 `Manifest.capabilities` 中声明 `events.read`。

- **`GET /gm/v1/events?after=<id>&limit=<n>`**
  - 查询参数：
    - `after`：游标事件 ID（整数，默认 `0`），仅返回 `id > after` 的记录。
    - `limit`：单次最大返回条数（整数，默认 `500`，上限 `1000`）。
  - 响应：按 `id` 升序返回 `Vec<GameEventRecord>`：
    ```json
    [
      {
        "id": 101,
        "playerId": 7,
        "kind": "night_settled",
        "data": {
          "nightId": 9,
          "status": "finished",
          "day": 3,
          "ch": 1,
          "net": 800,
          "bankrupt": false
        },
        "at": 1700000000000
      }
    ]
    ```
    其中 `at` 为事件发生时间的 Unix 毫秒整数（`i64`）。
  - 通用 `kind` 与 `data` 字段约定：

    | `kind` | `data` 字段 | 说明 |
    | --- | --- | --- |
    | `run_started` | `{ "day": int, "ch": int }` | 新一轮开局 |
    | `night_settled` | `{ "nightId": i64, "status": string, "day": int, "ch": int, "net": i64, "bankrupt": bool }` | 夜晚结算 |
    | `chapter_completed` | `{ "ch": int, "day": int }` | 章节通关 |
    | `run_reset` | `{ "day": int, "ch": int }` | 重开/重置 |
    | `ad_claimed` | `{}` | 激励广告领取 |

  - 口径与兼容性说明：
    - 游戏可以上报上述 5 种之外的其他 `kind`，中台会自动忽略不认识的 `kind`（不报错、不影响游标推进）。
    - `ch` 为章节序号，必须与 `Manifest.chapters[].n` 使用同一口径；章节序号从 `0` 开始还是从 `1` 开始，由游戏侧在清单与事件之间自行保证一致。

---

## 5. 错误响应格式

所有非 2xx 错误响应均返回 JSON `GmError`：

```json
{
  "code": "BAD_SIGNATURE",
  "message": "人类可读错误说明"
}
```
