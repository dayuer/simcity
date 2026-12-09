# 全盘现金流统一与经营账本架构（v57）

## 1. 设计目标

在 `SIM_VERSION = 57` 之前，工作区存在以下对账断裂与口径混用问题：

1. **现金入口分散**：白天指令（`command.rs`）、夜间订单（`night/driver.rs`）、夜间事件/固定费用/系统费/事故/官司/救济（`night.rs`）和服务端地盘奖励（`save.rs`）各自直接裸改 `state.cash`，没有全盘流水归档。
2. **订单分账精度与语义混用**：
   - `NightStats` 与 `NightLedger` 按浮点累加，整晚收工时才取整，允许 `±2` 元漂移；
   - `NightStats.ops_cost` 混入了逐单渠道成本 `channel`，部分拍板事件（`subsidy`、`charter`、`complain`、`live`、`poach`、`fareDodge` 收款）跳过 `ops_cost`；
   - `Book.subsidy` 混入了价格战「补贴老客」营销支出（`loyal_sub`），同时 `Book::company_margin()` 未扣除 `loyal_sub`，破坏了 `gross = commission + driver_net + reserve - subsidy` 的守恒；
   - `apply_accident` 直接从 `NightStats.pay` 扣减司机事故分摊，混淆了「订单分账收入」与「风险赔偿摊付」。
3. **跨日与终局缺口**：`close_night` 发生在救济注资之前，导致 `DaySnap` 与 `NightSummary` 看不到救济注资；前端 `settleView.ts` 用模糊的「夜里的决定等」残差项掩盖未对上的现金差异；前端 `cashRunway` 遗漏了司管/客服固定工资和系统服务费。

---

## 2. 统一记账核心模型

### 2.1 唯一现金流科目（`CashCat` 与 `CashFlow`）

所有现金变动统一经由 `server/crates/sim/src/ledger.rs` 中的 `CashCat`（19 科目）记入 `CashFlow`（流入为正、流出为负）：

| 分组 | `CashFlow` 字段 (`camelCase`) | 来源 |
| :--- | :--- | :--- |
| **经营活动** | `orderCash` | 非月结（及负毛利即时兜底）订单的现金净分成 |
| | `allyIncome` | 盟友溢出单分账进账 |
| | `arCollected` | 到期（满 30 晚）企业月结应收账款回款 |
| | `opsFixed` | 夜间运营固定成本 + 老带新邀约费 |
| | `labor` | 司管与客服固定工资 |
| | `systemFee` | 系统服务费（按近 30 晚单量分档 + 热区算力费） |
| | `ads` | 需求推广广告 + 招募广告 |
| | `events` | 白天司机情绪/运营事件 + 夜间拍板事件 + 商户续约优惠 |
| | `retain` | 挖角潮高薪/配车留人支出 |
| | `warBurn` | 平台补贴战「跟着烧」现金支出 |
| | `ebikeComm` | 推荐司机购买电动车的 30% 佣金进账 |
| **风险与法务** | `accident` | 事故赔付中公司自掏部分 |
| | `lawsuit` | 官司预付律师费 + 开庭庭外和解/判赔 |
| **投资与扩张** | `hireTrain` | 普招/熟招司机、增聘司管/客服、星级培训 |
| | `capex` | 买断装备（`heat`/`station`/`dashcam`）、开设司管岗位 |
| | `expansion` | 连横渠道签约、合纵结盟、吞并收购 |
| **筹资与终局** | `turfReward` | 在线版地盘费/赛季奖励（`server::save::apply_pending_ledger`） |
| | `rescue` | 现金跌破 0 时触发周转救济的注资额（`rescue_cash - cash_before`） |
| | `buyout` | 接受万象收购结局的成交款 |

### 2.2 唯一记账入口

严禁业务代码直接修改 `cash` 字段，必须调用以下三处唯一入口：

1. **白天入口**：`State::record_day_cash(cat, delta)`（`server/crates/sim/src/types.rs`）
   - 同步更新 `self.cash += delta`、`self.ledger.pending_day.add_cat(cat, delta)`、`self.ledger.total_cash.add_cat(cat, delta)`。
2. **夜间入口**：`Night::record_night_cash(cat, delta)`（`server/crates/sim/src/night.rs`）
   - 同步更新 `self.st.cash += delta`、`self.stats.cash_flow.add_cat(cat, delta)`、`self.st.ledger.total_cash.add_cat(cat, delta)`。
3. **服务端离线奖励**：`apply_pending_ledger`（`server/crates/server/src/save.rs`）
   - 反序列化 `State` 后通过 `State::record_day_cash(CashCat::TurfReward, total)` 入账。

---

## 3. 精确整数清算与三大守恒恒等式

在 `server/crates/sim/src/night/driver.rs::finish` 中，每一单即刻做精确 `i64` 拆分：

- `commission = round(total_fare * take + info_fee)`
- `driver_subsidy = round(peak_bonus)`（仅当处于高峰补贴时段）
- `promo_subsidy = loyal_sub`（价格战补贴老客，不计入司机补贴）
- `reserve = ins_per_order`（开关打开时从司机单次收入代扣）
- `driver_net = total_fare - commission + driver_subsidy - reserve`
- `co = commission - driver_subsidy - promo_subsidy - channel`

由此保障以下三大恒等式在整数域内 **0 误差** 成立（并由 `debug_assert_eq!` 与自动化测试严格护航）：

1. **订单分账守恒**：
   $$\text{Book.gross} = \text{Book.commission} + \text{Book.driver\_net} + \text{Book.reserve} - \text{Book.subsidy}$$
   $$\text{Book.company\_margin} = \text{Book.commission} - \text{Book.subsidy} - \text{Book.promo\_subsidy} - \text{Book.channel} + \text{Book.ally\_income}$$
2. **单日现金流守恒**（`close_night` 移至救济判定之后执行）：
   $$\text{DaySnap.cash\_open} + \text{DaySnap.day\_flow.net()} + \text{DaySnap.night\_flow.net()} = \text{DaySnap.cash\_close}$$
   $$\text{NightSummary.flow.net\_before\_rescue()} = \text{NightSummary.net} = \text{DaySnap.net}$$
3. **全生命周期现金守恒**：
   $$\text{Ledger.initial\_cash} + \text{Ledger.total\_cash.net()} = \text{State.cash}$$

---

## 4. 前后端一致性改造

- **收工结算页**（`apps/web/src/core/summary/settleView.ts`）：移除模糊残差行「夜里的决定等」，严格按 `NightSummary.book` 与 `NightSummary.flow` 分项列出订单净分成、老客补贴、渠道成本、盟友分账、应收记账与回款、固定运营成本、人工、系统费、夜间拍板事件、补贴战烧钱、事故与官司当晚赔付，并在底部说明中单独披露司机事故分摊 `driverAccidentPaid`。
- **经营账本页**（`apps/web/src/hud/ledgerPanel.ts`、`apps/web/src/screens/ledger.ts`）：修正 `bookMargin` 口径（减去 `promoSubsidy`），在网页与小游戏双端账本页新增三栏（昨夜 / 近7晚 / 开业以来）全盘现金流量表及「开局 + 累计净变动 = 当前账上」核对注记。
- **看板与现金撑几晚**（`apps/web/src/hud/dashboard.ts`、`apps/web/src/core/day/tables.ts`）：`retainCost` 与 `burnCost` 直接读取 `ledger.totalCash` 累计实付；`cashRunway` 与 Rust `chapters::cash_runway` 对齐，纳入司管/客服工资与按近 30 晚单量估的系统服务费。
- **运营文案对齐**：同步修正 `coupon`（¥80/晚）、`ground`（¥45/晚）、`member`（¥40/晚）、`recall`（¥30/晚）、`shuttle`（¥75/晚）及 `PlatformWar` 跟烧（¥8+当晚抽成）的界面描述。
