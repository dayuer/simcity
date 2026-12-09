# 成本结构再平衡基准（DS-197）

基于 DS-169 决策（车价 ¥2,000、公司收 30% 佣金 = ¥600、每单保险 ¥2）与 `mk-cost-rebalance-way` 方案，在保持上述定价与全部检查阈值不变的前提下，对以下 4 个参数进行了再平衡调整（`SIM_VERSION` 14 → 15）：

| 参数 | 原值 | 新值 | 位置 | 作用说明 |
| --- | --- | --- | --- | --- |
| `FREE_INFO_FEE` | ¥5（沿用 `INFO_FEE`） | **¥6** | `crates/sim/src/rules/constants.rs`、`night/driver.rs` | 仅在免佣期（`take == 0`）生效，每单净利从 ¥3 提升至 ¥4，覆盖第 1–6 晚固定运营成本 |
| `COUPON_NIGHT` | ¥90 | **¥80** | `crates/sim/src/rules/constants.rs` | 适度降低「新人首单立减」每晚固定成本，避免早期抽卡叠加负收益 |
| `OPS["ground"].fixed` | ¥60 | **¥45** | `crates/sim/src/rules/ops.rs` | 适度降低「门口地推扫码」每晚固定成本，改善第 1–10 晚现金流 |
| `EBIKE_MIN_NIGHTS` | 0（无门槛） | **22** | `crates/sim/src/rules/constants.rs`、`command.rs` | 司机入职上工满 22 晚后才在自愿推荐时考虑买车，避免早期 ¥600 佣金过早冲高现金导致司管与车队提前达标 |

## 回归结果

- `sim_balance`（500 种子 × 40 晚）：
  - `pos_1_10` = **86.8%**（要求 ≥ 80%）
  - `no_rescue_15` = **100.0%**（要求 ≥ 95%）
  - `med_buff` = **18**（要求 12–20）
  - `med_mgr` = **20**（要求 20–28）
  - `med_fleet` = **27**（要求 25–35）
  - `med_c2` = **4**（要求 3–6）
  - `ch2_dur` = **6**（要求 4–12）
  - `ch3_dur` = **7**（要求 4–12）
- `scripts/chapters.mjs`：43 晚通关全部 7 章（各章耗时 `5 / 4 / 5 / 7 / 11 / 6 / 5` 晚，全部处于 4–12 晚区间）。

## P0-3 司机等级门槛与抽成档位（DS-176）

司机等级由**星级 + 累计完成单数**共同决定（旧存档 `orders` 缺省为 `0`），规则常量定义在 `crates/sim/src/rules/tiers.rs`（`SIM_VERSION` 15 → 16）：

| 等级 | key | 最低星级 | 最低累计单数 | VIP / 长途准入 | 自动派单优先减免（游戏分钟） | 默认分组 |
| --- | --- | --- | --- | --- | --- | --- |
| 青铜 | `bronze` | `0.00` | `0` | 否 | `0.00` | 新手 |
| 白银 | `silver` | `4.70` | `5` | 否 | `0.10` | 新手 |
| 黄金 | `gold` | `4.70` | `22` | 是 | `0.25` | 老手 |
| 王者 | `king` | `4.85` | `60` | 是 | `0.40` | 老手 |

- **熟手招聘**：`SENIOR_HIRE_COST = ¥1,500`、`★4.85`，入职自带 `SENIOR_INIT_ORDERS = 22`，直接达到 **黄金** 等级。
- **自动派单优先级**：接驾 ETA 超过 `AUTO_RANGE`（受 `eyes` BUFF 加成）的司机不派；其余可用司机按 `ETA - dispatch_bonus` 排序，距离相近时优先派给高等级司机。
- **VIP / 长途门槛**：均要求司机等级达到 **黄金及以上**（`tier >= DriverTier::Gold`；VIP 仍要求疲劳 `≤ 0.6`）。
- **按等级抽成档位**：通过 `Command::SetTierTake { tier, i }` 为指定等级单独设置抽成档位（`0` 免佣 0% / `1` 10% / `2` 15% / `3` 20%；`0` 免佣仅开业前 6 晚可选，之后自动切回 `10%`）。未单独设置的等级（`tier_takes[tier] == None`）沿用全局 `state.take`。各档位对应的每晚士气变化保持 `TAKE_MORALE = [+10, +5, +1, -4]`。

## P1-4 企业月结应收账款（DS-181）

- **账期**：开启 `enterprise`（企业月结客户）后，商务区（`Zone::Cbd`）完成订单的公司净分成不再当晚进入 `state.cash`，而是记入 `state.receivables`，到期日为 `day + 30`（`RECEIVABLE_DAYS = 30`）。满 30 晚后（收工结账时 `due_day <= day + 1`）自动回款进入 `state.cash`。
- **破产救济**：`run_night` 末的救济/破产判定只看 `state.cash < 0`，不把未回款应收折算为现金。
- **现金能撑几晚（`cashRunway`）**：结合当前现金、基础每晚开销、未回款应收造成的垫资压力（`remaining_ar / 30`）与未来回款节奏估算；低于 `CASH_RUNWAY_WARN_NIGHTS = 7.0` 晚时触发提前预警。
- **兼容**：`State.receivables` 与 `NightSummary.ar_added` / `ar_collected` 均带 `#[serde(default)]`，旧存档缺省为空/0（`SIM_VERSION` 16 → 17）。

## P1-3 签约商户每单返佣（DS-182）

- **返佣档位**：`PARTNER_REBATES = [3, 5, 8]`（¥3 / ¥5 / ¥8 每单），通过 `Command::SetPartnerRebate { i }` 设置（需先开启 `partner_food` 或 `partner_night`，未签约时返回 `CmdError::PartnerNotSigned`）。
- **单量倍率**：`PARTNER_REBATE_MULTS = [1.30, 1.45, 1.65]`（¥3 档保持原 1.30 倍），返佣越高，对应签约商圈（餐饮街 / 酒吧街）单量越多，同时每完成一单扣除对应返佣，每单毛利越低（`SIM_VERSION` 17 → 18）。

## P1-2 结构化价格方案（DS-183）

### 对外接口变化（`SetPrice` → `SetFarePlan`）
- `Command::SetPrice { i: u32 }`（JSON `{"type":"setPrice","i":...}`）正式替换为 `Command::SetFarePlan { i: u32 }`（JSON `{"type":"setFarePlan","i":...}`），`i` 取值 `0..3` 对应 `FARE_PLANS[i]`。
- `State.price` 字段更名为 `State.fare_plan`（JSON `farePlan`），并带 `#[serde(default = "default_fare_plan", alias = "price")]`：旧存档中的 `"price": 0/1/2` 自动映射到对应价格方案 `0/1/2`。
- `rules_json()` 导出 `farePlans: FarePlan[]`（同时保留 `prices` 别名以便渐进迁移）。

### 车费公式与三套价格方案
- **公式**：`车费 = 起步价（夜间 22:00 起更高，含起步里程） + 超出里程费 + 超出免等时长后的等候费 + 长途返程费`；随后叠乘 `brand` BUFF、VIP（×2.2）、恶劣天气加价（×1.3）、片区加成与地盘 +15%（等候费在接驾完成时按实际等候时间 `tp - t0` 计算加收）。
- **三套方案（`FARE_PLANS`）**：
  - `0` 实惠跑量：白天起步 ¥28 / 夜间 ¥38（含 5km），超程 ¥7/km，免等 10 分后 ¥1.0/分，长途返程 +15%，需求 ×1.25
  - `1` 标准均衡：白天起步 ¥36 / 夜间 ¥46（含 5km），超程 ¥8/km，免等 8 分后 ¥1.5/分，长途返程 +25%，需求 ×1.00
  - `2` 尊享长途：白天起步 ¥48 / 夜间 ¥62（含 5km），超程 ¥10/km，免等 6 分后 ¥2.0/分，长途返程 +35%，需求 ×0.72
- `SIM_VERSION` 18 → 19。

## P1-1 兼职司机按时薪与天气决定上线（DS-184）

- **上线率曲线（`driver_online_prob`）**：`base = (0.42 + hourly_yuan * 0.022).clamp(0.42, 0.98)`；雨雪/暴雨天气（`rain` / `storm` / `snow`）乘以 `0.78`，最终钳位至 `[0.20, 0.98]`。
- **时薪估算（`driver_hourly_yuan`）**：上过工的司机按 `last_earn / 10.0`（每晚 10 小时）；新司机按当前价格方案与有效抽成兜底估算 `25.0 * plan.mult * (1 - take)`。
- **与轮休关系**：`shift_off = true` 强制不上线；未轮休司机每晚开工时按 `n.rng.frac() < prob` 确定性决定是否上线。
- **白天预计上线人数（`expected_online_drivers`）**：所有未轮休司机的上线概率之和四舍五入取整，作为「今晚预计上线 N 人」（`SIM_VERSION` 19 → 20）。
