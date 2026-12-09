# 司机端对接清单（夜鹰代驾 联网版）

> **已归档：游戏只作为独立 H5 发布，不再接入司机端（决定日期：2026-11-20，决定 `no-driver-app`）。**
>
> 司机端集成（JSBridge、票据签发、回调、接单拦截、WebView 限制）已取消，不再等待司机端答复与排期。本清单仅作为历史契约归档留存，不是首发或后续版本的需求；游戏登录与运行完全独立。

给司机端团队的书面清单。读完应该能直接排期，不需要再来回问。

- 规格依据：`docs/superpowers/specs/2026-11-19-daijia-sim-online-design.md` §5.1、§5.6、§6、§7
- 接口依据：`docs/superpowers/plans/2026-11-19-roadmap.md` §2.1、§2.5、§4 E1
- 签名示例复算脚本：`docs/integration/sign-example.mjs`（`node docs/integration/sign-example.mjs`）

## 0. 约定

| 项 | 约定 |
|---|---|
| 游戏域名 | 下文记作 `GAME_ORIGIN`（历史占位）。**不适用（已归档）** |
| 游戏后台地址 | `https://GAME_ORIGIN/api/...` |
| 时间 | 全部用 Unix 秒（UTC）。示例里的时间戳只为演示 |
| 编码 | 请求和响应体都是 UTF-8 JSON；`Content-Type: application/json` |
| 错误体 | `{"error": "<code>"}`，见每节的错误表 |

我们承担的事：游戏后台、游戏前端、签名校验的实现。司机端承担的事：JSBridge、票据签发、三个回调的调用、接单时的入口和 WebView 控制。

## 状态总览

状态取值：**已确认**（司机端书面接受）、**已修改**（司机端要求改，内容已改进本文）、**不适用（已归档）**（决定 `no-driver-app`，不再接入司机端）。

决定记录：游戏只作为独立 H5 发布，不再接入司机端（决定 `no-driver-app`，2026-11-20），不再等待司机端答复与排期，因此下表各项均为**不适用（已归档）**。

| 条目 | 章节 | 状态 |
|---|---|---|
| JSBridge `getGameTicket()` | §1.1 | 不适用（已归档） |
| JSBridge `share()` | §1.2 | 不适用（已归档） |
| JSBridge `close()` | §1.3 | 不适用（已归档） |
| 票据格式（ES256、`kid`、60 秒） | §2.1 | 不适用（已归档） |
| 公钥交付和 `kid` 轮换 | §2.2、§2.4 | 不适用（已归档） |
| 票据传递：JSBridge 优先，URL `#` 备选 | §2.5 | 不适用（已归档） |
| 回调签名（HMAC、共享密钥） | §3.1 | 不适用（已归档） |
| `/api/admin/revoke` | §3.2 | 不适用（已归档） |
| `/api/admin/busy` | §3.3 | 不适用（已归档） |
| `/api/admin/order-done`（阶段 3） | §3.4 | 不适用（已归档） |
| 接单时的入口、WebView、票据拒发 | §4 | 不适用（已归档） |
| WebView 只允许游戏域名 | §5 | 不适用（已归档） |

修订记录见第 8 节。

---

## 1. JSBridge

只对游戏域名开放，只暴露 3 个方法。**不提供**手机号、定位、支付等能力。

### 1.1 `getGameTicket()`

游戏页面加载后调用，司机端向自家后台申请一张票据（见第 2 节）并返回给页面。

请求（页面 → 司机端 App）：

```js
const res = await window.DaijiaBridge.getGameTicket();
```

成功响应：

```json
{ "ok": true, "ticket": "eyJhbGciOiJFUzI1NiIsInR5cCI6IkpXVCIsImtpZCI6ImRydi0yMDI2LTExIn0.eyJzdWIiOiJkcnZfMTAwODYiLCJjaXR5IjoiU1oiLCJhdWQiOiJkYWlqaWEtZ2FtZSIsImp0aSI6IjdmM2MyYTEwLTRiOGUtNGQxYS05ZTBmLTJjNWI2YTdkOGU5MCIsImlhdCI6MTc5NTA0NjQwMCwiZXhwIjoxNzk1MDQ2NDYwfQ.<签名>" }
```

失败响应（司机在接单中、未登录、后台不可用时都走这里）：

```json
{ "ok": false, "error": "busy" }
```

| `error` | 含义 | 游戏前端的处理 |
|---|---|---|
| `busy` | 司机正在接单，拒发票据 | 显示「接单中，安全第一，送完这单再回来」 |
| `not_logged_in` | 司机端未登录 | 提示去司机端登录 |
| `unavailable` | 司机端后台不可用 | 稍后重试 |

规则：
- 票据有效期 60 秒，页面拿到后立即 POST 给游戏后台（第 2.3 节），不缓存。
- 票据不得放进 URL 查询参数。

### 1.2 `share({title, image})`

分享到朋友圈、邀请同事。**阶段 3 才需要**，阶段 1b 不依赖它。

请求：

```js
window.DaijiaBridge.share({
  title: '我在夜鹰代驾开了一家公司，来挑战我的片区',
  image: 'https://GAME_ORIGIN/share/card.png'
});
```

响应：无返回值。司机端分享面板关闭后页面不需要回调。如需要成功/取消的反馈，请在排期时说明，我们再加一个回调。

### 1.3 `close()`

游戏页面请求关闭 WebView，回到司机端首页。游戏前端在下列情况调用：玩家点「退出游戏」、或者收到游戏后台的 `session.paused` 后用户确认退出。

请求：

```js
window.DaijiaBridge.close();
```

响应：无返回值。司机端直接关闭 WebView。

---

## 2. 免登票据签名

司机端后台用**私钥**签发 JWT，游戏后台只持有**公钥**，验签。游戏后台被攻破也无法伪造司机身份。

### 2.1 票据格式

算法：`ES256`（ECDSA P-256 + SHA-256）。签名按 JOSE 规范使用 r‖s 原始格式（64 字节，不是 DER）。

头部：

| 字段 | 值 | 说明 |
|---|---|---|
| `alg` | `"ES256"` | 必须是这个值，其他算法游戏后台一律拒绝 |
| `typ` | `"JWT"` | |
| `kid` | 例如 `"drv-2026-11"` | 标明用哪把密钥签的，见第 2.4 节 |

载荷：

| 字段 | 类型 | 说明 |
|---|---|---|
| `sub` | string | 司机 ID |
| `city` | string | 城市编码，例如 `"SZ"` |
| `aud` | string | 固定为 `"daijia-game"` |
| `jti` | string | 唯一编号（UUID），游戏后台用来防重放 |
| `iat` | number | 签发时间，Unix 秒 |
| `exp` | number | 过期时间，签发后 **60 秒** |

**不带**姓名、手机号等个人信息。

示例（解码后的内容，签名部分用 `<签名>` 代替）：

```json
// header
{ "alg": "ES256", "typ": "JWT", "kid": "drv-2026-11" }
// payload
{
  "sub": "drv_10086",
  "city": "SZ",
  "aud": "daijia-game",
  "jti": "7f3c2a10-4b8e-4d1a-9e0f-2c5b6a7d8e90",
  "iat": 1795046400,
  "exp": 1795046460
}
```

每次签发的签名都会不同（ECDSA 带随机数），以 `sign-example.mjs` 每次运行的输出为准。

### 2.2 公钥和 `kid`

- 司机端提供公钥，格式为 JWK（P-256，`kty: "EC"`、`crv: "P-256"`），每把都带 `kid`。
- 示例（**示例公钥，非生产**）：

```json
{
  "kid": "drv-2026-11",
  "kty": "EC",
  "crv": "P-256",
  "x": "<32 字节的 x 坐标，base64url>",
  "y": "<32 字节的 y 坐标，base64url>",
  "alg": "ES256",
  "use": "sig"
}
```

- 生产公钥通过双方约定的渠道交换（不放在聊天或仓库里），由我们写入游戏后台的配置。

### 2.3 游戏后台怎么验（我们的实现，供司机端确认理解一致）

请求：页面把票据 POST 到 `/api/auth/ticket`。

```http
POST /api/auth/ticket HTTP/1.1
Host: GAME_ORIGIN
Origin: https://GAME_ORIGIN
Content-Type: application/json

{"ticket":"eyJhbGciOiJFUzI1NiIsInR5cCI6IkpXVCIsImtpZCI6ImRydi0yMDI2LTExIn0.eyJzdWIiOiJkcnZfMTAwODYiLCJjaXR5IjoiU1oiLCJhdWQiOiJkYWlqaWEtZ2FtZSIsImp0aSI6IjdmM2MyYTEwLTRiOGUtNGQxYS05ZTBmLTJjNWI2YTdkOGU5MCIsImlhdCI6MTc5NTA0NjQwMCwiZXhwIjoxNzk1MDQ2NDYwfQ.<签名>"}
```

成功：`204 No Content`，并下发会话 Cookie（`__Host-sid`）。票据立即作废。

验证顺序：

1. `alg` 必须是 `ES256`，否则拒绝；
2. 按 `kid` 选公钥验签，`kid` 不认识即拒绝；
3. `aud` 必须是 `daijia-game`；
4. `exp` 检查，允许 30 秒时钟偏差；
5. `jti` 插入 `used_tickets` 表，主键冲突即已用过，拒绝；记录保留 120 秒后清理。

失败响应：

```json
{ "error": "unauthorized" }
```

以下情况都返回 `401 unauthorized`，不区分原因（避免给攻击者提示）：签名不对、`kid` 未知、算法不对、过期、`aud` 不对、票据已用过。

### 2.4 密钥轮换

- 游戏后台配置里可以**同时**放新旧两把公钥，各带 `kid`。
- 轮换流程：① 司机端生成新密钥（新 `kid`），把新公钥交给我们；② 我们加入配置上线；③ 司机端切换签发用新密钥；④ 旧公钥保留至少 1 天（覆盖最长 60 秒的票据加一段余量），然后由我们移除。
- 司机端在切换前请告知我们时间点。

### 2.5 票据的传递方式

- **首选** JSBridge（第 1.1 节）。
- **备选**（司机端暂时提供不了 JSBridge 时）：URL 的 `#` 之后带 `#ticket=<JWT>`。页面读取后立即用 `history.replaceState` 清除。`#` 之后的内容不会进服务器日志和 Referer，但会留在页面内存里，所以仍然只允许 60 秒有效期。
- 无论哪种方式，票据都**不得**放在 URL 查询参数（`?ticket=`）里。

---

## 3. 三个回调（司机端 → 游戏后台）

三个回调的接口都在游戏后台，司机端后台调用。

### 3.1 签名方式（三个回调共用）

请求头：

| 头 | 值 |
|---|---|
| `x-ts` | 当前 Unix 秒 |
| `x-sig` | 十六进制的 HMAC-SHA256 |

签名原文：

```
"{ts}\n{METHOD}\n{path}\n" + 原始请求体
```

- `METHOD` 为大写（`POST`），`path` 为请求路径（不含域名，例如 `/api/admin/busy`），请求体按发送时的原始字节拼接（不要重新序列化）。
- `x-sig = hex(HMAC_SHA256(secret, 签名原文))`。
- 游戏后台拒绝条件：`|now - x-ts| > 60` 秒；`x-sig` 对不上（包括请求体被篡改）。失败返回 `401 unauthorized`。

**共享密钥**：HMAC 用的是双方共享的密钥，部署时通过安全渠道交换，**不写进文档、不进仓库、不发在聊天里**。这是和第 2 节公钥签名不同的一点，接入前需要确认司机端能否安全保存共享密钥。**不适用（已归档）**。

计算示例（用 `sign-example.mjs` 复算，示例密钥仅用于本文档）：

```js
import { createHmac } from 'node:crypto';
const ts = 1795046400;
const body = '{"driverId":"drv_10086","busy":true}';
const sig = createHmac('sha256', SECRET).update(`${ts}\nPOST\n/api/admin/busy\n${body}`).digest('hex');
// 示例（SECRET = "example-only-not-a-real-secret"）：acdd3b9977f0179f1e276329d28bde856bce8f10b2a641cc857cdc8feabba9c8
```

错误表（三个回调共用）：

| 状态码 | `error` | 含义 |
|---|---|---|
| 401 | `unauthorized` | 签名不对、时间差超过 60 秒、请求体被改过 |
| 400 | `bad_body` | JSON 不合法或字段缺失 |
| 404 | `not_found` | 司机不存在 |
| 429 | `too_many` | 触发限流 |
| 500 | `internal` | 游戏后台错误，司机端按可重试处理 |

### 3.2 `POST /api/admin/revoke`：作废司机的所有会话

**何时调**：司机被封号、离职、账号注销时。

请求：

```http
POST /api/admin/revoke HTTP/1.1
Host: GAME_ORIGIN
Content-Type: application/json
x-ts: 1795046400
x-sig: <见 3.1>

{"driverId":"drv_10086"}
```

成功：`204 No Content`。效果：该司机所有会话立即失效，所有设备下次请求返回 `401`，并通过 WebSocket 推送 `session.revoked` 后断开。

幂等：对同一司机重复调用没有副作用。

### 3.3 `POST /api/admin/busy`：设置接单状态

**何时调**：
- 司机**开始接单**（订单从接单到结束）时，调一次 `{"busy": true}`；
- 订单**结束**（完成或取消）时，调一次 `{"busy": false}`。

请求（开始接单）：

```http
POST /api/admin/busy HTTP/1.1
Host: GAME_ORIGIN
Content-Type: application/json
x-ts: 1795046400
x-sig: acdd3b9977f0179f1e276329d28bde856bce8f10b2a641cc857cdc8feabba9c8

{"driverId":"drv_10086","busy":true}
```

成功：`204 No Content`。效果：
- `busy: true`：此后该司机的 `/api/night/start`、`/api/night/batch`、`/api/turf/challenge` 返回 `423 busy`；如果有一晚正在进行，游戏后台通过 WebSocket 推送 `session.paused`。
- `busy: false`：恢复正常。

请求（订单结束）：

```json
{"driverId":"drv_10086","busy":false}
```

**关键要求**：`busy: true` 必须在司机**接单的那一刻**发出，不能等到出发。如果订单结束的回调没有发出（网络故障等），游戏会一直显示忙碌。请在司机端增加重试（建议至少重试到成功，间隔指数退避），并在排期时告诉我们最长允许的延迟。

### 3.4 `POST /api/admin/order-done`：真实完成一单（阶段 3）

**何时调**：订单真实完成（乘客到达、司机确认结束）后调一次。游戏里发 1 张出车令，**每人每天最多 5 张**。

请求：

```http
POST /api/admin/order-done HTTP/1.1
Host: GAME_ORIGIN
Content-Type: application/json
x-ts: 1795046400
x-sig: <见 3.1，按请求体计算>

{"driverId":"drv_10086","orderId":"ORD20261119001"}
```

成功：`204 No Content`。

- `orderId` 必须是司机端的订单号，同一个 `orderId` 只发一次奖励。重复调用幂等，返回 `204`，不会重复发奖。
- 每日上限由游戏后台判断：超过 5 张的订单依然返回 `204`，但不再发出车令（避免司机端因为上限而重试风暴）。

---

## 4. 接单时的行为

代驾司机可能在赶路或开车途中打开游戏，这是现实中的安全问题，要两边一起拦。

### 4.1 司机端需要做的

1. **隐藏或禁用游戏入口**：司机有进行中的订单（从接单到结束）时，首页不显示游戏入口；入口置灰时点击无效。
2. **关闭正在开着的 WebView**：接单那一刻，如果游戏 WebView 正开着，直接关闭它（不需要等玩家确认）。
3. **拒绝签发票据**：接单期间，`getGameTicket()` 返回 `{"ok": false, "error": "busy"}`（第 1.1 节），并且不向后台申请票据。
4. **调用 `/api/admin/busy`**：接单时 `busy: true`，订单结束时 `busy: false`（第 3.3 节）。

### 4.2 游戏侧会做的

收到 `busy: true` 后：

- `/api/night/start`、`/api/night/batch`、`/api/turf/challenge` 返回 `423 busy`；
- 如果正在进行一晚，通过 WebSocket 推送 `session.paused`；游戏前端暂停画面，显示「接单中，安全第一，送完这单再回来」，并自动提交当前的操作日志，剩下的时间按自动化结算。

### 4.3 接单中的请求示例

游戏前端在接单中再次开新夜：

```http
POST /api/night/start HTTP/1.1
Cookie: __Host-sid=...
Origin: https://GAME_ORIGIN
Content-Type: application/json

{"simVersion":"1.4.0"}
```

响应（司机处于忙碌状态）：

```json
{ "error": "busy" }
```

状态码 `423 Locked`。

---

## 5. WebView 域名限制

- WebView **只允许加载游戏域名** `GAME_ORIGIN`。
- 页面里其他域名的链接，交给系统浏览器打开，不在 WebView 内打开。
- JSBridge **只对游戏域名开放**，其他域名的页面不能调用。
- 游戏页面的 CSP 只允许加载游戏自己域名的脚本和资源，不引入第三方脚本。WebAssembly 需要 `'wasm-unsafe-eval'`。
- 游戏会话 Cookie 是 `__Host-sid`：`Secure; HttpOnly; SameSite=Lax; Path=/`，不设 `Domain`，只有游戏域名能收到，司机端的其他页面拿不到。

请求示例（WebView 导航到其他域名时，司机端的判断）：

```js
// 司机端 WebView 的 shouldOverrideUrlLoading 之类的回调里
const allowed = new URL(url).origin === 'https://GAME_ORIGIN';
if (!allowed) { openInSystemBrowser(url); return true; }
```

---

## 6. 待确认（已归档，不再等司机端答复）

已归档（决定 `no-driver-app`，2026-11-20）：游戏只作为独立 H5 发布，不再接入司机端，不再等待司机端答复以下问题。

| # | 问题 | 司机端答复 | 状态 |
|---|---|---|---|
| 1 | 游戏域名 `GAME_ORIGIN`（正式域名需要备案，由我们处理） | 不再等待司机端答复 | 不适用（已归档） |
| 2 | 三个回调的 HMAC 共享密钥如何安全交换、存放、轮换 | 不再等待司机端答复 | 不适用（已归档） |
| 3 | 票据公钥首次交付的 `kid` 命名；轮换提前量（我们建议旧钥保留至少 1 天） | 不再等待司机端答复 | 不适用（已归档） |
| 4 | `busy` 网络故障时能否保证 `busy: false` 最终送达，最长允许延迟 | 不再等待司机端答复 | 不适用（已归档） |
| 5 | JSBridge 返回格式 `{ok, ticket, error}` 能否按此实现，或改成现有 App 格式 | 不再等待司机端答复 | 不适用（已归档） |
| 6 | `share()` 是否与阶段 1b 同期（本文档原定阶段 3） | 不再等待司机端答复 | 不适用（已归档） |
| 7 | `order-done` 订单号的唯一性和格式 | 不再等待司机端答复 | 不适用（已归档） |

## 7. 排期（已归档）

已归档（决定 `no-driver-app`，2026-11-20）：不再接入司机端，不再等待司机端团队排期。

| 项 | 状态 | 所属阶段 |
|---|---|---|
| JSBridge `getGameTicket()`、`close()` | 不适用（已归档） | 原定阶段 1b |
| 票据签发与公钥交付 | 不适用（已归档） | 原定阶段 1b |
| `/api/admin/revoke`、`/api/admin/busy` 调用 | 不适用（已归档） | 原定阶段 1b |
| 接单时的入口、WebView、票据拒发 | 不适用（已归档） | 原定阶段 1b |
| JSBridge `share()` | 不适用（已归档） | 原定阶段 3 |
| `/api/admin/order-done` 调用 | 不适用（已归档） | 原定阶段 3 |

## 8. 修订记录

- 2026-11-19 DS-75：司机端部分接受清单；决定先作为独立 H5 发布。对游戏侧的影响见 `.beluga/reports/e1-revise.md`。
- 2026-11-19 DS-76：按上表标注状态；书面排期和逐条答复待贴入后更新。
- 2026-11-19 DS-86（决定 driver-paused）：用户暂时不接入司机端，没有书面排期原文。第 6、7 节改为暂缓，删去负责人、日期和待定占位。接入前的准备见 `.beluga/reports/e1-revise.md`。
- 2026-11-20 DS-119（决定 no-driver-app）：已归档。游戏只作为独立 H5 发布，不再接入司机端，不再等待司机端答复与排期；第 6、7 节及状态总览改为「不适用（已归档）」。
