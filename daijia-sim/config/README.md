# 游戏配置

配置都是 JSON + `//` 注释，是**唯一来源**，sim 的 Rust 代码和浏览器里的白天面板都读它们，代码里不再写死这些数。对外只有一个合成配置哈希：`fnv1a64(city_hash + ":" + game_hash)`，两端核对、开局校验、`runs.config_hash` 用的都是它。

配置按「谁的事实归谁」分两份文件：

| 文件 | 装的是什么 | 谁读它 |
| --- | --- | --- |
| `config/city.jsonc` | 江城的**城市事实**：道路物理、地图比例、交通基础速度，以及真实日历（2010–2026 的法定假日、调休、农历、节气）、逐月气候、天气物理、城市事件。同一天对所有剧本是同一套事实 | `city` crate（编译时嵌入，运行时只查表） |
| `config/games/daijia.jsonc` | 代驾的**玩法数值**：需求、车费、司机、对手……以及代驾对城市事实的**反应**（`calendar` 组、`roads` 的加压参数） | `daijia` crate 和浏览器里的白天面板 |

## `city.jsonc`：城市事实

只放江城自己的事实，换剧本也不变：

- 道路物理：`roads` 的开关（`enabled`）、升档成本（`level_cost`、`epoch_min`、`level_at`）、封桥绕行（`detour_add`、`bridge_spill`）。
- 地图比例：`map.km_per_tile`。
- 交通方式基础速度：`travel.bike_speed` / `travel.car_speed`。
- `calendar`：真实日历数据表，2010–2026 共 17 个真实年份（`first_year` 起，玩到表尾从第一年重轮）。
  每年一条：`jan1_weekday`（1 月 1 日是周几）、`lunar_first_day` + `lunar_months`（农历月表，朔日和大小月）、
  `dongzhi`（冬至日）、`legal`（法定假日：`off` 放假哪几天、`work` 调休哪几天上班）。
  放假安排按国务院办公厅每年通知录入，由 `tools/calendar` 从 tyme4rs 1.5.1 生成后人工核对；
  与官方通知不一致的 4 天按通知修正，出处和换算见 `docs/knowledge/o2o/江城日历数据来源.md`。
  运行时不依赖 tyme4rs：`city::calendar::day(n, map_seed)` 只查表，农历核对在测试里
  （`server/crates/city/tests/calendar_vs_tyme.rs`，逐日对照，录错就让测试失败）。
- `climate`：逐月气候（武汉 1991–2020 气候平均）：`t` 当月平均最低/最高气温，`wx` 当月天气权重（千分比），
  外加 `snow_cap`（雪天气温上限）、`rain_minus`（雨的降温）。
- `weather`：六种天气的**物理影响**（城市事实）：`bike`/`car` 骑车/开车速度倍率、`dark` 夜色加深、`acc` 事故系数。
- `seasons`：四季的 key 和名字（季节按公历月份算，3–5 月春、6–8 月夏、9–11 月秋、12–2 月冬）。
- `events`：城市事件参数。`match_night_p` 赛事夜概率（表内每轮前 `skip_first` 天不出、法定假日放假日不出）、
  `policy_*` 政策冲击（按 ISO 周抽，命中连 `policy_weeks` 周）。
- `festivals` / `holidays`：不放假的传统节日和消费节点（除夕、元宵、七夕、冬至、情人节、618、双十一……，`since` 表示从哪年起存在），
  法定假日的 key → 中文名。key 是 `DayInfo` 对外暴露的事实 key。

## `games/daijia.jsonc`：代驾对城市的反应

代驾剧本的玩法数值：价格、抽成、概率、门槛、天数，以及代驾对路况的加压参数——`roads` 里的商圈权重（`zone_weight`、`zone_radius`）和爆单（`burst_add`、`burst_dur`）是代驾对散场爆单的反应，所以留在剧本配置里，不进 `city.jsonc`。

其中 `calendar` 组是「代驾怎么反应城市事实」：

- `start`：开局日（第 1 晚 = 江城二年五月二日，2011-05-02 周一，劳动节假期最后一天）。
- `shifted_workday_dow` / `holiday_dow` / `holiday_last_dow`：需求星期映射——调休上班的周六日按工作日曲线；
  放假日按周六曲线，假期最后一天按周日曲线（返程晚、收得早）。
- `season_react`：按季节 key（必须与 city.jsonc `seasons` 一致）配各商圈单量倍率。
- `weather_react`：按天气 key（必须与 city.jsonc `weather` 一致）配总单量倍率 `dem` 和商圈倍率；
  车速、夜色、事故是城市事实，这里不重复配。
- `holiday_react`：按节日 key（必须在 city.jsonc 的 `holidays` 或 `festivals` 里）配 `dem`、商圈倍率、
  固定爆单 `bursts`；多天假日用 `on`（all/first/last/mid）选生效的天。
- `match_night_zone_mult` / `match_react`、`layue_workday_cbd_mult`、`policy_cbd_mult`：
  赛事夜、腊月上班日、政策冲击的代驾反应（事件何时发生是城市事实，这里只配倍率和爆单）。

新剧本加一份 `config/games/<id>.jsonc`，结构和校验跟代驾同一套。

## 怎么生效

| 场景 | 用哪份配置 |
| --- | --- |
| `scripts/check.sh`、golden、`scripts/determinism.mjs`、`cargo test`、`sim_balance` | 仓库里的 `config/city.jsonc` + `config/games/daijia.jsonc`（编译时嵌进二进制的默认配置） |
| 服务器 | 环境变量 `GAME_CONFIG_DIR=<目录>`：目录下的 `city.jsonc` 和 `games/daijia.jsonc`，缺哪个文件用哪个的默认配置（启动日志会写明来源和哈希） |
| 浏览器 | 启动时从 `GET /api/daijia/config` 拉服务器正在用的两份，装进 wasm，合成哈希对不上就拒绝开局 |

**改一个数**：编辑文件（或复制一份、只留想改的字段），重启服务器即可，不用重新构建。没写的字段回落到默认值；
注意数组是整体替换（例如改一个渠道的签约费要把 `alliance.channels` 四项都写上）。

## 校验

- 配置文件不是合法 JSON、字段名拼错（未知字段）、类型不对、概率不在 0..1、表长度不对等，**服务器启动时直接报错退出**，不会悄悄用默认值（`GAME_CONFIG_DIR` 下缺整个文件不算错，用那份的默认值）。
- 浏览器端和服务器的合成配置哈希（规范化 JSON 的 FNV-1a-64）不一致时，页面提示刷新；开局接口带 `configHash` 且对不上返回 426 `reload`。

## 注意

- 改任何数值都会改变模拟结果（`SIM_VERSION` 只管代码行为；数值变了靠配置哈希区分两端是否一致）。
  已存的历史夜晚用新数值重放不会得到同样的结果，线上存档要迁移时先想好。
- 界面里每一章的目标文案、运营手段说明里带数字的文字（如「约 ¥90/晚」）是写在代码里的文字，改了数值要同步改文案。
- 还在代码里的数值见 PR 说明里的「尚未抽取」清单。

## 分组（games/daijia.jsonc 的顶层键）

`economy` 经济与招人 · `ops` 运营手段成本与夜里的效果 · `equipment` 装备价格 · `staff` 人力成本（司管、客服） · `system` 系统服务费 · `refill` 夜晚储备与出车令的按时间补充（含每日自动补充上限，服务器计时） · `night` 夜班时间、检查点间隔（`checkpoint_ticks`）与派单（含开工错峰） · `dispatch` 调度与撮合 · `roads` 路况加压（商圈权重、爆单；道路物理在 `city.jsonc`） ·
`demand` 总单量与各商圈潮汐曲线 · `orders` 订单类型、里程与完单评分 · `drivers` 司机疲劳、休息与挑热区（基础速度在 `city.jsonc` 的 `travel`） ·
`incident` 难缠客人 · `accident` 事故与保险 · `return_trip` 返程难 · `lawsuit` 官司 · `alliance` 连横/合纵/吞并 · `rivals` 同城对手 · `characters` 人物 ·
`platform` 大平台（市场台阶与补贴波） · `chapters` 五章历史线与平衡验收区间 · `contracts` 服务商合同 · `title` 成长名号 · `chapter_events` 章内拍板事件 · `fare` 车费与抽成 · `tiers` 司机等级 · `calendar` 季节天气节日 · `retention` 司机留存与招募广告 · `reputation` 区域口碑与派单倍率 · `ledger` 经营账本（只影响报表）

- `staff`：人力成本。司管是「开岗（`manager_setup_cost`，含第 1 名）+ 再雇（`manager_hire_cost`）+ 每晚工资（`manager_wage`）」，管理半径 `manager_span` 决定覆盖多少司机（覆盖内才自动安排休息）；客服按待处理事项雇人，`case_weight` 是各类事项的工作量，积压 `escalate_nights` 晚后升级。规格见 `docs/superpowers/specs/2026-11-22-labor-costs.md`。
- `system`：系统服务费。调度系统按近 `fee_window_nights` 晚完成单数在 `fee_tiers` 里分档按单收（每档 `[单数起点, 每单费]`，起点严格递增、第一项为 0），热区预测另加 `heat_per_order` 元/单。
- `dispatch`：调度与撮合。批处理窗长、召回分桶、体力门槛（预计本单疲劳的每分钟疲劳率读 `drivers.fat_to_pickup` / `fat_driving`）、偏远单公里线、三种派单策略的减免、干坐惩罚，以及商圈动态溢价的扫描间隔、升降档阈值、档位、上限、价格敏感度和运力引导。规格见 `docs/superpowers/specs/2026-11-21-dispatch-matching.md`。
- `rivals`：同城对手与后期竞争。含树大招风威胁度计算（`share_from`、`share_to`、`leader_bonus`、`act_threat_k`、`act_p_cap`）、价格战（`follow_fare`、`service_rate`、`loyal_sub`、`war_burn`、`war_exit_cash`、`war_max_nights`、`war_cooldown`）、挖角潮（`poach_targets`、`retain_bonus`、`poach_leave_*`）、新对手进城（`entrant_gap_weeks`、`entrant_cash`、`entrant_promo_nights`、`entrant_names`、`independent_rivals_range`）。规格见 `docs/superpowers/specs/2026-11-22-late-competition.md`。
- `platform`：大平台。`market` 是市场台阶（飞鸽进城日起散客倍率 `walkin_mult`、挖人概率 `poach_p`、平台抽司机的 `take`，按日期取最近一档）；`waves` 是补贴波（每个波只有一轮：`enter` 进场、`ebb` 停补、波内逐周 `walkin_mult_by_week`、停补后 `walkin_mult_after`、免单周三这类 `event_days`）。另有用户叛逃与停补回流（`defect_rate`、`rating_wanxiang`、`return_share` 系列）。
- `chapters`：五章历史线。`list` 每章一个时间窗（`from`/`to`，江城纪年真实日期）、章末评级 `goals`（`metric` 用 `rules::chapters::METRIC` 里的 key）、复盘卡展示 `keys`、本章新开的 `ops`/`ups` 和教学节奏 `suggest_after`、章首旁白 `intro`；`bankrupt_days` 连续几晚负现金倒闭；`carry` 跳年结转比例（含 `overhead_share` 空转开销折算）；`jumps` 每两章之间一段（`market_new_users` 行情补客 + `events` 时代事件）；`targets` 是平衡验收区间——**只有 `sim_balance` 读，玩法不读**，改玩法数值不用动它，要改区间找负责人。
- `contracts`：服务商合同（快马/万象共用引擎）。`defs` 每份：`offer_from`/`offer_ch` 什么时候能签、`fixed_fee`+`tranches` 三笔分期、`deposit` 保证金、`commission_by_tier`/`traffic_by_tier` 按月度考核档位的佣金与导流、`solicit_*` 不得招揽的查处、万象特有的坏账账期/补贴账户/先赔追偿/单方下线（`ar_nights`、`subsidy_account`、`advance_pay`、`delist`）。`summary` 是合同页条款摘要（narrator 文案，改了金额要同步改）。
- `title`：成长名号（看板展示用，不影响玩法）。`tiers` 从低到高，取满足 `min_drivers` + `min_share` 的最后一档。
- `chapter_events`：章内拍板事件。`fork` 第 2 章三条路（`app_cost` 做 App 的价格）、`fatal` 江城九年 9 月 12 日全城事故（慰问拍板卡）。文案字段都是 narrator 白描。
- `economy.rent_per_night`：门面房租，每晚固定开销、不管有没有生意都要付（M4 平衡加的机制；没有它「什么都不做」的公司永远不会倒闭）。
- `demand.block_weights`：5×5 大街区抽场所的权重（5 排 × 5 列的矩阵，行 = 竖向第 1–5 排北→南，列 = 横向第 1–5 列西→东，中心街区是第 3 排第 3 列）。
  订单先按潮汐曲线定类型（food/night/snack/cbd/hotel）的份额，再在该类型的场所里按「所在街区的权重」抽一个，所以权重**只改类型内落在哪个街区，不改类型份额**；
  每格必须大于 0（每个街区都要能出单）。街区的类型写死在 `city` 的 `ZONES`（`server/crates/city/src/lib.rs`），改类型分布要改代码、升 `SIM_VERSION`。

## 平衡与叙事的检查

- 平衡：`cd server && cargo run --release -p daijia --bin sim_balance`。三种机器人（Default/Careless/Contract）各跑 `chapters.targets.seeds` 个完整五章 + 留出种子，逐章表 + 逐条对照验收区间，全过打 `balance: all targets passed`（否则退出码 1）。全量约 25–30 分钟；试数值用 `SEEDS=n` 缩样本、`SKIP_HOLDOUT=1` 跳留出、`DEBUG_SEED=n` 逐晚打印、`PROGRESS=1` 进度（正式校验别开）。
- 叙事 lint：`node scripts/narrative-lint.mjs`（章首旁白、跳年白描等 narrator 字段的标点/长度/称呼检查）和 `node scripts/copy-scan.mjs`（全量文案扫描，`--diff origin/main` 只看改动）。改任何文案字段后跑一遍。
