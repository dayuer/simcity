# 代驾历史线实施计划：从成长阶梯改成江城五章

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 代驾的玩法主线从「个体户 → 江城巨头」的目标驱动成长阶梯，换成按江城纪年走的五章历史线：章内一天一局、时间窗走完就进下一章，章间跳年；平台的进城、补贴、停补、抽成、服务商合同都按日期发生；倒闭可以从本章第一天重来。

**Architecture:** 章节定义（时间窗、目标、开放清单、旁白）、结转比例、跳年事件、对手和平台的进场日期、服务商合同条款全部进 `config/games/daijia.jsonc`。`State` 增加一个存档里的日期字段 `date`（城市日期序号），`day` 保留为「已经打了几晚」的单调计数，所有「几晚以后到期」类的计时（官司、应收、救济、广告）不动。章的推进由日期驱动，目标只在复盘卡上评级。跳年是一个纯函数 `rules::jump::apply`，按结转规则改状态并生成白描所需的数字。服务商合同是一套通用的合同引擎（签约成本、分账、考核、通知、清退），快马和万象各配一份数据，替换现在的 `aggregator` 运营手段。章首快照存在 `State` 里，重来是一条普通命令。

**Tech Stack:** Rust（`daijia` crate、ts-rs、wasm-bindgen）、TypeScript（`apps/web` 的 `games/daijia/`、`apps/minigame`）、Node 脚本、Postgres（只有一次性的旧存档重置）。

**规格：** `docs/superpowers/specs/2026-11-30-daijia-history-line-design.md`（状态：设计稿，待评审）。史料和文风：`docs/knowledge/o2o/代驾与O2O总编年.md`、`代驾-人物与专访.md`、`代驾-服务商合同结构.md`、`写法-刘韧体.md`、`剧本试写-代驾老板.md`。

---

## 待你确认

下面八件事（#1 已确认按江城九年，其余你已说按默认）。规格没写清、或规格和现有代码冲突、或两种做法都合理。每条给了「没有回音时我按什么写」，写进计划的地方都标了任务号，你改主意时只动那个任务。

| # | 问题 | 为什么要问 | 计划里按什么写 | 影响哪里 |
|---|---|---|---|---|
| 1 | ~~第 4 章窗口放在江城十年还是江城九年？~~ **已确认：江城九年** | 规格 §3 表写十年，但按 2009 + n 换算真实事件在江城九年，规格 §5 示例也是七年到九年。你定了按九年改 | 第 4 章窗口 8/1–12/31 放在江城九年；3→4 跳年隔 3 年，4→5 跳年隔 6 年 | 任务 1 的 `chapters.list[3]`、任务 9 的第 4 章旁白、任务 18 的固定日期事故；任务 24 同步改规格 §3 和试写稿里的「十年」 |
| 2 | 「被万象收购」结局还留不留？ | 现有代码里 `buyout_ending`（`rules/platform.rs`、`command.rs` 的 `PlatformBuyout` 卡）：份额过 40% 或过低时万象开价收购，接受就结束本局。规格说结局是「第五章走完进入自由经营」，主题是「没人在意」，没提收购 | 删掉（任务 3 的 Step 4，单独一步，好回退） | `rules/platform.rs`、`command.rs`、`types.rs` 的 `buyout_*`、前端 `buyoutEnding` 屏、`tests/buyout.rs` |
| 3 | 「救济」留不留？ | 现有规则：现金为负先救济一次（`economy.rescue_cash` 1000，`rescue_cd_days` 7），7 天内再负才破产。规格只写「现金连续若干天为负就倒闭」 | 按规格：删救济，改成连续 `bankrupt_days` 晚为负倒闭（任务 4）。新手第一章没了这层保护，平衡任务里用第 1 章的倒闭率盯着 | `economy.rescue_*`、`Night` 结算、`CashCat::Rescue`、`tests/ledger.rs` |
| 4 | 旧存档怎么处理？ | 规格 §8 写「不迁移，从第 1 章重新开始」。线上的存档有三类东西：`data`（存档 JSON）、`cumulative_earned`（排行榜）、`charges`/`tokens`（夜晚储备、出车令）。直接删行不行：`saves` 行在注册时创建（`auth.rs`），不会懒创建 | 写一个一次性重置工具（任务 10）：只把 `data` 换成新开局，`cumulative_earned`、`charges`、`tokens` 保留，正在跑的夜晚作废。由你在上线时亲手运行。如果你想连排行榜一起清零，改工具里一行 | 任务 10、任务 24 的上线清单 |
| 5 | 第 1 章从 5 月 1 日开始，还是 5 月 2 日？ | 规格 §3 表写 5/1–7/31；第 2 步计划（已合并）把开局日定在 5 月 2 日周一，理由是第 1 晚是周一、周报节奏不变 | 5 月 2 日起、7 月 31 日止，91 晚 | `chapters.list[0].from`。想用 5/1，把第 2 步的 `calendar.start` 一并改 |
| 6 | 第 4 章开放清单里的「司机办证」做不做？ | 现有的 `license` 卡（`rules/cards.rs`，`min_ch: 4`）从来没实现过，`card_offerable` 里直接 `false`（`command.rs`「第 4 章起才有 DS-43」）。规格没给办证的机制 | 不做。第 4 章开放：培训、保险（合同扩展）、客服、恶劣天气加价。办证记入规格 §11 待定 | 任务 18、规格 §3 第 4 章「本章开放」 |
| 7 | 「共享订单（新机制）」是新做还是用现有的？ | 规格 §3 第 2 章写「共享订单（新机制）」。代码里已经有：`alliance` 组的合纵结盟（`FormAlliance`），盟友接溢出单、分账、背叛。规格写的是「每单交系统 2 元」，现有是溢出单分账 20% | 复用现有结盟，不新造；解锁条件从「万象进城 + 用户 ≥ 2500」改成「第 2 章起」（任务 15）。计费保持现有分账 20%，不改成 2 元每单 | 任务 15、`alliance.min_users` 等门槛 |
| 8 | 平衡目标的区间由谁定？ | 规格 §11 说门槛、结转比例、倒闭天数「用机器人跑出来再定」。但「跑出来」得先有验收区间（倒闭率多少算合理、目标达成率多少算合理），这个区间是产品判断，不是机器人能算出来的 | 任务 22 先放一组建议区间（见 D13），你批准计划时顺便批准，或直接改那几个数 | `config/games/daijia.jsonc` 的 `chapters.targets`、任务 22–23 |

另有两处和规格不同的做法，不用你拍板，列在文末「与规格有出入的地方」。

## 本计划假设

- 1b、1c、第 2 步都已合并进 `main`。1b 之后配置在 `config/city.jsonc` 和 `config/games/daijia.jsonc`，服务端分成 `base/` 和 `games/daijia/`，表按 `game` 分；1c 之后前端在 `apps/web/src/games/daijia/`；第 2 步之后日历是真实日历，`SIM_VERSION = 59`，`daijia::calendar::{date_of, day_info, react}` 存在。每个里程碑各把 `SIM_VERSION` 加一：M1 → 60，M2 → 61，M3 → 62，M4 → 63（每个里程碑都会改变模拟结果，黄金用例各重录一次；最终上线版本是 63）。
- 我写本计划时做的代码调查，读的是第 2 步合并**之前**的 `main`（`252fbf9`）。下文凡是引用行号的地方都是那个版本，开工前用 `grep` 重新定位，不要照着行号改。凡是 1b 才有的名字（`GameServer`、`GameEngine`、`games::registry()`）只在任务 10 和 11 出现，那里会写明「以 main 上的实际名字为准」。
- cargo 命令都在 `server/` 下跑。服务端测试要 Postgres（`TEST_DATABASE_URL`，本机没有就开隧道 `ssh -N -L 5440:127.0.0.1:5440 m4`）。
- 每个里程碑一个分支一个 PR，从最新的 `main` 开，在独立 worktree 里做。

---

## 范围

| 做 | 不做（原因） |
|---|---|
| 五章的时间窗、目标评级、开放清单、旁白，日期驱动换章 | 多结局分支（规格 §10） |
| `State.date`、跳年的结转规则和时代事件、跳年页 | 跳年期间让玩家操作（规格 §10） |
| 连续负现金倒闭、章首快照、重来 | 自由经营的机制（规格里自由经营只有一句话；17 年起的价格行为规则作为城市事实，留给自由经营单独出规格） |
| 飞鸽、快马、万象按日期进场，抽成和补贴按纪年变化 | 对手公司的逐年演变（本地对手跳年时原样保留，见 D6） |
| 服务商合同 11 条里的 9 条（见 D8） | 「续约门槛」「保险按人包月以外的免责细则」（理由见 D8） |
| 全部叙事文案按刘韧体重写，进配置，加自检脚本 | 其他剧本（用户决定先把代驾做完上线） |
| 前端：时间轴、跳年页、头条栏、大事记、成长名号挪到看板，小游戏同步 | 公元年份显示（规格 §10） |
| `sim_balance` 改按章跑，调结转比例和倒闭天数 | |
| SIM_VERSION +1、黄金用例重录、旧存档重置工具 | 旧存档迁移（CLAUDE.md：不保留向后兼容） |

---

## 关键决定

### D1：`day` 和 `date` 分开

第 2 步里 `date_of(day) = start + day - 1`，不存字段。跳年之后这个公式不成立，所以：

- `State.day`（已有）：保留，意思是「这个存档一共打了几晚」，永远 +1，不因换章清零，也不因跳年改变。
- `State.date: u32`（新）：城市日期序号（第 2 步 D1 的 `n`），每晚收工 +1；跳年时直接设成下一章的开局日。星期、节日、天气、农历一律由 `city::day(st.date, st.map_seed)` 查。
- `daijia::calendar::date_of(day)` 删掉，所有调用换成 `st.date`。

对 `day` 各种相对计数的影响（我逐个 grep 过，共 139 处引用，见任务 2 的 Step 1 里的核对命令）：

| 用法 | 例子 | 处理 |
|---|---|---|
| 「几晚以后到期」 | `Receivable.due_day`、`Lawsuit.verdict_day`、`rescue_day`、`Case.day`、`complained_day`、`driver_events_day`、`next_entrant_day` | 不动。`day` 单调，到期计时照旧。跳年时应收和官司由 `jump::apply` 当场结清（D4），不会跨年悬着 |
| 随机数种子 | `day_rng(state.day)`、`state.day.wrapping_mul(…)` | 不动，`day` 单调保证种子不重复 |
| 新手期 | `economy.free_days`（免佣前 6 晚）、`rivals.protection_until_day`（前 4 晚）、`night.rs` 的 `n.st.day >= 4` | 不动。它们只在第 1 章生效，因为 `day` 过了就不会回头；章内重来时 `day` 回到章首快照的值，也一致 |
| 教学节奏 | `chapters.suggest_day`、`chapters.unlock_day`（全是 1） | `unlock_day` 删（早已没有作用）；`suggest_day` 改成每章的 `suggest_after`，按**本章已打晚数**（`st.stat.nights`）算，见任务 1 |
| 周边界 | `day % 7 == 1`、`day.is_multiple_of(7)` | 第 2 步已经改成 `day_info(st).weekday`，本计划里 `day_info` 改读 `st.date` |
| 展示 | 「第 N 晚」 | 界面改显示江城纪年日期（第 2 步的 `formatJiangchengDate`）。「第 N 晚」只留在 GM 和日志里 |
| 台词节奏 | `day%6`、`day%5==2`、`day%4==3` | 不动 |
| 里程碑/BUFF | `milestones`（按累计净赚） | 不动 |

### D2：章的推进由日期驱动，目标只评级

- `chapters.list[i]` 有 `from`、`to`（江城纪年的年月日）。进入某章时 `st.date = ordinal(from)`。每晚收工 `date += 1` 之后，若 `date > ordinal(to)`，设 `st.ch_done = true`（沿用现有字段名，意思从「目标达成」变成「时间窗走完」）。第 5 章之后没有下一章，进入自由经营：`ch = list.len()`，`to` 为空，永不结束。
- 目标（≤ 3 个）写成 `{metric, cmp, v}`，`metric` 就是复盘指标表（`rules::chapters::METRIC`）里的 key，在章末用整章累计的 `ChapterStat` 算一次。不再有 `ch_prog`、`streak`、`NightLast`、`goal_met`、`share_rank1_weeks` 的夺冠判定、`won`。
- `Command::ReviewAck` 之后：算 `prev_m`、领一次免费 BUFF（现有章节奖励保留）、`jump::apply`、清 `stat`、`ch += 1`、拍章首快照。

### D3：章首快照存在 `State` 里

`State.chapter_start: Option<Box<State>>`。新开局和每次 `ReviewAck` 之后各拍一次（拍的时候快照自己的 `chapter_start` 是 `None`，所以只嵌一层）。重来是命令 `RestartChapter`：把快照整个换回来，再把快照重新装进去。

为什么不放服务端单独的表或列：命令是纯函数（`apply_command(state, cmd)`），网页端的 wasm 和服务端要对同一份状态算出同样结果；放在服务端列里，命令就得读库，破坏确定性，离线 demo 模式也不能重来。代价是存档和 `runs.start_snapshot` 里的状态体积翻倍。任务 4 的 Step 5 量一次体积，超过 `300 KB` 就把快照里能重建的大块（`ledger.days`）裁掉。

### D4：跳年的结转规则

`jump::apply(st, from_ch, bankrupt) -> JumpReport`。顺序固定，全部确定性，不用随机数（同一个存档重来得到同一个跳年结果）：

1. **结清**：应收账款全部收回进现金；未结官司按和解处理（赔 `lawsuit.settle_share × claim`，记入跳年报告一行）；合同的未付款项（D8）按到期处理。
2. **固定开销**：`现金 −= 每晚固定开销 × 365 × 年数 × carry.overhead_share`。每晚固定开销 = 开着的运营手段的固定费 + 司管客服工资（现有 `ops.fixed`、`staff.*_wage`）。
3. **司机**：存活数 = `ceil(n × carry.driver_keep_per_year ^ 年数)`。留谁：按星级降序、累计单数降序、id 升序取前几个，熟练度（星级、单数）原样保留；押金随人走。
4. **用户**：`users = round(users × user_keep_per_year ^ 年数) + jumps[i].market_new_users`。后一项是「城市渗透率涨了，下一章行情补进来的新增用户」，写在每段跳年的配置里。
5. **商户签约、装备**：不动。
6. **口碑**：全局口碑和 9 个商圈的区域口碑各向 `carry.city_rating` 回归 `carry.rating_regress` 比例。
7. **已倒闭**（`bankrupt = true`）：现金归零（负债抹掉）；司机留 `carry.bankrupt_keep_drivers` 比例（同样按上面的排序）；用户留 `carry.bankrupt_keep_users` 比例；运营手段全关、装备清空、司管客服清空、合同全部终止；其余照 3–4 走。
8. **时代事件**：`jumps[i].events` 依次执行（疫情停摆若干周的固定开销、司机被抽调、结算款提不出、共享后台停服……）。种类固定为 `UsersMult`、`DriversMult`（同上排序）、`OverheadWeeks`、`CashDelta`、`AllyDissolve`，第 2 个里程碑再加 `ContractRule`。每个事件在报告里占一行。
9. **重置章内状态**：`stat`、`morning_q`、`receivables`、`lawsuits`、平台和合同的章内状态、`negative_days`、`ch_done` 清掉；`date = ordinal(next.from)`。
10. **白描**：`jumps[i].text` 里的 `{drivers_before}` `{drivers_after}` `{users_before}` `{users_after}` `{cash_before}` `{cash_after}` `{overhead_paid}` `{years}` `{event_N}` 用报告数字替换，结果存进 `JumpReport.text`。

**本地对手**（`st.rivals`）跳年时原样保留，不追赶几年的退出和新进。理由：对手的退出和进城现在按周、按随机数滚动（`step_rival_retirements`、`step_new_entrants`），跳年期间补算几百周既没有史料依据（总编年里没有本地小公司的逐年数字），又会让跳年结果依赖随机数。飞鸽、快马、万象是纪年事件，不是 `st.rivals` 里的公司（D6）。

### D5：倒闭

- 现金连续 `chapters.bankrupt_days` 晚为负（`State.negative_days` 计数，现金转正清零）→ `bankrupt = true`，本晚是最后一晚。删救济（待确认 #3）。
- 倒闭后只能发三种命令：`RestartChapter`（回章首快照，`day`、`date` 都回去）、`AcceptBankrupt`（把本章当作提前结束：`ch_done = true`，复盘卡照出，`ReviewAck` 时 `jump::apply(bankrupt = true)`）、全部重开（现有 `/api/reset`，服务端 `is_over` 仍然是 `bankrupt`，行为不变）。
- 自由经营里倒闭：只有重来和全部重开，没有「下一章」。

### D6：飞鸽、快马、万象不是 `st.rivals`

现有 `st.rivals` 是 3–4 家本地小公司（江北快跑、极速代驾……）加每周份额结算，它们保留。飞鸽、快马、万象是城市里的大平台，用两种数据表示：

- **市场台阶** `platform.market[]`：按日期生效的阶梯（`from` 日期、`name`、`walkin_mult` 对全城散客单量的倍率、`poach_p` 每晚挖走士气最低司机的概率）。飞鸽是常驻的：江城五年一月一日进城，散客倍率降一大截，持续挖人；江城八年起它把司机抽成从 15% 提到 20%（挖人概率相应降低）。台阶之间用日期取最近一个。
- **补贴波** `platform.waves[]`：有进场日、停补日的补贴窗口，沿用现有的 `PlatformPhase`（PreEntry / Subsidy / Ebb）状态机，但**删掉多轮**（`round_*`、`budget_mult`、`next_platform_round_day`、`platform_round`）：每个波只有一轮。快马波是江城六年 7 月 28 日进、10 月 1 日停补（飞鸽的全城免单回击是同一窗口里的事件日）；万象波在第 5 章。
- 现有的 `rival_ch`（第几章起「快马」抢单）和 `platform.entry_week`/`ebb_week`（第 8 周进城、第 12 周退潮）一并删掉，换成上面两张表的日期。抢单概率改成每个波自己的 `snatch_p`。

### D7：`aggregator` 运营手段换成合同

现有 `ops["aggregator"]`（「接入万象出行入口」）有六个钩子：`spawn.rs` 需求倍率、`night.rs` 每晚固定费 +20、`night.rs` 自有渠道占比 0.80、`night.rs` 转单层数 +1（官司更难打）、`driver.rs` 导流抽成、`command.rs` 开关。删掉这个运营手段，六个钩子改读「已签合同」：见任务 11。快马合同和万象合同是同一套引擎的两份数据。

### D8：服务商合同 11 条，做哪些、推迟哪些

对应规格 §3.2 的表。「做」指本计划实现，「推迟」给理由。

| # | 机制 | 做不做 | 落到哪里 | 理由 / 里程碑 |
|---|---|---|---|---|
| 1 | 签约成本：固定费分三笔、保证金，扣了要补 | 做 | `State.contracts[].tranches_paid`、`deposit`；命令 `SignContract`；夜末按 `setup_nights`、`open_nights` 扣第 2、3 笔；`CashCat::ContractFee` | M2 快马（量级小）、M3 万象（量级大）。同一套引擎，数据不同 |
| 2 | 分账先扣：附加费、司机分成、平台抽成、每单系统费，剩下 T+1 | 做 | 平台单的结算在 `driver.rs` 完单处按合同分账；服务商佣金记应收，`due_day = day + 1`（复用 `Receivable`）；`CashCat::PlatformPayout` | M2。只有第 3、5 章用 |
| 3 | 坏账账期：客人 30 天没付的单算坏账，归服务商 | 做 | 万象合同的 `bad_debt`：平台单应收按 `ar_nights` 到期，到期时按 `bad_debt_rate` 核销一部分；账期内的钱算应收不算现金（规格 §3.2 的「合作方信用风险」） | M3，只有第 5 章 |
| 4 | 月度考核卡：五类，目标提前一周下发，不达标降档，最高级安全事故清退 | 做 | `ContractState.month`（月内累计）、按日期的月份变化触发结算；档位影响佣金比例和导流量；`MorningCard::ContractScore` | M2（快马）；万象复用 |
| 5 | 规则单方改：「三日内不提异议视为接受」 | 做 | `contracts.defs[].rule_changes[]`：到日期推 `MorningCard::ContractNotice`；`notice_nights` 晚没答复，夜末自动接受 | M2。跳年里发生的那一次（江城八年三月）用 `ContractRule` 跳年事件直接生效 |
| 6 | 平台单方下线：提前 20 天通知，不算违约 | 做 | 万象合同的 `delist`：到日期推通知卡，`notice_days` 晚后合同终止；可花钱协商 | M3。只有第 5 章，固定日期，不随机 |
| 7 | 补贴账户：预充值，余额不够平台停发 | 做 | 万象合同的 `subsidy_account`：玩家可充值，平台补贴订单按余额扣；余额为 0 时导流量降到不补贴的水平；补贴多换服务费折扣 | M3 |
| 8 | 不得招揽：不能私自联系平台用户，引导司机装自家 App 算违约 | 做 | `contracts.solicit_ops`：已签合同时，开着这些运营手段每晚有 `solicit_detect_p` 概率被查，违约金 + 当月合规项不达标；累计 3 次清退。和「自有渠道占比」直接冲突 | M2 |
| 9 | 先行赔付再追偿 | 做 | 万象合同的 `advance_pay`：平台单上的事故和投诉赔付由平台先赔，下次分账按 `recoup_markup` 倍扣回；账上先看不到这笔，复盘卡的「平台拿走」里显示 | M3 |
| 10 | 保险：按单或按人包月二选一，同一司机出险 2 次不保，赔付率过高解约，免责 | 做（缩小） | 现有 `ins_per_order` 开关扩成两种计费；同一司机累计出险 2 次后该司机不承保；连续三个月赔付率 > 阈值保险方解约；免责项只做「私了不赔」一项 | M3，放在第 4 章。规格写「第 1 章起」，但第 1–3 章用现有的单一开关足够，机制扩展跟着第 4 章的安全事故一起做才有意义。「超时超距不赔」「30 分钟内报案」不做：现有事故没有时长和距离字段，加字段要动派单，收益只是文案 |
| 11 | 续约门槛：到期前日均单量过线才续，否则重谈涨价 | **推迟** | — | 合同期是 2 年，第 5 章窗口只有 5 个月，放不下；续约发生在自由经营里，而自由经营没有规格。留给自由经营的规格 |

**第 3 章（快马）需要**：1、2、4、5、8 五条。**第 5 章（万象）需要**：1（量级大）、3、4（复用）、6、7、9 六条。第 4 章需要 10。

### D9：叙事文案进配置，自检脚本

- 所有叙事文案放进 `config/games/daijia.jsonc`，分两类，靠 key 前缀区分：`narrator`（刘韧体白描：章首旁白、跳年白描、复盘卡文字、事件文字）和 `era`（时代的声音：头条、公告、邮件、发布会，用 `【】` 或「」框成引用）。
- 自检脚本 `scripts/narrative-lint.mjs`（任务 9）：对 `narrator` 字符串做 L1 禁用词扫描（情绪修饰词、程度副词、空洞连接词、感叹号、省略号），引号 `「」` `【】` 里面的内容不扫（那是时代的声音）；对所有叙事字符串做行业常识扫描（车是客人的、司机只开车、司机自己去自己回、收的是代驾费、公司没有车）；对所有字符串做真实品牌名和禁用称呼扫描。脚本进 `scripts/check.sh`。
- 改玩家可见文案的 PR 贴 `node scripts/copy-scan.mjs --diff origin/main` 输出（CLAUDE.md）。第 2 步已经让 `copy-scan` 扫配置文件里的字符串值，任务 9 先核对这一点。

### D10：存档和接口

- `SIM_VERSION` 在 M1 里 59 → 60（之后每个里程碑再加一，见「本计划假设」），黄金用例重录，配置哈希变化。服务端开局时的版本校验让旧页面拿到 426 刷新。
- 旧存档：一次性重置工具（待确认 #4，任务 10）。新字段**不写** `#[serde(default)]` 兜底，旧存档反序列化直接失败，防止悄悄用垃圾值继续玩；重置工具是唯一出路。
- 服务端 `/api/<game>/…` 路径不变。新命令（`AckJump`、`RestartChapter`、`AcceptBankrupt`、`SignContract`、`AnswerNotice`、`Terminate`）走现有 `cmd` 接口，在 `Command` 枚举里加，TS 类型靠 ts-rs 重新导出。`/api/<game>/config` 返回的 `game.config` 里多了 `chapters`、`platform.waves`、`contracts`，哈希自然变。
- 服务端 `ChapterCompleted` 事件（`events.rs`）：现在看 `ch` 变大就记，章节完成语义没变，不用改。排行榜的 `level`（`district/rank.rs` 读 `ch`）语义变成「第几章」，范围 0–5，不用改代码，名字叫「等级」的展示文案在任务 8 里改成章名。

### D11：成长名号挪到看板

名号（个体户、小车队、区级公司、连锁品牌、江城巨头）变成 `rules::title::title_of(st) -> &'static str`，按司机数和全城份额从配置 `title.tiers`（门槛）读，只在看板显示。`st.ch` 不再兼任名号。现有的每周降级判定 `check_weekly_demotion` 整个删掉。

### D12：不改的

- 夜里的模拟（派单、路况、事故、司机状态机）除了 D7 的六个钩子和 D6 的抢单概率，一行不动。
- 现金流守恒断言（`debug_assert_eq!(cash0 + flow.net(), cash)`）继续成立：新增的合同分账、跳年扣款都走 `record_night_cash`/`record_day_cash` 和新的 `CashCat`。
- 批量快进 `can_batch` 不变，加一条：时代事件当天（合同通知、固定日期事故、停补日）不让快进（任务 17 实现）。

### D13：平衡的验收区间（建议值，待确认 #8）

用于任务 22–23。三种机器人：`Default`（现有的新手策略，按章加难度）、`Careless`（白天什么都不做，只开夜）、`Contract`（`Default` + 第 3、5 章签合同）；各跑 500 个种子，另留 500 个种子（501–1000）做留出验证。

| 指标 | 区间 |
|---|---|
| `Default` 倒闭率（每章，按进入该章的存档算） | 第 1、2 章 ≤ 10%；第 3、4、5 章 ≤ 25% |
| `Careless` 倒闭率 | 第 1 章 ≥ 20%，到第 3 章累计 ≥ 60%（让「什么都不做」不是一条出路，规格 §4「倒闭是常态」） |
| 每个目标的达成率（`Default`） | 35%–70% |
| 签合同对比不签（`Contract` 对 `Default`，第 3 章末现金中位数之比） | 在 0.7–1.4 之间（两条路都不是明显的陷阱或白捡） |
| 章与章之间的结转 | `Default` 机器人进下一章时司机数 ≥ 上一章末的 55%，现金 ≥ 0 |
| 通关率（`Default` 打完第 5 章不倒闭） | 25%–60% |

---

## 文件结构

| 文件 | 动作 | 职责 |
|---|---|---|
| `config/games/daijia.jsonc` | 改 | `chapters`（重写）、`platform`（waves/market）、`contracts`（新）、`title`（新）、叙事文案；删 `rivals.rival_ch`、`economy.rescue_*` |
| `server/crates/daijia/src/config/{groups,mod,tables}.rs` | 改 | 新配置结构、校验 |
| `server/crates/daijia/src/rules/chapters.rs` | 重写 | 章定义改读配置；`review`（目标评级）；指标 |
| `server/crates/daijia/src/rules/jump.rs` | 新建 | 跳年 `apply`、`JumpReport` |
| `server/crates/daijia/src/rules/title.rs` | 新建 | 成长名号 |
| `server/crates/daijia/src/rules/contract.rs` | 新建 | 合同引擎：签约、分账、考核、通知、清退 |
| `server/crates/daijia/src/rules/platform.rs` | 改 | 单轮补贴波、市场台阶；删多轮、降级、收购 |
| `server/crates/daijia/src/types.rs` | 改 | `State` 新字段、`ContractState`、`JumpReport`、`MorningCard` 新变体 |
| `server/crates/daijia/src/command.rs` | 改 | 新命令；`ReviewAck` 重写；删 `ToggleOp("aggregator")` 路径 |
| `server/crates/daijia/src/night.rs`、`night/spawn.rs`、`night/driver.rs` | 改 | 收工推进日期和章末判定、连续负现金、合同钩子、抢单概率 |
| `server/crates/daijia/src/calendar.rs`（第 2 步新建） | 改 | `date_of` 删，`day_info` 读 `st.date` |
| `server/crates/daijia/src/json.rs`、`wasm.rs`、`stepper.rs` | 改 | `tables_json` 的 chapters 改读配置；快照里带日期和章名；新导出 |
| `server/crates/daijia/src/bin/sim_balance.rs` | 重写 | 按章跑（任务 22） |
| `server/crates/daijia/tests/{history,jump,bankrupt,contract,wave}.rs` | 新建 | 各机制测试 |
| `server/crates/daijia/tests/{buyout,ledger,platform,rivals,golden}.rs` 等 | 改/删 | 跟着删改 |
| `server/crates/server/src/bin/reset_daijia_saves.rs` | 新建 | 旧存档一次性重置 |
| `apps/web/src/games/daijia/core/day/{flow,morningView,tables,unlock}.ts` | 改 | 新屏（跳年、倒闭）、章名、开放清单读配置 |
| `apps/web/src/games/daijia/{day/board.ts,hud/preNightHud.ts,main.ts}` | 改 | 时间轴、名号上看板、命令派发 |
| `apps/web/src/games/daijia/{core/day/contractView.ts,screens/contract.ts,screens/jump.ts,screens/chronicle.ts,hud/headlineBar.ts}` | 新建 | 合同页、跳年页、大事记页、头条栏 |
| `apps/minigame/src/games/daijia/sessionLoop.ts`（1c 后的位置，以 main 为准） | 改 | 新屏的命令派发 |
| `scripts/narrative-lint.mjs` | 新建 | 文案自检 |
| `scripts/check.sh`、`config/README.md`、`CLAUDE.md`、规格 §8 §9 | 改 | 接入检查、文档 |

---

### Task 0：开分支、前置核对、录基线

**Files:** 无代码改动。

- [ ] **Step 1：确认前置已合并**

```bash
cd /Users/liyuqing/sproot/daijia-sim && git fetch origin
git log origin/main --oneline | head -20
ls config/city.jsonc config/games/daijia.jsonc apps/web/src/games/daijia server/crates/server/src/games/daijia
grep -n 'SIM_VERSION: u32' server/crates/daijia/src/lib.rs        # 59
grep -n 'pub fn date_of\|pub fn day_info\|pub fn react' server/crates/daijia/src/calendar.rs
```

四条命令全有输出才继续。缺哪个就停下来问负责人，不要自己补前置。

- [ ] **Step 2：开 worktree，录基线**

```bash
git worktree add ../daijia-sim-history -b o2o/history-m1 origin/main
cd ../daijia-sim-history && (cd apps/web && npm ci --no-audit --no-fund)
mkdir -p /tmp/history-baseline && cd server
cargo run --release -p daijia --bin sim_balance > /tmp/history-baseline/sim_balance.txt 2>&1; echo exit=$?
cp crates/daijia/tests/golden/cases.json /tmp/history-baseline/cases.json
cd .. && scripts/check.sh 2>&1 | tail -3
```

Expected: `check.sh: all steps passed`。基线不绿就先报告，不开工。

- [ ] **Step 3：重新定位本计划引用的位置**

```bash
cd server/crates/daijia/src
grep -n 'CHAPTERS\|FREE_PLAY\|goal_met\|ch_prog\|ch_done\|ch_seen\|\.won\b' -r . --include='*.rs' | grep -v '^./rules/chapters.rs' | wc -l
grep -n 'rival_ch\|entry_week\|ebb_week\|rescue_cash\|rescue_cd_days\|check_weekly_demotion\|buyout_ending' -r . ../../../../config --include='*.rs' --include='*.jsonc' | wc -l
grep -n '"aggregator"' -r . --include='*.rs' | wc -l
```

把三个数字记在 PR 描述里，收尾时对照（任务 24 Step 2 要求归零）。

---

## 里程碑 M1：历史线骨架（五章可以从头打到自由经营）

M1 合并后，玩家能完整打完五章：时间窗走完换章、章末复盘、跳年页、倒闭重来、名号在看板。平台和合同的内容还是旧机制按日期进场，对手和服务商的细节在 M2、M3。**M1 合并后的主线是完整的，只是后三章的机制深度不够**；是否发布由负责人定（任务 24 的清单）。

### Task 1：`chapters` 配置结构

**Files:** 改 `config/games/daijia.jsonc`、`server/crates/daijia/src/config/groups.rs`（`Chapters`、`StageGoal` 重写，`validate` 的 :1304 附近）、`config/mod.rs`；新建 `server/crates/daijia/tests/history.rs`。

- [ ] **Step 1：先写失败的测试**

```rust
// server/crates/daijia/tests/history.rs
use daijia::config::cfg;

#[test]
fn five_chapters_windows_are_contiguous_in_order_and_inside_calendar() {
    let c = &cfg().chapters;
    assert_eq!(c.list.len(), 5);
    let mut prev_to = 0u32;
    for (i, ch) in c.list.iter().enumerate() {
        let from = city::calendar::ordinal(ch.from.y, ch.from.m, ch.from.d)
            .unwrap_or_else(|| panic!("第 {} 章 from 不是合法日期", i + 1));
        let to = city::calendar::ordinal(ch.to.y, ch.to.m, ch.to.d)
            .unwrap_or_else(|| panic!("第 {} 章 to 不是合法日期", i + 1));
        assert!(from <= to, "第 {} 章 from 晚于 to", i + 1);
        assert!(from > prev_to, "第 {} 章必须晚于上一章结束", i + 1);
        prev_to = to;
        assert!(ch.goals.len() <= 3 && !ch.goals.is_empty());
        for g in &ch.goals {
            assert!(daijia::rules::chapters::METRIC.iter().any(|(k, _)| *k == g.metric), "{}", g.metric);
        }
    }
}

#[test]
fn chapter_one_starts_on_the_game_start_date() {
    let st = daijia::types::new_state();
    let ch1 = &cfg().chapters.list[0];
    assert_eq!(st.date, city::calendar::ordinal(ch1.from.y, ch1.from.m, ch1.from.d).unwrap());
}

#[test]
fn every_op_and_up_is_opened_by_exactly_one_chapter_or_none() {
    for (k, _) in daijia::rules::ops::OPS.iter() {
        let n = cfg().chapters.list.iter().filter(|c| c.ops.iter().any(|o| o == k)).count();
        assert!(n <= 1, "{k} 被 {n} 个章同时开放");
    }
}

#[test]
fn window_nights_match_the_spec_table() {
    let nights: Vec<u32> = cfg().chapters.list.iter().map(|c| {
        city::calendar::ordinal(c.to.y, c.to.m, c.to.d).unwrap()
            - city::calendar::ordinal(c.from.y, c.from.m, c.from.d).unwrap() + 1
    }).collect();
    assert_eq!(nights, vec![91, 106, 124, 153, 153]);
}
```

Run: `cargo test -p daijia --test history` → FAIL（`list` 字段不存在）。

- [ ] **Step 2：配置结构**

```rust
// server/crates/daijia/src/config/groups.rs（替换 StageGoal 和 Chapters）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Ymd { pub y: u32, pub m: u8, pub d: u8 }

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Cmp { Lt, Gt }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Goal {
    /// 复盘指标 key（rules::chapters::METRIC 里的）。
    pub metric: String,
    pub cmp: Cmp,
    pub v: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ChapterDef {
    pub key: String,
    /// 章名（复盘卡、时间轴、章首卡标题）。
    pub n: String,
    pub from: Ymd,
    pub to: Ymd,
    pub goals: Vec<Goal>,
    /// 复盘卡上展示的指标（goals 的 metric 必须在里面）。
    pub keys: Vec<String>,
    /// 本章新开放的运营手段、装备（累计：之前章开放的继续开）。
    pub ops: Vec<String>,
    pub ups: Vec<String>,
    /// 本章第几晚起，晨间卡才开始推荐本章新开放的运营手段（教学节奏，取代 suggest_day）。
    pub suggest_after: u32,
    /// 章首旁白（narrator）。
    pub intro: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Chapters {
    pub list: Vec<ChapterDef>,
    /// 第 5 章之后的自由经营：章名和开场白。
    pub free_n: String,
    pub free_intro: String,
    /// 现金连续几晚为负就倒闭。
    pub bankrupt_days: u32,
    /// 前几个里程碑的累计净赚门槛（BUFF），之后每次 ×2.5。
    pub milestones: Vec<i64>,
    pub carry: Carry,
    /// list.len() 段跳年（第 i 章 → 第 i+1 章；最后一段是第 5 章 → 自由经营）。
    pub jumps: Vec<JumpDef>,
    /// 平衡探针的验收区间（sim_balance 读，玩法不读）。
    pub targets: Targets,
}
```

`Carry`、`JumpDef`、`Targets` 在任务 5、22 里补全，这里先让它们存在：

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Carry {
    pub overhead_share: f64,
    pub driver_keep_per_year: f64,
    pub user_keep_per_year: f64,
    pub rating_regress: f64,
    pub city_rating: f64,
    pub bankrupt_keep_drivers: f64,
    pub bankrupt_keep_users: f64,
}
```

校验（`validate`）：`list.len() == 5`；每章 `goals` 1–3 个，`metric` 在 `METRIC` 里且在本章 `keys` 里；`ops`、`ups` 的 key 在 `OPS`、`UPS` 里；`jumps.len() == list.len()`；`bankrupt_days >= 1`；`carry` 各比例在 (0, 1]；日期合法（用 `city::calendar::ordinal`）且各章严格递增。

- [ ] **Step 3：写配置（初值）**

```jsonc
"chapters": {
  // 每章的窗口是江城纪年里的真实日历日期。窗口走完就换章，不管目标达没达成。
  // goals：章末评级用，用整章累计的复盘指标比较；初值，任务 23 按机器人结果校准。
  "list": [
    { "key": "phone", "n": "电话代驾",
      "from": {"y": 2, "m": 5, "d": 2}, "to": {"y": 2, "m": 7, "d": 31},
      "goals": [ {"metric": "lostRate", "cmp": "lt", "v": 0.25}, {"metric": "pickup", "cmp": "lt", "v": 22.0} ],
      "keys": ["lostRate", "pickup"],
      "ops": ["coupon", "ground", "referral"], "ups": ["dashcam"], "suggest_after": 0,
      "intro": "（任务 9 填）" },
    { "key": "app", "n": "手机叫代驾",
      "from": {"y": 5, "m": 4, "d": 1}, "to": {"y": 5, "m": 7, "d": 15},
      "goals": [ {"metric": "idleRide", "cmp": "lt", "v": 0.6}, {"metric": "cac", "cmp": "lt", "v": 60.0}, {"metric": "poached", "cmp": "lt", "v": 5.0} ],
      "keys": ["cac", "idleRide", "poached"],
      "ops": ["partner_food", "partner_night"], "ups": ["heat", "station", "manager"], "suggest_after": 5,
      "intro": "（任务 9 填）" },
    { "key": "provider", "n": "服务商",
      "from": {"y": 6, "m": 7, "d": 15}, "to": {"y": 6, "m": 11, "d": 15},
      "goals": [ {"metric": "marginPerOrder", "cmp": "gt", "v": 0.0}, {"metric": "cashRunway", "cmp": "gt", "v": 7.0}, {"metric": "ownShare", "cmp": "gt", "v": 0.35} ],
      "keys": ["marginPerOrder", "cashRunway", "ownShare"],
      "ops": ["enterprise"], "ups": [], "suggest_after": 5,
      "intro": "（任务 9 填）" },
    { "key": "safety", "n": "居间",
      "from": {"y": 9, "m": 8, "d": 1}, "to": {"y": 9, "m": 12, "d": 31},
      "goals": [ {"metric": "rating", "cmp": "gt", "v": 4.2}, {"metric": "accidentPaid", "cmp": "lt", "v": 20000.0} ],
      "keys": ["rating", "accidentPaid", "paperMentions"],
      "ops": ["surge"], "ups": [], "suggest_after": 5,
      "intro": "（任务 9 填）" },
    { "key": "nine", "n": "九块九",
      "from": {"y": 15, "m": 4, "d": 1}, "to": {"y": 15, "m": 8, "d": 31},
      "goals": [ {"metric": "ownShare", "cmp": "gt", "v": 0.4}, {"metric": "driverPay", "cmp": "gt", "v": 150.0}, {"metric": "quitRate", "cmp": "lt", "v": 0.08} ],
      "keys": ["ownShare", "driverPay", "quitRate"],
      "ops": ["member", "recall", "rush", "peak", "shuttle"], "ups": [], "suggest_after": 5,
      "intro": "（任务 9 填）" }
  ],
  "free_n": "自由经营", "free_intro": "（任务 9 填）",
  "bankrupt_days": 3,
  "milestones": [3500, 18000, 48000, 100000],
  "carry": { "overhead_share": 0.10, "driver_keep_per_year": 0.80, "user_keep_per_year": 0.85,
             "rating_regress": 0.5, "city_rating": 4.2,
             "bankrupt_keep_drivers": 0.25, "bankrupt_keep_users": 0.15 },
  "jumps": [],
  "targets": {}
}
```

> 上面 `intro` 和 `jumps`、`targets` 里的「（任务 9 填）」是**本任务的过渡写法**，任务 1 提交时校验放宽到允许空 `intro`；任务 5 补 `jumps`，任务 9 补全部文案，任务 22 补 `targets`。这三个任务完成后，校验收紧为：`intro` 非空、`jumps.len() == 5`、`targets` 齐全。收紧的校验代码写在对应任务里。

初值依据：1、2 章的目标沿用现有第 1、2 阶段的丢单率 25%、接驾 22 分钟；`idleRide` 0.6 取自 `retention` 配置注释里「平衡机器人下空驶率中位约 0.5–0.6」；其余是占位初值，由任务 23 的第一轮机器人结果替换，不拍脑袋。`bankrupt_days` 3 同理。`ops`/`ups` 的分配按本计划待确认 #6 的结果：第 3 章只开 `enterprise`（规格写「签不签快马合同、跟进补贴、广告、企业月结」，前三项是命令或合同，不是运营手段 key）；第 4 章只开 `surge`；第 5 章开 `member`、`recall`、`rush`、`peak`、`shuttle`（`aggregator` 被合同取代，见 D7）。

- [ ] **Step 4：`rules/chapters.rs` 改读配置**

删掉 `CHAPTERS`、`FREE_PLAY`、`Chapter`、`FreePlayDef`、`NightLast`、`goal_met`、`stage_five_needs_four_streak_weeks` 测试；`unlock_chapter`、`op_open_at_ch`、`up_open_at_ch`、`unlock_day`、`day_of_chapter`、`suggest_day` 改写：

```rust
/// 某个运营手段 / 装备从第几章开放（1 基；不在任何章里的返回 list.len()+1，即永远不开）。
pub fn unlock_chapter(kind: &str, key: &str) -> u32 {
    let list = &cfg().chapters.list;
    list.iter()
        .position(|c| match kind {
            "ops" => c.ops.iter().any(|o| o == key),
            "ups" => c.ups.iter().any(|o| o == key),
            _ => false,
        })
        .map_or(list.len() as u32 + 1, |i| i as u32 + 1)
}

/// ch 是 0 基（st.ch）；自由经营时 ch == list.len()，全部开放。
pub fn op_open_at_ch(ch: u32, key: &str) -> bool {
    ch as usize >= cfg().chapters.list.len() || ch + 1 >= unlock_chapter("ops", key)
}
pub fn up_open_at_ch(ch: u32, key: &str) -> bool {
    ch as usize >= cfg().chapters.list.len() || ch + 1 >= unlock_chapter("ups", key)
}

/// 晨间卡是否该推荐这个运营手段：开放它的那一章已经打了 suggest_after 晚；更早的章开放的，直接推荐。
pub fn suggest_ready(st: &State, op: &str) -> bool {
    let uc = unlock_chapter("ops", op) as usize;
    let cur = st.ch as usize + 1;
    if uc < cur { return true; }
    let after = cfg().chapters.list.get(uc - 1).map_or(0, |c| c.suggest_after);
    st.stat.nights >= after
}
```

`command.rs` 的 `card_offerable` 里 `state.day >= chapters::suggest_day(op)` 改成 `chapters::suggest_ready(state, op)`；`Some("media") => state.day >= cfg().chapters.suggest_day[2]` 改成 `state.ch >= 2`（`media` 卡的 `min_ch` 是 2，沿用「第 3 章起」的意思）。删 `op_open`、`up_open`（按 `day` 的旧接口，没有调用者了，用 `grep` 确认）。

- [ ] **Step 5：跑测试，提交**

```bash
cd server && cargo test -p daijia --test history -- five_chapters window_nights every_op
git add -A && git commit -m "历史线 T1：chapters 配置结构（五章时间窗、目标、开放清单）"
```

Expected: `five_chapters…`、`window_nights…`、`every_op…` PASS；`chapter_one_starts…` 要等任务 2 才过，先 `#[ignore]` 并在任务 2 摘掉。其余测试（`chapters_unlock_progressively` 等）按新配置改：`unlock_chapter("ops","member") == 5`、`unlock_chapter("ops","aggregator") == 6`（不在任何章里），`unlock_chapter("ops","enterprise") == 3`。

---

### Task 2：`State.date`、日期推进、章末判定

**Files:** 改 `types.rs`（`State`、`new_state`）、`night.rs`（收工结算 `n.st.day += 1` 附近）、`calendar.rs`（第 2 步）、`command.rs`、`json.rs`；测试 `tests/history.rs`、第 2 步的 `tests/calendar.rs`。

- [ ] **Step 1：核对 `day` 的相对用法（对照 D1 的表）**

```bash
cd server/crates/daijia/src
grep -n 'date_of' -r . --include='*.rs'          # 第 2 步新增的调用点，全部要换成 st.date
grep -n 'due_day\|verdict_day\|rescue_day\|next_entrant_day\|complained_day' -r . --include='*.rs' | wc -l
```

D1 表里的类别逐个确认没有新的用法被漏掉；发现表外的用法，写进 PR 描述，不要沉默处理。

- [ ] **Step 2：先写失败的测试**

```rust
// tests/history.rs 追加
use daijia::types::new_state;

#[test]
fn night_advances_day_and_date_together() {
    let st = new_state();
    let (d0, n0) = (st.day, st.date);
    let r = daijia::night::run_night(&st, &Default::default(), 1, &[]);
    assert_eq!(r.state.day, d0 + 1);
    assert_eq!(r.state.date, n0 + 1);
}

#[test]
fn chapter_ends_after_the_last_night_of_the_window() {
    let mut st = new_state();
    let to = daijia::rules::chapters::window_end(0);
    st.date = to; // 窗口最后一晚
    let r = daijia::night::run_night(&st, &Default::default(), 1, &[]);
    assert!(r.state.ch_done, "最后一晚收工后应该等复盘");
    assert_eq!(r.state.date, to + 1);
    assert!(!daijia::night::run_night(&new_state(), &Default::default(), 1, &[]).state.ch_done);
}
```

- [ ] **Step 3：实现**

`types.rs`：

```rust
pub struct State {
    pub day: u32,
    /// 城市日期序号（city::calendar 的 n）。每晚收工 +1，跳年时直接设成下一章开局日。
    pub date: u32,
    ...
}
```

没有 `#[serde(default)]`（D10）。`new_state()` 里 `date: chapter_start_date(0)`，在 `rules/chapters.rs` 加：

```rust
pub fn window_start(ch: usize) -> u32 {
    let f = &cfg().chapters.list[ch].from;
    city::calendar::ordinal(f.y, f.m, f.d).expect("validate 保证日期合法")
}
pub fn window_end(ch: usize) -> u32 {
    let t = &cfg().chapters.list[ch].to;
    city::calendar::ordinal(t.y, t.m, t.d).expect("validate 保证日期合法")
}
```

`night.rs` 收工结算，`n.st.day += 1;` 那一行之后：

```rust
n.st.day += 1;
n.st.date += 1;
if (n.st.ch as usize) < cfg().chapters.list.len()
    && n.st.date > crate::rules::chapters::window_end(n.st.ch as usize)
{
    n.st.ch_done = true; // 时间窗走完，等早上的复盘卡
}
```

删掉旧的目标判定整块（`if (n.st.ch as usize) < CHAPTERS.len() && !n.st.ch_done { … goal_met … }`，约 `night.rs:1995–2020`）和 `NightLast` 的组装。`daijia::calendar::day_info(st, day)` 签名改成 `day_info(st: &State) -> DayInfo`，内部 `city::calendar::day(st.date, st.map_seed)`；预报（明天）用 `city::calendar::day(st.date + 1, st.map_seed)`。第 2 步里按 `day` 查的所有调用点同步换掉。

- [ ] **Step 4：跑测试，摘掉任务 1 的 `#[ignore]`，提交**

```bash
cd server && cargo test -p daijia
git commit -am "历史线 T2：State.date，收工推进日期，时间窗走完等复盘"
```

此时黄金用例会变（`date` 进了状态），**不重录**，留到任务 10 统一重录；本任务期间用 `cargo test -p daijia --lib --tests -- --skip golden`。

---

### Task 3：目标评级、复盘、成长名号；删夺冠和降级

**Files:** 改 `rules/chapters.rs`（`review`、新指标）、`types.rs`（`ChapterStat` 新字段、删 `won`、`ch_prog`、`share_rank1_weeks`）、`command.rs`（`ReviewAck`）、`rules/platform.rs`（删 `check_weekly_demotion`，Step 4 删收购）、`rules/rivals.rs`（删 rank1 周计数）；新建 `rules/title.rs`。

- [ ] **Step 1：先写失败的测试**

```rust
// tests/history.rs 追加
use daijia::rules::chapters::{review, GoalResult};

#[test]
fn review_marks_each_goal_met_or_not_and_never_blocks() {
    let mut st = new_state();
    st.stat.nights = 91;
    st.stat.orders = 1000;
    st.stat.lost = 100;          // 丢单率 10% < 25%
    st.stat.wait_sum = 25.0 * 500.0; st.stat.wait_n = 500; // 接驾 25 分钟，不达标
    let r = review(&st);
    assert_eq!(r.goals.len(), 2);
    assert_eq!(r.goals[0], GoalResult { metric: "lostRate".into(), value: 0.10, met: true });
    assert!(!r.goals[1].met);
}

#[test]
fn paper_mentions_start_at_zero_and_count_only_configured_events() {
    let st = new_state();
    assert_eq!(daijia::rules::chapters::chapter_metrics(&st.stat)["paperMentions"], 0.0);
}

#[test]
fn title_follows_company_size_not_chapter() {
    let mut st = new_state();
    assert_eq!(daijia::rules::title::title_of(&st), "个体户");
    st.ch = 4; // 章不决定名号
    assert_eq!(daijia::rules::title::title_of(&st), "个体户");
}
```

- [ ] **Step 2：`review` 和新指标**

```rust
// rules/chapters.rs
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct GoalResult { pub metric: String, pub value: f64, pub met: bool }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Review { pub ch: u32, pub nights: u32, pub goals: Vec<GoalResult>, pub metrics: BTreeMap<String, f64> }

/// 章末复盘：每个目标是否达成（整章累计的指标 vs 配置的门槛）。只评级，不挡路。
pub fn review(st: &State) -> Review {
    let metrics = chapter_metrics_for_state(st);
    let def = &cfg().chapters.list[st.ch as usize];
    let goals = def.goals.iter().map(|g| {
        let value = metrics.get(&g.metric).copied().unwrap_or(0.0);
        let met = match g.cmp { Cmp::Lt => value < g.v, Cmp::Gt => value > g.v };
        GoalResult { metric: g.metric.clone(), value, met }
    }).collect();
    Review { ch: st.ch, nights: st.stat.nights, goals, metrics }
}
```

`ChapterStat` 加三个计数：`poached: u32`（被平台挖走的司机，`platform.rs` 挖人成功处 +1）、`accident_paid: i64`（`CashCat::Accident` 的公司自掏部分，`night.rs` 事故结算处累计）、`paper_mentions: u32`（配置 `chapters.mention_events` 里列的事件发生时 +1：初值只有 `lawsuit_lost`，即官司判输被报道，这是设定值，不是史料）。`chapter_metrics` 加三个 key：`poached`、`accidentPaid`、`paperMentions`，`METRIC` 表加三条说明（一句话讲清这个指标是什么，白描）：

```rust
("poached", MetricDef { n: "被挖走的司机", d: "这一章里被大平台挖走的司机人数。" }),
("accidentPaid", MetricDef { n: "事故赔付", d: "这一章里公司自己掏的事故赔款，保险先赔的部分不算。" }),
("paperMentions", MetricDef { n: "晚报提到次数", d: "这一章里江城晚报提到夜鹰代驾的次数。" }),
```

`METRIC` 数组长度 15 → 18，同步改常量和 `tables_json`。

- [ ] **Step 3：名号**

```rust
// rules/title.rs
use crate::{config::cfg, types::State};

pub fn title_of(st: &State) -> &'static str {
    let t = &cfg().title.tiers;
    let share = st.player_share;
    let drivers = st.drivers.len() as u32;
    t.iter().rev()
        .find(|x| drivers >= x.min_drivers && share >= x.min_share)
        .map_or(t[0].n.as_str(), |x| x.n.as_str())
}
```

（`tiers` 的 `n` 是 `String`，返回类型相应改成 `&'static str` 对应的 `cfg()` 生命周期，同 `suggest_day` 的写法。）配置：

```jsonc
"title": { "tiers": [
  { "n": "个体户",   "min_drivers": 0,  "min_share": 0.0 },
  { "n": "小车队",   "min_drivers": 8,  "min_share": 0.15 },
  { "n": "区级公司", "min_drivers": 20, "min_share": 0.22 },
  { "n": "连锁品牌", "min_drivers": 40, "min_share": 0.28 },
  { "n": "江城巨头", "min_drivers": 80, "min_share": 0.35 }
] }
```

名号门槛是展示用的设定值（现有的 0.22/0.25/0.28 份额取自旧阶段目标，人数是按现有招人节奏取的整数），不影响玩法，任务 23 不调它。

- [ ] **Step 4：删夺冠、降级、收购（待确认 #2 的默认）**

- 删 `State.won`、`ch_prog`、`share_rank1_weeks`、`demote_low_share_weeks`；删 `rivals::is_player_rank1` 及其周计数调用（`night.rs` 周结算里的 `share_rank1_weeks` 更新）；删 `platform::check_weekly_demotion` 及其周结算调用。
- 删收购：`types.rs` 的 `buyout_ending`、`buyout_offered_round`、`buyout_rejected_spite`、`BuyoutEnding`、`MorningCard::PlatformBuyout`；`platform.rs` 的 `maybe_trigger_buyout_offer`、`calc_company_valuation` 及 `buyout_*` 配置项；`command.rs` 的 `PlatformBuyout` 分支；`CashCat::Buyout`；`tests/buyout.rs` 整个删；`stepper.rs:35`、`command.rs:224`、`night.rs:2632` 里的 `|| state.buyout_ending.is_some()` 去掉；服务端 `engine.rs::is_bankrupt`（1b 后在 `games/daijia`）的 `|| st.buyout_ending.is_some()` 去掉。
- 这一步单独一个提交，方便你否决时 `git revert`。

```bash
git grep -n 'buyout\|Buyout\|demot\|rank1\|\.won\b' -- server apps config ':!docs'    # 应只剩历史文档里的
```

- [ ] **Step 5：`ReviewAck` 暂时只推进章（跳年在任务 5 接上）**

```rust
Command::ReviewAck => {
    if !state.ch_done { return Err(CmdError::NoChapterDone); }
    state.prev_m = Some(chapter_metrics_for_state(state));
    state.ch_done = false;
    state.ch += 1;
    state.stat = Default::default();
    let mut rng = day_rng(state.day);
    roll_buff_offer(state, &mut rng, true);
    Ok(())
}
```

- [ ] **Step 6：跑测试，提交**

```bash
cd server && cargo test -p daijia -- --skip golden
git commit -am "历史线 T3：章末目标评级；成长名号；删夺冠、降级、收购"
```

---

### Task 4：连续负现金倒闭、章首快照、重来

**Files:** 改 `types.rs`（`negative_days`、`chapter_start`）、`night.rs`（:2362–2380 救济段重写）、`command.rs`（`RestartChapter`、`AcceptBankrupt`、倒闭时放行的命令）、`ledger.rs`（删 `CashCat::Rescue`）、`config/groups.rs`（`economy.rescue_*` 删）；新建 `tests/bankrupt.rs`。

- [ ] **Step 1：先写失败的测试**

```rust
// server/crates/daijia/tests/bankrupt.rs
use daijia::command::{apply_command, Command};
use daijia::config::cfg;
use daijia::night::run_night;
use daijia::types::*;

fn broke() -> State {
    let mut st = new_state();
    st.cash = -50_000; // 一晚救不回来
    st
}

#[test]
fn bankrupt_after_n_consecutive_negative_nights_not_before() {
    let n = cfg().chapters.bankrupt_days;
    let mut st = broke();
    for i in 1..=n {
        let r = run_night(&st, &Default::default(), i, &[]);
        st = r.state;
        assert_eq!(st.negative_days, i);
        assert_eq!(st.bankrupt, i == n, "第 {i} 晚");
    }
}

#[test]
fn positive_cash_resets_the_counter() {
    let mut st = broke();
    st.negative_days = 2;
    st.cash = 100_000;
    let r = run_night(&st, &Default::default(), 1, &[]);
    assert_eq!(r.state.negative_days, 0);
}

#[test]
fn restart_chapter_restores_the_snapshot_and_keeps_it() {
    let mut st = new_state();
    let first = st.clone();
    st = run_night(&st, &Default::default(), 1, &[]).state;
    st.bankrupt = true;
    apply_command(&mut st, &Command::RestartChapter).unwrap();
    assert!(!st.bankrupt);
    assert_eq!((st.day, st.date, st.cash), (first.day, first.date, first.cash));
    assert!(st.chapter_start.is_some(), "快照要重新装回去，才能再重来");
    // 快照不嵌套
    assert!(st.chapter_start.as_ref().unwrap().chapter_start.is_none());
}

#[test]
fn restart_is_refused_when_not_bankrupt() {
    let mut st = new_state();
    assert_eq!(apply_command(&mut st, &Command::RestartChapter), Err(CmdError::NotBankrupt));
}

#[test]
fn accept_bankrupt_ends_the_chapter_early() {
    let mut st = new_state();
    st.bankrupt = true;
    apply_command(&mut st, &Command::AcceptBankrupt).unwrap();
    assert!(st.ch_done);
    assert!(st.bankrupt, "复盘卡要知道是倒闭收场，ReviewAck 时按倒闭结转");
}

#[test]
fn only_restart_accept_and_acks_work_while_bankrupt() {
    let mut st = new_state();
    st.bankrupt = true;
    assert_eq!(apply_command(&mut st, &Command::Ads), Err(CmdError::Bankrupt));
}
```

- [ ] **Step 2：实现**

`types.rs`：

```rust
pub struct State {
    ...
    /// 现金连续为负的晚数。
    pub negative_days: u32,
    /// 本章第一天的存档（重来用）。快照自己的 chapter_start 恒为 None。
    pub chapter_start: Option<Box<State>>,
}

impl State {
    /// 拍章首快照。
    pub fn snapshot_chapter_start(&mut self) {
        let mut snap = self.clone();
        snap.chapter_start = None;
        self.chapter_start = Some(Box::new(snap));
    }
}
```

`new_state()` 末尾调 `st.snapshot_chapter_start()`。

`night.rs`，替换原来的 `if n.st.cash < 0 { … rescue … }` 整段：

```rust
let mut end = NightEnd::Normal;
if n.st.cash < 0 {
    n.st.negative_days += 1;
    if n.st.negative_days >= cfg().chapters.bankrupt_days {
        n.st.bankrupt = true;
        end = NightEnd::Bankrupt;
    }
} else {
    n.st.negative_days = 0;
}
```

删 `NightEnd::Rescue`、`CashCat::Rescue`、`economy.rescue_cash`、`rescue_cd_days`、`State.rescue_day`、`night.rs` 里与救济有关的 `debug_assert` 分支（`net_before_rescue` 简化为 `net`），`sim_balance` 里的 `NightEnd::Rescue` 匹配（任务 22 重写整个 bin，先让它编译过：把 `Rescue | Bankrupt` 改成 `Bankrupt`）。

`command.rs`：

```rust
Command::RestartChapter => {
    if !state.bankrupt { return Err(CmdError::NotBankrupt); }
    let snap = state.chapter_start.as_deref().cloned().ok_or(CmdError::NotBankrupt)?;
    *state = snap;
    state.snapshot_chapter_start();
    Ok(())
}
Command::AcceptBankrupt => {
    if !state.bankrupt { return Err(CmdError::NotBankrupt); }
    state.ch_done = true;
    Ok(())
}
```

`CmdError` 加 `NotBankrupt`（snake_case 名 `not_bankrupt`，服务端原样返回 400）。`command.rs:224` 的守卫改成：`state.bankrupt` 时只放行 `RestartChapter`、`AcceptBankrupt`、`ReviewAck`、`AckChapter`、`AckJump`（任务 5 加），其余返回 `CmdError::Bankrupt`。

`ReviewAck` 在 `bankrupt` 状态下要能走通（它是倒闭收场的出口），任务 5 里 `jump::apply(bankrupt = st.bankrupt)` 并在跳年后清 `bankrupt`。

- [ ] **Step 3：自由经营里倒闭**

自由经营（`ch == list.len()`）没有 `ch_done`。`AcceptBankrupt` 在自由经营里返回 `CmdError::NotBankrupt`（即没有这个出口）。测试：

```rust
#[test]
fn bankrupt_in_free_play_only_allows_restart() {
    let mut st = new_state();
    st.ch = cfg().chapters.list.len() as u32;
    st.bankrupt = true;
    assert_eq!(apply_command(&mut st, &Command::AcceptBankrupt), Err(CmdError::NotBankrupt));
    assert!(apply_command(&mut st, &Command::RestartChapter).is_ok());
}
```

- [ ] **Step 4：量快照体积（D3）**


具体做法：在 `bin/night_stats.rs` 末尾加一行 `eprintln!("state_json_bytes={}", serde_json::to_vec(&st).unwrap().len())`，用第 91 晚的机器人存档量一次，记进 PR。**判据：含快照的存档 JSON ≤ 300 KB**；超过就在 `snapshot_chapter_start` 里把 `snap.ledger.days.clear()` 和 `snap.rival_news.clear()`、`snap.platform_news.clear()` 等能重建的大块清掉，重量一次。判据写进代码注释。

- [ ] **Step 5：跑测试，提交**

```bash
cargo test -p daijia --test bankrupt && cargo test -p daijia -- --skip golden
git commit -am "历史线 T4：连续负现金倒闭、章首快照、重来和接受倒闭；删救济"
```

---

### Task 5：跳年

**Files:** 新建 `rules/jump.rs`、`tests/jump.rs`；改 `types.rs`（`JumpReport`、`State.jump_report`）、`command.rs`（`ReviewAck` 接 `jump::apply`、`AckJump`）、`config/groups.rs`（`JumpDef`、`JumpEvent`）、`config/games/daijia.jsonc`（`jumps`）。

- [ ] **Step 1：先写失败的测试**

```rust
// server/crates/daijia/tests/jump.rs
use daijia::rules::jump::apply;
use daijia::types::*;
use daijia::config::cfg;

fn mid_game() -> State {
    let mut st = new_state();
    st.cash = 20_000;
    st.users = 2_000;
    st.rating = 47;
    st.drivers = (0..10).map(|i| { let mut d = Driver::new(i, format!("司机{i}")); d.stars = 4.0 + i as f64 * 0.09; d.nights = 40; d }).collect();
    st
}

#[test]
fn jump_moves_date_to_next_chapter_start_and_keeps_day() {
    let mut st = mid_game();
    let day = st.day;
    apply(&mut st, 0, false);
    assert_eq!(st.date, daijia::rules::chapters::window_start(1));
    assert_eq!(st.day, day, "day 是已打晚数，跳年不动");
}

#[test]
fn drivers_keep_the_best_and_the_survivor_count_follows_the_ratio() {
    let mut st = mid_game();
    let years = 3u32; // 第 1 章末 → 第 2 章首：江城二年 → 五年
    let expect = (10f64 * cfg().chapters.carry.driver_keep_per_year.powi(years as i32)).ceil() as usize;
    let rep = apply(&mut st, 0, false);
    let e = rep.lines.iter().find(|l| l.label == "司机").unwrap();
    assert_eq!(e.before, 10);
    assert!(st.drivers.len() <= expect + 0 && st.drivers.len() >= 1);
    let min_kept = st.drivers.iter().map(|d| d.stars).fold(f64::MAX, f64::min);
    assert!(st.drivers.iter().all(|d| d.stars >= min_kept));
    assert!(st.drivers.iter().any(|d| d.stars > 4.7), "星级最高的留下");
}

#[test]
fn receivables_and_lawsuits_are_settled_not_carried() {
    let mut st = mid_game();
    st.add_receivable(st.day + 20, 5_000);
    apply(&mut st, 0, false);
    assert!(st.receivables.is_empty() && st.lawsuits.is_empty());
}

#[test]
fn bankrupt_jump_zeroes_cash_and_resets_the_company() {
    let mut st = mid_game();
    st.cash = -9_000;
    st.ops.insert("coupon".into(), true);
    st.bankrupt = true;
    let rep = apply(&mut st, 0, true);
    assert_eq!(st.cash, 0);
    assert!(st.ops.values().all(|v| !v));
    assert!(!st.bankrupt && st.negative_days == 0);
    assert!(rep.bankrupt);
    assert!(st.drivers.len() <= (10.0 * cfg().chapters.carry.bankrupt_keep_drivers).ceil() as usize);
}

#[test]
fn jump_is_deterministic() {
    let (mut a, mut b) = (mid_game(), mid_game());
    assert_eq!(apply(&mut a, 0, false), apply(&mut b, 0, false));
    assert_eq!(a, b);
}

#[test]
fn text_placeholders_are_all_filled() {
    for i in 0..cfg().chapters.jumps.len() {
        let mut st = mid_game();
        let rep = apply(&mut st, i.min(3) as u32, false);
        assert!(!rep.text.contains('{'), "第 {} 段跳年白描还有没替换的占位符：{}", i + 1, rep.text);
    }
}
```

- [ ] **Step 2：类型和配置**

```rust
// types.rs
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct JumpLine { pub label: String, pub before: i64, pub after: i64 }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct JumpReport {
    pub from_ch: u32,
    pub years: u32,
    pub bankrupt: bool,
    /// 白描，占位符已按结转结果替换。
    pub text: String,
    /// 结转明细：现金、司机、用户、口碑，加每个时代事件一行。
    pub lines: Vec<JumpLine>,
}
// State { pub jump_report: Option<JumpReport> }  —— 跳年页读它；AckJump 清掉。
```

```rust
// config/groups.rs
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct JumpDef {
    /// 白描（narrator），占位符见 rules::jump::render。
    pub text: String,
    /// 城市渗透率涨了，下一章行情补进来的新增用户。
    pub market_new_users: i64,
    pub events: Vec<JumpEvent>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct JumpEvent {
    pub kind: JumpKind,
    /// UsersMult / DriversMult：倍率；OverheadWeeks：停摆周数；CashDelta：元（负数是亏）；AllyDissolve：不用。
    #[serde(default)]
    pub v: f64,
    /// 报告里这一行的名字（narrator，一个名词短语）。
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum JumpKind { UsersMult, DriversMult, OverheadWeeks, CashDelta, AllyDissolve }
```

- [ ] **Step 3：实现 `jump::apply`**

```rust
// server/crates/daijia/src/rules/jump.rs
//! 跳年（规格 §5）：两章之间把公司状态结转到下一章。纯函数，不用随机数，同一存档同一结果。

use crate::config::{cfg, JumpKind};
use crate::rules::chapters::window_start;
use crate::types::{Driver, JumpLine, JumpReport, State};

/// 开着的运营手段的固定费 + 司管客服工资（每晚）。
pub fn nightly_overhead(st: &State) -> i64 {
    let ops: i64 = st.ops.iter().filter(|(_, on)| **on)
        .map(|(k, _)| crate::rules::ops::op_fixed(k).unwrap_or(0)).sum();
    let s = &cfg().staff;
    ops + i64::from(st.staff.managers) * s.manager_wage + i64::from(st.staff.cs) * s.cs_wage
}

/// 留谁：星级降序、累计单数降序、id 升序，取前 keep 个。
fn keep_best(drivers: &mut Vec<Driver>, keep: usize) {
    drivers.sort_by(|a, b| {
        b.stars.partial_cmp(&a.stars).unwrap_or(std::cmp::Ordering::Equal)
            .then(b.orders.cmp(&a.orders))
            .then(a.id.cmp(&b.id))
    });
    drivers.truncate(keep);
}

fn survive(n: usize, ratio: f64) -> usize {
    ((n as f64) * ratio).ceil() as usize
}

pub fn apply(st: &mut State, from_ch: u32, bankrupt: bool) -> JumpReport {
    let c = &cfg().chapters;
    let def = &c.jumps[from_ch as usize];
    let years = year_gap(from_ch);
    let (cash0, drv0, usr0) = (st.cash, st.drivers.len() as i64, st.users);
    let mut lines: Vec<JumpLine> = Vec::new();

    // 1. 结清：应收收回，官司按和解
    let ar = st.receivables.iter().map(|r| r.amount).sum::<i64>();
    st.receivables.clear();
    st.cash += ar;
    let settle: i64 = st.lawsuits.iter()
        .map(|l| (l.claim as f64 * cfg().lawsuit.settle_share).round() as i64).sum();
    st.lawsuits.clear();
    st.cash -= settle;

    // 2. 固定开销
    let overhead = (nightly_overhead(st) as f64 * 365.0 * f64::from(years) * c.carry.overhead_share).round() as i64;
    st.cash -= overhead;

    // 3–4. 司机、用户
    let (dk, uk) = if bankrupt {
        (c.carry.bankrupt_keep_drivers, c.carry.bankrupt_keep_users)
    } else {
        (c.carry.driver_keep_per_year.powi(years as i32), c.carry.user_keep_per_year.powi(years as i32))
    };
    keep_best(&mut st.drivers, survive(st.drivers.len(), dk));
    st.users = (st.users as f64 * uk).round() as i64 + def.market_new_users;

    // 6. 口碑回归
    let r = c.carry.rating_regress;
    let target = (c.carry.city_rating * 10.0).round();
    st.rating = (st.rating as f64 + (target - st.rating as f64) * r).round() as i64;
    for z in st.zone_rep.iter_mut() { *z += (c.carry.city_rating - *z) * r; }

    // 7. 已倒闭
    if bankrupt {
        st.cash = 0;
        st.ops.values_mut().for_each(|v| *v = false);
        st.up = Default::default();
        st.staff = Default::default();
        st.contracts.clear();
        st.bankrupt = false;
    }

    // 8. 时代事件
    for (i, e) in def.events.iter().enumerate() {
        let (before, after) = match e.kind {
            JumpKind::UsersMult => { let b = st.users; st.users = (b as f64 * e.v).round() as i64; (b, st.users) }
            JumpKind::DriversMult => { let b = st.drivers.len() as i64; keep_best(&mut st.drivers, survive(st.drivers.len(), e.v)); (b, st.drivers.len() as i64) }
            JumpKind::OverheadWeeks => { let b = st.cash; st.cash -= nightly_overhead(st) * 7 * e.v as i64; (b, st.cash) }
            JumpKind::CashDelta => { let b = st.cash; st.cash += e.v as i64; (b, st.cash) }
            JumpKind::AllyDissolve => { let b = st.rivals.iter().filter(|r| r.allied).count() as i64; st.rivals.iter_mut().for_each(|r| r.allied = false); (b, 0) }
        };
        let _ = i;
        lines.push(JumpLine { label: e.label.clone(), before, after });
    }

    // 9. 重置章内状态
    st.stat = Default::default();
    st.morning_q.clear();
    st.negative_days = 0;
    st.ch_done = false;
    st.date = window_start(from_ch as usize + 1);

    let mut head = vec![
        JumpLine { label: "现金".into(), before: cash0, after: st.cash },
        JumpLine { label: "司机".into(), before: drv0, after: st.drivers.len() as i64 },
        JumpLine { label: "用户".into(), before: usr0, after: st.users },
    ];
    head.extend(lines);
    let text = render(&def.text, &head, overhead, years);
    JumpReport { from_ch, years, bankrupt, text, lines: head }
}

/// 两章之间隔几年：下一章开局日的江城年 − 本章结束日的江城年。
fn year_gap(from_ch: u32) -> u32 {
    let l = &cfg().chapters.list;
    let a = l[from_ch as usize].to.y;
    l.get(from_ch as usize + 1).map_or(1, |n| n.from.y.saturating_sub(a).max(1))
}

fn render(t: &str, lines: &[JumpLine], overhead: i64, years: u32) -> String {
    let get = |label: &str| lines.iter().find(|l| l.label == label);
    let mut s = t.to_string();
    for (k, label) in [("cash", "现金"), ("drivers", "司机"), ("users", "用户")] {
        if let Some(l) = get(label) {
            s = s.replace(&format!("{{{k}_before}}"), &l.before.to_string())
                 .replace(&format!("{{{k}_after}}"), &l.after.to_string());
        }
    }
    s = s.replace("{overhead_paid}", &overhead.to_string()).replace("{years}", &years.to_string());
    for (i, l) in lines.iter().skip(3).enumerate() {
        s = s.replace(&format!("{{event_{}_before}}", i + 1), &l.before.to_string())
             .replace(&format!("{{event_{}_after}}", i + 1), &l.after.to_string());
    }
    s
}
```

`Driver::new`、`st.up`、`st.staff` 的 `Default` 和 `State.contracts`（M2 的任务 11 才有）：M1 里先不引用 `contracts`，用 `// 合同终止在任务 11 补` 以外的方式处理——**不留 TODO**：M1 的 `apply` 里不写 `st.contracts.clear()`，任务 11 加字段时同一提交补上这一行，并补一条测试 `bankrupt_jump_terminates_contracts`。

最后一段跳年（第 5 章 → 自由经营）：`window_start(from_ch + 1)` 超界。自由经营的开局日写在配置里，不在 `list` 里：`chapters.free_from: {"y": 17, "m": 1, "d": 1}`，`apply` 里 `from_ch + 1 == list.len()` 时用它。`year_gap` 同理用 `free_from.y`。

- [ ] **Step 4：`ReviewAck` 接跳年，加 `AckJump`**

```rust
Command::ReviewAck => {
    if !state.ch_done { return Err(CmdError::NoChapterDone); }
    state.prev_m = Some(chapter_metrics_for_state(state));
    let bankrupt = state.bankrupt;
    let report = crate::rules::jump::apply(state, state.ch, bankrupt);
    state.jump_report = Some(report);
    state.ch += 1;
    let mut rng = day_rng(state.day);
    roll_buff_offer(state, &mut rng, true);
    state.snapshot_chapter_start();
    Ok(())
}
Command::AckJump => {
    if state.jump_report.take().is_none() { return Err(CmdError::NoJump); }
    roll_morning_queue(state);
    Ok(())
}
```

`roll_morning_queue` 在 `jump_report.is_some()` 时直接返回（和 `ch_done`、`buff_offer` 并列）。`ch_done` 先于 `jump_report` 清除，`jump::apply` 里已清。`CmdError::NoJump`。

- [ ] **Step 5：写 `jumps` 的初值（文案占位在任务 9 换，数字现在定）**

```jsonc
"jumps": [
  { "text": "{years} 年以后，夜鹰有 {drivers_after} 个司机。", "market_new_users": 600,
    "events": [ {"kind": "UsersMult", "v": 0.45, "label": "飞鸽进城后的老客"} ] },
  { "text": "{years} 年以后，夜鹰有 {drivers_after} 个司机。", "market_new_users": 800,
    "events": [ {"kind": "UsersMult", "v": 0.6, "label": "停补以后回落的单"} ] },
  { "text": "{years} 年以后，夜鹰有 {drivers_after} 个司机。", "market_new_users": 800, "events": [] },
  { "text": "{years} 年以后，夜鹰有 {drivers_after} 个司机。", "market_new_users": 2000,
    "events": [ {"kind": "OverheadWeeks", "v": 10, "label": "停摆的十周"},
                {"kind": "DriversMult", "v": 0.7, "label": "被抽去跑腿的司机"},
                {"kind": "AllyDissolve", "label": "共享后台停服"} ] },
  { "text": "{years} 年以后，夜鹰有 {drivers_after} 个司机。", "market_new_users": 1500, "events": [] }
],
"free_from": {"y": 17, "m": 1, "d": 1},
```

数字的出处：飞鸽进城后老客和酒后单「掉了一大半」（总编年 D2、试写稿江城五年一月：酒后单从每晚 30 单掉到 11 单，约 −63%，取老客留存 0.45）；停补后订单回落四成（总编年 D3，e 代驾补贴停止后订单大幅回落）；疫情夜间餐饮停摆「两个多月」（试写稿，取 10 周）；司机被抽调去跑腿，60 人走 41 人回，所以这段只算 0.7；共享后台停服（试写稿）。`market_new_users` 是设定值，任务 23 调。1→2 的 `UsersMult` 和 `market_new_users` 同时存在：先乘后加，加的是「新手机用户里愿意叫夜鹰的」。前五个 `text` 是过渡写法，任务 9 替换并收紧校验（不含 `{` 以外的未知占位符）。

- [ ] **Step 6：跑测试，提交**

```bash
cd server && cargo test -p daijia --test jump --test history --test bankrupt
git commit -am "历史线 T5：跳年 jump::apply、跳年事件、ReviewAck 接跳年"
```

---

### Task 6：平台和对手改按日期

**Files:** 改 `config/games/daijia.jsonc`（`platform`、`rivals`）、`config/groups.rs`（`Platform`、`Rivals`）、`rules/platform.rs`（`sync_platform_phase` 重写、删多轮）、`night.rs`（:713–735 抢单、:1766 :1785 :1821 :2092 :2105）、`night/spawn.rs`（:75–90）、`rules/alliance.rs`（解锁条件）、`types.rs`（删多轮字段）、`command.rs`（`PlatformWar` 卡）；新建 `tests/wave.rs`。

- [ ] **Step 1：先写失败的测试**

```rust
// server/crates/daijia/tests/wave.rs
use daijia::config::cfg;
use daijia::rules::platform::*;
use daijia::types::*;

fn at(ch: usize, y: u32, m: u8, d: u8) -> State {
    let mut st = new_state();
    st.ch = ch as u32;
    st.date = city::calendar::ordinal(y, m, d).unwrap();
    st
}

#[test]
fn feige_market_step_applies_from_its_date_and_not_before() {
    let before = at(0, 4, 12, 31);
    let after = at(1, 5, 1, 1);
    assert_eq!(market_walkin_mult(&before), 1.0);
    assert!(market_walkin_mult(&after) < 0.6, "飞鸽进城后散客单大幅下降");
    assert!(market_poach_p(&after) > 0.0);
}

#[test]
fn feige_take_rises_to_20_percent_in_jiangcheng_year_8() {
    assert!(market_poach_p(&at(2, 8, 4, 1)) < market_poach_p(&at(2, 6, 7, 1)));
}

#[test]
fn kuaima_wave_enters_on_july_28_year_6_and_stops_subsidy_in_october() {
    let mut st = at(2, 6, 7, 27);
    let (mut ev, mut nt) = (vec![], vec![]);
    sync_platform_phase(&mut st, &mut ev, &mut nt);
    assert_eq!(st.platform_phase, PlatformPhase::PreEntry);
    st.date = city::calendar::ordinal(6, 7, 28).unwrap();
    sync_platform_phase(&mut st, &mut ev, &mut nt);
    assert_eq!(st.platform_phase, PlatformPhase::Subsidy);
    assert!(matches!(st.morning_q.first(), Some(MorningCard::PlatformWar { .. })));
    st.date = city::calendar::ordinal(6, 10, 1).unwrap();
    sync_platform_phase(&mut st, &mut ev, &mut nt);
    assert_eq!(st.platform_phase, PlatformPhase::Ebb);
}

#[test]
fn snatching_p_is_zero_before_the_wave_and_positive_during() {
    assert_eq!(snatch_p(&at(2, 6, 7, 20)), 0.0);
    let mut st = at(2, 6, 8, 20);
    st.platform_phase = PlatformPhase::Subsidy;
    assert!(snatch_p(&st) > 0.0);
}

#[test]
fn alliance_unlocks_by_chapter_not_by_platform() {
    let mut st = at(1, 5, 4, 1);
    st.users = cfg().alliance.min_users;
    st.drivers = (0..cfg().alliance.min_drivers).map(|i| Driver::new(i, format!("d{i}"))).collect();
    assert!(daijia::rules::alliance::alliance_unlocked(&st));
    st.ch = 0;
    assert!(!daijia::rules::alliance::alliance_unlocked(&st));
}
```

- [ ] **Step 2：配置**

```jsonc
"platform": {
  "news_max": 12,
  // 市场台阶：从 from 起生效，取日期最近的一档。飞鸽是常驻的自营平台，不是补贴窗口。
  // walkin_mult：对全城散客单量的倍率；poach_p：每晚挖走士气最低的一名司机的概率（司机数需大于 poach_min_drivers）。
  // 飞鸽抽成 15% → 20% 在江城八年：抽成高了，司机到飞鸽挣得少，挖人概率相应降低。
  "market": [
    { "from": {"y": 5,  "m": 1, "d": 1}, "name": "飞鸽代驾", "walkin_mult": 0.45, "poach_p": 0.020, "take": 0.15 },
    { "from": {"y": 6,  "m": 11, "d": 15}, "name": "飞鸽代驾", "walkin_mult": 0.60, "poach_p": 0.020, "take": 0.15 },
    { "from": {"y": 8,  "m": 1, "d": 1}, "name": "飞鸽代驾", "walkin_mult": 0.60, "poach_p": 0.012, "take": 0.20 }
  ],
  // 补贴波：有进场日和停补日。每个波只有一轮（删掉多轮）。walkin_mult_by_week 从进场那一周起依次往后排。
  "waves": [
    { "key": "kuaima", "name": "快马代驾",
      "enter": {"y": 6, "m": 7, "d": 28}, "ebb": {"y": 6, "m": 10, "d": 1},
      "walkin_mult_by_week": [0.78, 0.68, 0.62, 0.70, 0.62, 0.62, 0.62, 0.62, 0.62, 0.62, 0.62, 0.62, 0.62],
      "walkin_mult_after": 0.85, "snatch_p": 0.015, "snatch_p_squat": 0.022,
      "morale_delta_subsidy": -1, "morale_delta_ebb": 2, "subsidy_event_p": 0.22, "ebb_event_p": 0.35 },
    { "key": "wanxiang", "name": "万象出行",
      "enter": {"y": 15, "m": 4, "d": 1}, "ebb": {"y": 15, "m": 8, "d": 31},
      "walkin_mult_by_week": [0.85, 0.80, 0.78, 0.75],
      "walkin_mult_after": 0.75, "snatch_p": 0.0, "snatch_p_squat": 0.0,
      "morale_delta_subsidy": -1, "morale_delta_ebb": 0, "subsidy_event_p": 0.15, "ebb_event_p": 0.0 }
  ],
  "poach_min_drivers": 4, "poach_morale_below": 38, "poach_p": 0.35, "wobble_morale": 3,
  "ebb_return_morale": 4, "ebb_memory_delta": -5,
  "defect_rate": 0.035, "rating_wanxiang": 4.5, "defect_rating_relief": 0.10,
  "return_share": 0.30, "return_share_min": 0.10, "return_share_max": 0.60,
  "return_rating_k": 0.15, "return_pickup_pivot": 15.0, "return_pickup_k": 0.01,
  "follow_fare": 0.88, "burn_per_order": 8, "driver_sub_pct": 0.25, "ally_betray_mult": 2.0
}
```

删：`entry_week`、`ebb_week`、`walkin_mult_by_week`（顶层）、`walkin_mult_after`（顶层）、`agg_fee_rate_*`（随合同走，任务 11）、`round_gap_weeks`、`round_power`、`round_max`、`budget_mult`、`escalate_pct`、`partner_rebate_step_up`、`demote_*`、`buyout_*`、`valuation_nights`、`refusal_penalty`、`morale_delta_*`（顶层，挪进 waves）、`subsidy_event_p`、`ebb_event_p`（挪进 waves）。`rivals.rival_ch` 删。`alliance.min_users`/`min_drivers`/`channel_min_*` 保留数值，解锁条件在代码里换。快马波的 `walkin_mult_by_week` 数字：前四周沿用现有补贴期的 0.78/0.68/0.62/0.70（散客单掉 22%–38%），之后保持 0.62 直到停补；万象波是低价内卷，不是补贴大战，散客倍率温和。这些都是设定值，不是史料数字，任务 23 调。

- [ ] **Step 3：实现**

```rust
// rules/platform.rs
use crate::config::{Wave, MarketStep};

fn ord(d: &crate::config::Ymd) -> u32 { city::calendar::ordinal(d.y, d.m, d.d).expect("validate 保证日期合法") }

pub fn market_step(st: &State) -> Option<&'static MarketStep> {
    cfg().platform.market.iter().rev().find(|m| st.date >= ord(&m.from))
}
pub fn market_walkin_mult(st: &State) -> f64 { market_step(st).map_or(1.0, |m| m.walkin_mult) }
pub fn market_poach_p(st: &State) -> f64 { market_step(st).map_or(0.0, |m| m.poach_p) }

/// 当前日期落在哪个补贴波的窗口里（进场日 ≤ date）。波按进场日升序，取最近一个已进场的。
pub fn active_wave(st: &State) -> Option<&'static Wave> {
    cfg().platform.waves.iter().rev().find(|w| st.date >= ord(&w.enter))
}

pub fn snatch_p(st: &State) -> f64 {
    match (active_wave(st), st.platform_phase) {
        (Some(w), PlatformPhase::Subsidy) => w.snatch_p,
        _ => 0.0,
    }
}

pub fn sync_platform_phase(st: &mut State, events: &mut Vec<String>, notes: &mut Vec<String>) {
    let Some(w) = active_wave(st) else { return };
    match st.platform_phase {
        PlatformPhase::PreEntry if st.date >= ord(&w.enter) && st.date < ord(&w.ebb) => {
            st.platform_phase = PlatformPhase::Subsidy;
            st.morning_q.insert(0, MorningCard::PlatformWar { wave: w.key.clone() });
            push_era_news(st, events, notes, &w.key, "enter");   // 头条文字在任务 17 的纪年表里
        }
        PlatformPhase::Subsidy if st.date >= ord(&w.ebb) => {
            st.platform_phase = PlatformPhase::Ebb;
            // 用户退潮回流的计算沿用现有 calc_return_share 和 wanxiang_users
            push_era_news(st, events, notes, &w.key, "ebb");
        }
        _ => {}
    }
}
```

要点：
- 一个波走完（`Ebb`）后，下一个波进场日到了，状态要回到 `Subsidy`：在 `sync_platform_phase` 里，若 `active_wave` 的 key 变了（`st.platform_wave != w.key`）就先 `st.platform_phase = PreEntry; st.platform_wave = w.key`，再走上面的判断。`State` 加 `platform_wave: String`，删 `platform_round`、`platform_war_start_day`、`platform_budget`、`next_platform_round_day`。
- 波的周数倍率：`platform_walkin_mult_with_state` 里 `week = (date - ord(w.enter)) / 7`，取 `w.walkin_mult_by_week[week]` 或 `walkin_mult_after`；乘上 `market_walkin_mult(st)`（飞鸽的常驻影响）。应对策略修正（跟着烧减半、合纵减 1/3）保留。
- `night.rs` 里补贴期的挖人（`platform.rs:380–420` 的 `poach` 逻辑）：补贴波期间概率取 `w.subsidy_event_p`；波外取 `market_poach_p(st)`（飞鸽常驻挖人），被挖成功时 `st.stat.poached += 1`。
- 抢单（`night.rs:713–735`）：`let fast_horse = …` 整块换成 `let p_wave = crate::rules::platform::snatch_p(&n.st);`，`p = if p_wave > 0.0 { if squat_hit { w.snatch_p_squat } else { p_wave } } else if squat_hit { 0.008 } else { 0.0 }`，`squat_hit` 的 `check_squat = n.st.day >= 4` 不动。
- `alliance_unlocked`：`st.platform_phase != PreEntry && …` 改成 `st.ch >= 1 && …`（第 2 章起）；`channels_unlocked` 同理（待确认 #7）。
- `PlatformWar` 卡：应对选项里的「接入平台」（`strategy == Some(2)`）整个删（它是 `aggregator` 的入口，D7）；`MorningCard::PlatformWar` 由 `{ round }` 改成 `{ wave }`，卡文字改读配置里的 `era` 文案（任务 17）。`command.rs` 的 `PlatformWar` 分支里 `Some(2) => …` 删，剩 `Some(0)` 跟着烧、`Some(1)` 不跟、`Some(3)` 合纵。
- 现有的 `PlatformPhase::PreEntry` 在没有任何波生效的日期（第 1 章）一直成立。

- [ ] **Step 4：跑测试，提交**

```bash
cd server && cargo test -p daijia --test wave --test platform --test alliance --test rivals
git commit -am "历史线 T6：飞鸽市场台阶、快马和万象补贴波按日期进场；结盟按章解锁"
```

`tests/platform.rs`、`tests/alliance.rs`、`tests/rivals.rs` 里写死「第几周」「第几章」的用例按新入口改成按日期；每个改动的用例在 PR 描述里列一行原因。

---

### Task 7：wasm 导出和表

**Files:** 改 `json.rs`（`tables_json`）、`wasm.rs`、`stepper.rs`（快照）、`night.rs`（`Snapshot` 字段）。

- [ ] **Step 1：`tables_json` 的 chapters 读配置**

```rust
let chapters: Vec<_> = cfg().chapters.list.iter().enumerate().map(|(i, c)| {
    json!({"n": i + 1, "key": c.key, "t": c.n, "intro": c.intro,
           "from": c.from, "to": c.to,
           "goals": c.goals, "keys": c.keys, "ops": c.ops, "ups": c.ups})
}).collect();
```

`"freePlay": {"t": cfg().chapters.free_n, "intro": cfg().chapters.free_intro}`；删 `milestones` 以外的旧字段（`need`、`streak`、`lesson`）。新增 `"titles": cfg().title.tiers`、`"bankruptDays": cfg().chapters.bankrupt_days`。

- [ ] **Step 2：`Snapshot` 带日期和章**

`stepper.rs` 的快照里（第 2 步新增了 `date` 字段，给 HUD 用）补 `ch`（章序号）、`chName`、`windowEnd`（本章最后一晚的日期序号，时间轴用）、`title`（成长名号）。

- [ ] **Step 3：新导出**

```rust
#[wasm_bindgen]
pub fn review_json(state: &str) -> Result<String, JsValue> { /* 反序列化 State，serde_json::to_string(&rules::chapters::review(&st)) */ }
```

复盘卡的数据由 `review_json` 提供，客户端不再自己算指标（现有 `morningView.ts` 里一份 `metricsOf`，口径注释写着「与 sim 的 chapter_metrics 同式」，是客户端重复一份的计算，这里一并删，原则上客户端不留副本）。

- [ ] **Step 4：重新生成 wasm 和 TS 类型，提交**

```bash
cd server && cargo build --release --target wasm32-unknown-unknown -p daijia --lib
# 再按 scripts/check.sh 里打印的 wasm-bindgen 两条命令生成 web/node 产物
cargo test -p daijia --lib   # ts-rs 导出：Review、GoalResult、JumpReport、JumpLine、新 Command、MorningCard
git commit -am "历史线 T7：tables 读配置，review_json，快照带章和日期"
```

---

### Task 8：前端骨架（复盘卡、跳年页、倒闭屏、时间轴、名号上看板）

**Files（1c 之后的路径，开工前以 main 为准）：** 改 `apps/web/src/games/daijia/core/day/{flow,morningView,tables,unlock}.ts`、`games/daijia/day/board.ts`、`games/daijia/hud/preNightHud.ts`、`games/daijia/main.ts`（:984 附近章节头、`reviewAck`/`ackChapter` 派发）、`games/daijia/core/save.ts`（`batchContinues` 加 `chDone` 外的 `bankrupt` 已有）；新建 `games/daijia/screens/jump.ts`、`games/daijia/screens/bankrupt.ts`；小游戏 `apps/minigame/src/games/daijia/sessionLoop.ts`。测试：`apps/web/tests/{day,day-flow-wasm,panels-hud,screens-dayshell}.test.ts` 和新建 `history-flow.test.ts`。

- [ ] **Step 1：先写失败的测试**

```ts
// apps/web/tests/history-flow.test.ts
import { describe, it, expect } from "vitest";
import { screenFor } from "../src/games/daijia/core/day/flow";
import { newState } from "./helpers/sim";

describe("历史线的白天流程", () => {
  it("时间窗走完先出复盘卡，确认后出跳年页，再出章首卡", () => {
    const st: any = newState();
    st.chDone = true;
    expect(screenFor(st)).toEqual({ k: "review" });
    st.chDone = false;
    st.jumpReport = { fromCh: 0, years: 3, bankrupt: false, text: "…", lines: [] };
    expect(screenFor(st)).toEqual({ k: "jump" });
    st.jumpReport = null;
    st.chSeen = 0; st.ch = 1;
    expect(screenFor(st)).toEqual({ k: "chapterIntro" });
  });
  it("倒闭时出倒闭屏，三个选择都有", () => {
    const st: any = newState();
    st.bankrupt = true;
    expect(screenFor(st)).toEqual({ k: "bankrupt" });
  });
  it("没有夺冠和收购结局的屏", () => {
    const st: any = newState();
    expect(["victory", "buyoutEnding"]).not.toContain(screenFor(st).k);
  });
});
```

- [ ] **Step 2：`flow.ts`**

```ts
export type DayScreen =
  | { k: "bankrupt" }     // 倒闭：重来本章 / 接受倒闭 / 重开
  | { k: "review" }       // 章末复盘卡
  | { k: "jump" }         // 跳年页：白描 + 结转明细
  | { k: "buff" }
  | { k: "chapterIntro" }
  | { k: "card" }
  | { k: "manage" };

export function screenFor(st: State): DayScreen {
  if (st.bankrupt && !st.chDone) return { k: "bankrupt" };
  if (st.chDone) return { k: "review" };
  if (st.jumpReport) return { k: "jump" };
  if (st.buffOffer) return { k: "buff" };
  if (st.chSeen <= st.ch) return { k: "chapterIntro" };
  if (st.morningQ.length > 0) return { k: "card" };
  return { k: "manage" };
}
```

`ReviewAck` 之后 `ch` 已加一，`chSeen` 小于 `ch + 1`，所以跳年页之后自然进章首卡。

- [ ] **Step 3：`morningView.ts`**

- 删 `buyoutEnding`、`victory` 两个分支和 `metricsOf`。复盘卡（`kind: "review"`）：副标题「第 N 章 · 章名 · 打了 X 晚」，指标列表来自 `review_json`，每个目标一行带「达成 / 没达成」，一句话说明用 `tables.metrics[k].d`；倒闭收场时副标题加「倒闭收场」。**不写「恭喜」「晋升」**，按钮文字「继续」。
- `chapterIntro`：标题是章名，正文 `chDef.intro`，下面另起一行列「本章开放：」后接运营手段和装备的中文名（从 `tables.ops`、`tables.ups` 取，不写进旁白），按钮「开工」。
- 自由经营：`tables.freePlay`。

- [ ] **Step 4：跳年页和倒闭屏**

`screens/jump.ts`：上半是 `jumpReport.text`（白描，逐句分段），下半是 `lines` 的三列表（项目、之前、之后），倒闭时顶部一行「倒闭收场」；唯一按钮「继续」派发 `{type: "ackJump"}`。`screens/bankrupt.ts`：三个按钮——「回到本章第一天」派发 `restartChapter`；「接受倒闭，进入下一章」派发 `acceptBankrupt`（自由经营里不显示）；「全部重开」走现有的 `/api/reset` 流程。文字一律短句：「现金连续 N 晚为负。」「回到本章第一天：{日期}。」N 读 `tables.bankruptDays`。

- [ ] **Step 5：时间轴和名号上看板**

`preNightHud.ts` 的章节进度条（`chProg/need`）改成时间轴：左端本章开始日，右端结束日，当前点 = `(date - windowStart) / (windowEnd - windowStart)`，两端标日期（用第 2 步的 `formatJiangchengDate`）。`board.ts` 的「阶段 N · 目标：…」一行改成「第 N 章 · 章名」，目标三项各一行（指标名 + 门槛 + 现在的累计值），名号 `snap.title` 放在公司名旁边，`levelLabel: Lv.N` 删。`main.ts:984` 的章节头同理。

- [ ] **Step 6：小游戏**

`sessionLoop.ts` 里 `onPick`：

```ts
run(k === "chapterIntro" ? { type: "ackChapter" }
  : k === "review" ? { type: "reviewAck" }
  : k === "jump" ? { type: "ackJump" }
  : k === "bankrupt" ? (i === 0 ? { type: "restartChapter" } : { type: "acceptBankrupt" })
  : { type: "pickCard", choice: i });
```

小游戏共用 `apps/web/src/` 的 `core/day` 逻辑，所以 `flow.ts`、`morningView.ts` 的改动已经带过去；这里只补派发和屏幕渲染。`check-minigame.mjs` 里若有对屏幕种类的枚举核对，同步。

- [ ] **Step 7：跑测试，提交**

```bash
(cd apps/web && npx tsc --noEmit && npx vitest run)
node scripts/determinism.mjs
git commit -am "历史线 T8：复盘卡、跳年页、倒闭屏、时间轴、名号上看板；小游戏同步"
```

`day-flow-wasm.test.ts`、`day.test.ts`、`panels-hud.test.ts` 里依赖旧阶段、夺冠、收购的断言按新流程改，每处在 PR 里写一行理由。

---

### Task 9：M1 的叙事文案和自检脚本

**Files:** 改 `config/games/daijia.jsonc`（五章 `intro`、`free_intro`、五段 `jumps[].text`、复盘卡文字）；新建 `scripts/narrative-lint.mjs`、`scripts/narrative-lint.test.mjs`；改 `scripts/check.sh`、`scripts/copy-scan.mjs`（若第 2 步没扫配置）。输入：`docs/knowledge/o2o/剧本试写-代驾老板.md`、`写法-刘韧体.md`、规格 §2.1。

- [ ] **Step 1：核对 copy-scan 已扫配置**

```bash
grep -n "config/games\|config/city" scripts/copy-scan.mjs
node scripts/copy-scan.mjs --diff origin/main | head -5
```

第 2 步（已合并）应该已经加了；没有就按第 2 步计划任务 6 的 Step 1 补。

- [ ] **Step 2：先写自检脚本和它的测试**

```js
// scripts/narrative-lint.mjs —— 叙事文案自检。退出码 1 = 有问题。
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

// L1 禁用词（刘韧体）：情绪修饰词、程度副词、空洞连接词。叙述者不用；引号里的时代的声音不扫。
export const L1_WORDS = [
  '非常', '极其', '十分', '格外', '异常', '无比', '极为', '相当', '特别', '尤其',
  '令人', '不禁', '仿佛', '似乎', '宛如', '好像', '竟然', '居然', '终于', '默默',
  '深深', '悄悄', '渐渐', '慢慢', '紧紧', '狠狠', '拼命', '拼了命', '艰难', '艰辛',
  '然而', '但是', '因此', '于是', '所以', '总之', '毕竟', '显然', '当然', '其实',
  '感动', '心酸', '无奈', '悲壮', '辉煌', '伟大', '传奇', '奇迹', '梦想', '奋斗',
  '恭喜', '加冕', '将记住', '见证', '时代的浪潮', '风云',
];
export const L1_MARKS = ['！', '!', '……', '…', '～'];

// 行业常识（规格 §2.1）：这些写法在代驾里是错的。
export const COMMON_SENSE_BAD = [
  ['有车回家', '车是客人的'], ['派车', '公司没有车'], ['车队的车', '公司没有车'], ['公司的车', '公司没有车'],
  ['买车', '公司没有车'], ['购车', '公司没有车'], ['油费', '收的是代驾费，没有车辆成本'], ['车费', '收的是代驾费'],
  ['月薪', '司机是兼职居间，不是员工'], ['员工工资', '司机是兼职居间，不是员工'], ['社保', '司机没有社保'],
  ['开着公司的车', '司机自己去自己回'], ['叫车入口', '应写「叫代驾的入口」'], ['白天单量', '订单跟着散场走'],
  ['平台全赔', '先走车主的保险，缺口由代驾责任险补'],
];

// 真实品牌名和地名（资料里有，游戏里不能有）。真实清单只放在 docs/knowledge 里，这里放脱敏后的通用探测：
// 从 config/copy-words.txt 之外再读一份 scripts/real-names.local.txt（不进仓库，.gitignore），没有就跳过。
export function realNames() {
  const f = path.join(ROOT, 'scripts/real-names.local.txt');
  return fs.existsSync(f) ? fs.readFileSync(f, 'utf8').split('\n').map(s => s.trim()).filter(s => s && !s.startsWith('#')) : [];
}

/** 去掉「…」【…】""里面的时代的声音，只留叙述者的字。 */
export function narratorOnly(s) {
  return s.replace(/「[^」]*」/g, '').replace(/【[^】]*】/g, '').replace(/"[^"]*"/g, '');
}

export function lintNarrator(s) {
  const t = narratorOnly(s);
  return [...L1_WORDS.filter(w => t.includes(w)).map(w => `L1 禁用词「${w}」`),
          ...L1_MARKS.filter(m => t.includes(m)).map(m => `L1 标点「${m}」`)];
}
export function lintCommonSense(s) {
  return COMMON_SENSE_BAD.filter(([w]) => s.includes(w)).map(([w, why]) => `行业常识「${w}」：${why}`);
}
```

主流程：读 `config/games/daijia.jsonc`（去注释），按 key 路径收集叙事字符串——`chapters.list[*].intro`、`chapters.free_intro`、`chapters.jumps[*].text`、`narrative.narrator.*`、`narrative.era.*`、`contracts…text` 等（路径表写在脚本顶部，新增叙事 key 时同步这张表，测试里断言「配置里所有以 `intro`、`text`、`headline` 结尾的字符串 key 都在表里」，防止漏扫）。`narrator` 类跑 `lintNarrator` + `lintCommonSense`，`era` 类只跑 `lintCommonSense` 和「必须被 `【】` 或 `「」` 整个框住」检查，全部字符串跑 `realNames()`。字数规则：章首旁白 100–200 字，跳年白描 300–600 字（计数时占位符按 3 个字算），不满足报错。

```js
// scripts/narrative-lint.test.mjs（node --test）
import test from 'node:test';
import assert from 'node:assert/strict';
import { lintNarrator, lintCommonSense, narratorOnly } from './narrative-lint.mjs';

test('引号里的时代的声音不扫感叹号', () => {
  assert.deepEqual(lintNarrator('小周把白板擦了。「全城免单！」'), []);
});
test('叙述者的感叹号和程度副词会被扫出来', () => {
  assert.ok(lintNarrator('他非常累！').length >= 2);
});
test('行业常识：车费、派车、叫车入口', () => {
  assert.equal(lintCommonSense('公司派车去接').length, 1);
  assert.equal(lintCommonSense('收了车费').length, 1);
  assert.equal(lintCommonSense('叫代驾的入口').length, 0);
});
test('narratorOnly 去掉【】和「」', () => {
  assert.equal(narratorOnly('甲【乙】丙「丁」戊'), '甲丙戊');
});
```

接进 `scripts/check.sh`（放在「分层边界检查」之后）：

```bash
step "叙事文案自检"
node --test scripts/narrative-lint.test.mjs
node scripts/narrative-lint.mjs
```

- [ ] **Step 3：写文案**

逐段对照 `剧本试写-代驾老板.md`「拆分」表落到配置：

| 配置位置 | 来源 | 处理 |
|---|---|---|
| `chapters.list[0].intro` | 「江城二年五月：一面墙」前三段 + 规格 §7 的样稿 | 100–200 字；删掉试写稿里的招人条件细节（进招人面板，不进旁白）；一个物件（灯管不亮的「鹰」字）、一句原话（小周那句）；`【江城晚报】` 头条属于 `era`，不放在旁白里 |
| `chapters.list[1].intro` | 「江城五年一月：三十九元」 | 城市经理在出租房收物料、第三个月酒后单掉到 11 单；三条路作为后面任务 15 的拍板事件文字，旁白里只留「算过三条路」一句 |
| `chapters.list[2].intro` | 「江城六年七月：服务商」前半 | 区域经理那份合同的意思、「你不签，别家也会签」；筛司机和老彭放事件文字（任务 16） |
| `chapters.list[3].intro` | 「江城十年九月：居间」前半 | 年份已定江城九年（待确认 #1）；固定日期事件的正文放任务 18；试写稿里的「江城十年九月」写成江城九年九月 |
| `chapters.list[4].intro` | 「江城十五年四月：九块九」 | 19 家平台、起步价最低 9.9 元；合同便签放任务 19 的签约界面 |
| `chapters.jumps[0].text`（第 1 → 2 章，江城二年到五年） | 新写 | 3 年：白板换成什么、司机从几个变成 `{drivers_after}`、老客从 `{users_before}` 变成 `{users_after}`；300–600 字 |
| `chapters.jumps[1].text`（第 2 → 3 章） | 新写 | 共享订单和停补；用 `{event_1_before}`→`{event_1_after}` 写停补后单的回落 |
| `chapters.jumps[2].text`（第 3 → 4 章） | 规格 §5 示例 + 试写稿「江城八年三月：视为接受」 | 「视为接受」邮件作为 `era` 引用（任务 14 里是事件，这里是它在跳年里的文字版）；飞鸽抽成 15% → 20% 的一句话；公司现状三句 |
| `chapters.jumps[3].text`（第 4 → 5 章） | 试写稿「江城十一年到十三年：跳年」 | 数字全部用占位符：夜里饭店关了、房租照付 `{event_1_before}`→`{event_1_after}` 的现金、跑腿 `{event_2_before}`→`{event_2_after}` 个司机、共享后台停服；白描里写出疫情这一笔亏了多少 |
| `chapters.jumps[4].text`（第 5 章 → 自由经营） | 试写稿「江城十七年：大事记」后的一笔 | 一两句过渡；大事记页本身在任务 20 |
| `chapters.free_intro` | 新写 | 自由经营开场，白描，不写「恭喜」「加冕」 |
| 复盘卡 | 现有 `lesson` 删 | 每个指标一句话说明用 `METRIC.d`；复盘卡不再有「教训」口号，规格 §7 |

写法：每段是名词、动词、数据；一个物件、一句原话；不下结论、不抒情。时代的声音（头条、公告）只出现在 `【】`、`「」` 里，旁白里的数字全部是占位符或配置里的设定值。**数字以配置为准**（写法规范第四条）：旁白里出现的价格、人数，要么是占位符，要么和 `config` 里的对应数值一致；任务 9 的验收里加一条人工核对。

- [ ] **Step 4：收紧配置校验（任务 1 的过渡写法收口）**

`validate`：每章 `intro` 非空；`free_intro`、`free_n` 非空；`jumps.len() == list.len()` 且每段 `text` 里的 `{…}` 占位符都在白名单里（`years`、`cash_before`、`cash_after`、`drivers_before`、`drivers_after`、`users_before`、`users_after`、`overhead_paid`、`event_N_before`、`event_N_after`，N 不超过该段 `events.len()`）。`tests/jump.rs` 的 `text_placeholders_are_all_filled` 保持。

- [ ] **Step 5：自检，跑，提交**

```bash
node --test scripts/narrative-lint.test.mjs
node scripts/narrative-lint.mjs                      # 0 个问题
node scripts/copy-scan.mjs                           # 敏感词 0 命中
node scripts/copy-scan.mjs --diff origin/main > /tmp/m1-copy-scan.txt
cd server && cargo test -p daijia --test jump
git commit -am "历史线 T9：五章旁白、五段跳年白描；叙事文案自检脚本"
```

人工自检清单（逐项打勾写进 PR）：
- [ ] 车是客人的：没有「派车」「有车回家」「公司的车」
- [ ] 司机只开车：没有司机和公司之间的「工资」「月薪」「员工」
- [ ] 司机自己去、自己回：写到赶路时是骑车、走路、地铁
- [ ] 收的是代驾费：没有「车费」「油费」（现有 UI 里的「车费」是旧文案，不在本任务范围，但新写的不能有）
- [ ] 公司没有车：没有「买车」「扩车队」
- [ ] 没有真实公司名、地区名、合同编号、日期；金额是设定值

---

### Task 10：版本、黄金用例、服务端、旧存档重置

**Files:** 改 `server/crates/daijia/src/lib.rs`（`SIM_VERSION`）、`tests/golden/cases.json`；服务端 `games/daijia/` 里读 `State` 的地方（`routes/me.rs` 的 reset、`district/rank.rs`、`engine.rs::is_bankrupt`，1b 后的位置以 main 为准）；新建 `server/crates/server/src/bin/reset_daijia_saves.rs`；改 `scripts/determinism.mjs`、`deploy/release.sh` 的配置文件列表（只改文件列表，不碰 main 检查）。

- [ ] **Step 1：版本、黄金用例**

```bash
cd server
sed -i '' 's/pub const SIM_VERSION: u32 = 59;/pub const SIM_VERSION: u32 = 60;/' crates/daijia/src/lib.rs
cargo test -p daijia -- --skip golden
UPDATE_GOLDEN=1 cargo test --release -p daijia --test golden
cargo test --release -p daijia --test golden
grep -n 'SIM_VERSION: u32' crates/daijia/src/lib.rs          # 60
```

`lib.rs` 的版本说明注释里加一条 v60：历史线（`State.date`、章节窗口、跳年、连续负现金倒闭、章首快照）。

- [ ] **Step 2：服务端行为核对**

- `is_over`（1b 的 `Game::is_over`）：`state.bankrupt`。倒闭状态下 `/api/<game>/night/start` 返回 400（现有行为）；`cmd` 接口放行 `RestartChapter`、`AcceptBankrupt`、`ReviewAck`——`cmd` 路由不挑命令，由 sim 的 `apply_command` 返回 `Bankrupt` 或通过，所以服务端不用改，写一条集成测试证明：倒闭存档 `POST cmd {restartChapter}` 得 200 且 `state.bankrupt == false`。
- 排行榜 `district/rank.rs` 的 `data.get("ch")` 取值范围 0–5，等级展示文案「Lv.N」改成章名：`level` 字段保留数字，客户端用 `tables.chapters[level]?.t ?? tables.freePlay.t` 显示。
- `/api/me` 的 reset 路径（`routes/me.rs`）：`ended = is_bankrupt(...)` 不变（全部重开仍然只在倒闭后可用）。
- `ChapterCompleted` 事件：`ch` 变大时记，不改。

- [ ] **Step 3：旧存档重置工具（待确认 #4 的默认）**

```rust
// server/crates/server/src/bin/reset_daijia_saves.rs
//! 一次性：把所有代驾存档的 data 换成新开局，保留 cumulative_earned、charges、tokens；正在跑的夜晚作废。
//! 用法：DATABASE_URL=… reset_daijia_saves --yes      （不带 --yes 只打印会动多少行）
//! 初始状态用 1b 之后 games/daijia 的开局函数（以 main 上的实际名字为准，现在叫 engine::initial_state_with_random_seed）。

use sqlx::postgres::PgPoolOptions;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let yes = std::env::args().any(|a| a == "--yes");
    let pool = PgPoolOptions::new().max_connections(2).connect(&std::env::var("DATABASE_URL")?).await?;
    let mut tx = pool.begin().await?;
    let ids: Vec<(i64,)> = sqlx::query_as("SELECT player_id FROM saves WHERE game = 'daijia' FOR UPDATE").fetch_all(&mut *tx).await?;
    println!("代驾存档 {} 个", ids.len());
    if !yes { println!("加 --yes 才会写入"); return Ok(()); }
    for (pid,) in &ids {
        let data = server::engine::initial_state_with_random_seed();
        sqlx::query("UPDATE saves SET data = $2::jsonb, version = version + 1, updated_at = now() WHERE player_id = $1 AND game = 'daijia'")
            .bind(pid).bind(data.to_string()).execute(&mut *tx).await?;
    }
    let n = sqlx::query("UPDATE runs SET status = 'expired', settled_at = now() WHERE game = 'daijia' AND status = 'running'")
        .execute(&mut *tx).await?.rows_affected();
    println!("作废进行中的夜晚 {n} 个");
    tx.commit().await?;
    Ok(())
}
```

集成测试：建 3 个玩家、各写一个旧结构存档，运行重置，断言 `data` 能反序列化成新 `State`、`cumulative_earned`/`charges`/`tokens` 不变、`version` 加了 1。`server` crate 的 `[[bin]]` 注册。**这个工具我不运行**，上线时由负责人运行（任务 24 清单，先 `pg_dump` 备份 `saves` 和 `runs`）。

- [ ] **Step 4：全套检查，开 PR（M1）**

```bash
scripts/check.sh 2>&1 | tail -3        # check.sh: all steps passed
git push -u origin o2o/history-m1
gh pr create --base main --title "代驾历史线 M1：五章骨架、跳年、倒闭重来" --body-file /tmp/m1-pr.md
```

PR 描述：SIM_VERSION 59 → 60；配置哈希变化；客户端、服务端一起发版；删了什么（夺冠、降级、收购、救济）；任务 0 Step 3 三个数字的前后对照；`copy-scan --diff` 输出全文；快照体积实测；**合并后不要运行 `deploy/release.sh`，上线前走任务 24 的清单**。

---

## 里程碑 M2：对手和服务商合同（第 2、3 章）

M2 合并后，第 2 章有飞鸽的冲击和三条路，第 3 章有快马合同的全套机制；`aggregator` 运营手段已删，第 5 章暂时没有「接入万象」的入口（M3 补，这是 M2 到 M3 之间唯一的缺口，所以 M2 合并后若要发布，须确认负责人接受第 5 章暂缺合同）。

### Task 11：合同引擎：配置、状态、签约、签约成本

**Files:** 新建 `rules/contract.rs`、`tests/contract.rs`；改 `types.rs`（`ContractState`、`State.contracts`、`MorningCard::ContractNotice`、`ContractScore`）、`command.rs`（`SignContract`、`Terminate`）、`config/groups.rs`（`Contracts`）、`ledger.rs`（`CashCat::ContractFee`、`PlatformPayout`、`ContractPenalty`）、`rules/ops.rs`（删 `aggregator`）、`rules/cards.rs`（删 `aggregator` 卡，`CARDS` 长度 16 → 15）、`jump.rs`（补 `st.contracts.clear()`）。

- [ ] **Step 1：先写失败的测试**

```rust
// server/crates/daijia/tests/contract.rs
use daijia::command::{apply_command, Command};
use daijia::config::cfg;
use daijia::types::*;

fn st_at(ch: u32, y: u32, m: u8, d: u8) -> State {
    let mut st = new_state();
    st.ch = ch;
    st.date = city::calendar::ordinal(y, m, d).unwrap();
    st.cash = 200_000;
    st
}

#[test]
fn cannot_sign_before_the_platform_offers_it() {
    let mut st = st_at(2, 6, 7, 20);
    assert_eq!(apply_command(&mut st, &Command::SignContract { key: "kuaima".into() }), Err(CmdError::ContractUnavailable));
}

#[test]
fn signing_pays_the_first_tranche_and_the_deposit_not_the_whole_fee() {
    let mut st = st_at(2, 6, 8, 1);
    let def = daijia::rules::contract::def("kuaima").unwrap();
    let cash0 = st.cash;
    apply_command(&mut st, &Command::SignContract { key: "kuaima".into() }).unwrap();
    let first = (def.fixed_fee as f64 * def.tranches[0]).round() as i64;
    assert_eq!(cash0 - st.cash, first + def.deposit);
    assert_eq!(st.contracts.len(), 1);
}

#[test]
fn second_and_third_tranches_are_charged_on_schedule() {
    let mut st = st_at(2, 6, 8, 1);
    apply_command(&mut st, &Command::SignContract { key: "kuaima".into() }).unwrap();
    let def = daijia::rules::contract::def("kuaima").unwrap();
    let c0 = st.cash;
    for _ in 0..def.setup_nights { daijia::rules::contract::night_tick(&mut st); }
    assert_eq!(c0 - st.cash, (def.fixed_fee as f64 * def.tranches[1]).round() as i64);
    for _ in 0..(def.open_nights - def.setup_nights) { daijia::rules::contract::night_tick(&mut st); }
    assert_eq!(st.contracts[0].tranches_paid, 3);
}

#[test]
fn cannot_sign_without_cash_for_the_first_tranche_and_deposit() {
    let mut st = st_at(2, 6, 8, 1);
    st.cash = 100;
    assert_eq!(apply_command(&mut st, &Command::SignContract { key: "kuaima".into() }), Err(CmdError::NotEnoughCash));
}

#[test]
fn terminate_forfeits_the_deposit() {
    let mut st = st_at(2, 6, 8, 1);
    apply_command(&mut st, &Command::SignContract { key: "kuaima".into() }).unwrap();
    apply_command(&mut st, &Command::Terminate { key: "kuaima".into() }).unwrap();
    assert!(st.contracts.is_empty());
    assert!(st.ledger_has(CashCat::ContractPenalty));
}

#[test]
fn bankrupt_jump_terminates_contracts() {
    let mut st = st_at(2, 6, 8, 1);
    apply_command(&mut st, &Command::SignContract { key: "kuaima".into() }).unwrap();
    st.bankrupt = true;
    daijia::rules::jump::apply(&mut st, 2, true);
    assert!(st.contracts.is_empty());
}
```

- [ ] **Step 2：配置结构（快马、万象共用；万象独有项在任务 19 补）**

```rust
pub struct ContractDef {
    pub key: String,                 // kuaima / wanxiang
    pub name: String,
    /// 平台从这天起开放签约；章结束或合同终止后不能再签。
    pub offer_from: Ymd,
    pub offer_ch: u32,               // 0 基章号：只能在这一章签（万象第 5 章，快马第 3 章；快马合同可以带到第 4 章）
    pub fixed_fee: i64,              // 开城固定费总额
    pub tranches: [f64; 3],          // 三笔比例，和为 1
    pub setup_nights: u32,           // 第二笔：签约后第几晚（系统对接完成）
    pub open_nights: u32,            // 第三笔：签约后第几晚（开城）
    pub deposit: i64,                // 保证金
    pub deposit_topup_nights: u32,   // 被扣之后几晚内补足，否则暂停导流
    // 分账（每个平台单）：平台先扣附加费、司机分成按平台抽成之外的部分、平台抽成、系统每单费，剩下 T+1 到服务商
    pub attach_rate: f64,            // 附加费占车费比例
    pub platform_take: f64,          // 平台抽成占车费比例
    pub saas_per_order: f64,         // 每单系统费（元）
    pub commission_by_tier: [f64; 4],// 服务商佣金占车费比例，按考核档位 0..=3
    pub traffic_by_tier: [f64; 4],   // 平台导流：对全城散客需求的附加倍率，按档位
    pub fixed_per_night: i64,        // 每晚固定费（替代原 aggregator 的 +20）
    pub layers: u32,                 // 官司转单层数（替代原 aggregator 的 +1）
    // 不得招揽
    pub solicit_ops: Vec<String>,
    pub solicit_detect_p: f64,
    pub solicit_fine: i64,
    pub solicit_max: u32,            // 累计几次清退
}
pub struct Contracts { pub defs: Vec<ContractDef>, pub notice_nights: u32, pub rule_changes: Vec<RuleChange>, pub monthly: MonthlyCfg }
```

配置初值（快马；量级按规格 §3.2「量级小」，数字是设定值）：

```jsonc
"contracts": {
  "notice_nights": 3,
  "defs": [
    { "key": "kuaima", "name": "快马服务商合同",
      "offer_from": {"y": 6, "m": 7, "d": 28}, "offer_ch": 2,
      "fixed_fee": 30000, "tranches": [0.3, 0.5, 0.2], "setup_nights": 7, "open_nights": 14,
      "deposit": 8000, "deposit_topup_nights": 5,
      "attach_rate": 0.02, "platform_take": 0.20, "saas_per_order": 0.2,
      "commission_by_tier": [0.10, 0.08, 0.06, 0.04],
      "traffic_by_tier": [0.50, 0.35, 0.20, 0.05],
      "fixed_per_night": 20, "layers": 2,
      "solicit_ops": ["coupon", "ground", "referral", "member", "recall"],
      "solicit_detect_p": 0.10, "solicit_fine": 3000, "solicit_max": 3 }
  ]
}
```

数字依据：`platform_take` 0.20 取总编年里平台进城时的口径（20%，22% 为单一来源，不用）；`saas_per_order` 0.2 取合同结构里现行 SaaS 协议的「每完单 0.2 元」量级；`fixed_fee` 的三笔 30/50/20、保证金「扣了要补」、`deposit_topup_nights` 5（合同原型 5 个工作日）取自合同结构；佣金分档、导流分档、`fixed_per_night`、`solicit_*` 是设定值（总编年和合同资料里没有快马给服务商的比例，**待核**：见文末），任务 23 调。`layers` 2 保持原 `aggregator` 的多层转单语义。

- [ ] **Step 3：状态和引擎**

```rust
// types.rs
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ContractState {
    pub key: String,
    pub signed_date: u32,
    pub nights: u32,                 // 签约后第几晚
    pub tranches_paid: u8,
    pub deposit_held: i64,
    pub tier: u8,                    // 考核档位 0..=3，0 最好
    pub solicit_hits: u32,
    pub topup_due: Option<u32>,      // 保证金被扣后，必须在这个 day 之前补足
    pub month: MonthStat,            // 本月累计（考核用，任务 13）
    pub pending_notice: Option<u32>, // 规则单方改通知的 id，等答复（任务 14）
    pub notice_deadline: Option<u32>,
}
// State { pub contracts: Vec<ContractState> }
```

```rust
// rules/contract.rs
use crate::{config::{cfg, ContractDef}, types::*};
use crate::ledger::CashCat;

pub fn def(key: &str) -> Option<&'static ContractDef> { cfg().contracts.defs.iter().find(|d| d.key == key) }
pub fn signed<'a>(st: &'a State, key: &str) -> Option<&'a ContractState> { st.contracts.iter().find(|c| c.key == key) }

pub fn can_sign(st: &State, d: &ContractDef) -> Result<(), CmdError> {
    let from = city::calendar::ordinal(d.offer_from.y, d.offer_from.m, d.offer_from.d).unwrap();
    if st.date < from || st.ch > d.offer_ch + 1 { return Err(CmdError::ContractUnavailable); }
    if signed(st, &d.key).is_some() || st.contract_banned.contains(&d.key) { return Err(CmdError::ContractUnavailable); }
    let first = (d.fixed_fee as f64 * d.tranches[0]).round() as i64;
    if st.cash < first + d.deposit { return Err(CmdError::NotEnoughCash); }
    Ok(())
}

pub fn sign(st: &mut State, key: &str) -> Result<(), CmdError> {
    let d = def(key).ok_or(CmdError::ContractUnavailable)?;
    can_sign(st, d)?;
    let first = (d.fixed_fee as f64 * d.tranches[0]).round() as i64;
    st.record_day_cash(CashCat::ContractFee, -(first + d.deposit));
    st.contracts.push(ContractState { key: key.into(), signed_date: st.date, nights: 0, tranches_paid: 1,
        deposit_held: d.deposit, tier: 1, solicit_hits: 0, topup_due: None,
        month: Default::default(), pending_notice: None, notice_deadline: None });
    Ok(())
}

pub fn terminate(st: &mut State, key: &str) -> Result<(), CmdError> {
    let i = st.contracts.iter().position(|c| c.key == key).ok_or(CmdError::ContractUnavailable)?;
    let c = st.contracts.remove(i);
    // 退出不对等：保证金不退。保证金当初已从现金里扣走，这里只记一条流水说明去向，不再扣钱。
    st.record_ledger_note(CashCat::ContractPenalty, 0, format!("终止合同，保证金 {} 元不退", c.deposit_held));
    Ok(())
}

/// 每晚收工时调：付第二、三笔、保证金补足检查。
pub fn night_tick(st: &mut State) {
    for i in 0..st.contracts.len() {
        let d = def(&st.contracts[i].key).unwrap();
        st.contracts[i].nights += 1;
        let n = st.contracts[i].nights;
        for (k, at) in [(1usize, d.setup_nights), (2, d.open_nights)] {
            if n == at && st.contracts[i].tranches_paid as usize == k {
                let pay = (d.fixed_fee as f64 * d.tranches[k]).round() as i64;
                st.record_day_cash(CashCat::ContractFee, -pay);
                st.contracts[i].tranches_paid += 1;
            }
        }
    }
}
```

`record_ledger_note` 若不存在，用现有的夜报 `notes` 写一句（`summary.notes.push`）；`contract_banned: Vec<String>` 是被清退后本章不能再签的合同 key，`State` 加字段。`Command::SignContract { key }`、`Terminate { key }` 在 `command.rs` 里调这两个函数。`CmdError` 加 `ContractUnavailable`。

- [ ] **Step 4：替换 `aggregator` 的六个钩子（D7）**

| 原钩子 | 改成 |
|---|---|
| `spawn.rs:75` 需求倍率 `ef.aggregator_demand * war_bonus` | `contract::traffic_mult(st)`：每份有效合同（`tranches_paid >= 2` 且保证金没欠）加 `traffic_by_tier[tier]`，叠加后乘进需求；平台补贴期应对策略的 `war_bonus` 保留 |
| `night.rs:1766` 每晚固定费 +20 | `contract::fixed_per_night(st)` |
| `night.rs:1980`、`2397` 自有渠道占比 0.80 | 改按实际订单计：平台单（`o.platform == true`）计入 `total_channel_orders`，不计入 `own_orders`。`Order` 加 `platform: Option<u8>`（哪份合同导来的），导流需求生成时打标（`spawn.rs`） |
| `night.rs:2531` 转单层数 +1 | `1 + signed_layers(st)`：有已签合同时取最大的 `layers - 1` |
| `driver.rs:383` 导流抽成 | 平台单走任务 12 的分账，不再走这里；非平台单没有这一项 |
| `command.rs:429,1477` 开关 / 接入策略 | 删 |

`ops.fixed` 配置里的 `aggregator`、`ops.effects.aggregator_demand`、`ops.min_rate` 里相关项删；前端 `tables.ops` 里没有它了，运营页自动不再显示。`rules/alliance.rs` 注释里「万象入口由既有 ops["aggregator"] 控制」改掉。

- [ ] **Step 5：跑测试，提交**

```bash
cd server && cargo test -p daijia --test contract --test ledger
git commit -am "历史线 T11：合同引擎（签约、三笔付款、保证金、终止）；aggregator 换成合同"
```

---

### Task 12：分账先扣，T+1 到账

**Files:** 改 `night/driver.rs`（完单处，:365–400）、`rules/contract.rs`（`waterfall`）、`night.rs`（日结）、`ledger.rs`（`CashCat::PlatformPayout`）、`tests/contract.rs`。

- [ ] **Step 1：先写失败的测试**

```rust
#[test]
fn waterfall_deducts_attach_platform_take_and_saas_then_pays_commission_t_plus_1() {
    let d = daijia::rules::contract::def("kuaima").unwrap();
    let fare = 100.0;
    let w = daijia::rules::contract::waterfall(d, 1, fare);   // 档位 1
    assert!((w.attach - 2.0).abs() < 1e-9);
    assert!((w.platform - 20.0).abs() < 1e-9);
    assert!((w.saas - 0.2).abs() < 1e-9);
    assert!((w.commission - 8.0).abs() < 1e-9);
    assert!((w.driver - (100.0 - 2.0 - 20.0 - 0.2 - 8.0)).abs() < 1e-9, "司机拿平台先扣之后、佣金之外的部分");
}

#[test]
fn platform_order_commission_goes_to_receivable_due_tomorrow_not_cash() {
    // 跑一晚，有已签合同：当晚现金不含平台单佣金，应收里多一笔 due_day == day + 1
    let mut st = signed_kuaima_state();
    let r = daijia::night::run_night(&st, &Default::default(), 3, &[]);
    assert!(r.state.receivables.iter().any(|x| x.due_day == st.day + 1));
}
```

- [ ] **Step 2：实现**

```rust
pub struct Waterfall { pub attach: f64, pub platform: f64, pub saas: f64, pub commission: f64, pub driver: f64 }

pub fn waterfall(d: &ContractDef, tier: u8, fare: f64) -> Waterfall {
    let attach = fare * d.attach_rate;
    let platform = fare * d.platform_take;
    let saas = d.saas_per_order;
    let commission = fare * d.commission_by_tier[tier as usize];
    let driver = fare - attach - platform - saas - commission;
    Waterfall { attach, platform, saas, commission, driver }
}
```

`driver.rs` 完单处：`o.platform.is_some()` 时，司机收入取 `w.driver`，公司佣金取 `w.commission` 但**不进当晚现金**：`st.add_receivable(day + 1, commission)`，夜末「收回应收」（`collect_receivables(day + 1)`，现有的 `ar_collected` 路径）记成 `CashCat::PlatformPayout`（把现有的 `ArCollected` 按来源拆开：企业月结仍是 `ArCollected`，平台分账是 `PlatformPayout`；`Receivable` 加 `source: ReceivableSource { Enterprise, Platform }` 字段，ts-rs 重新导出）。附加费、平台抽成、系统费不是公司的钱也不是司机的钱，只在 `Night.stats` 的 `platform_taken` 里累计，复盘卡「平台拿走多少」的数据源（规格 §2.2「下挤」）。非平台单的公司收入计算保持原样。`ChapterStat` 加 `platform_taken: i64`、`platform_orders: u32`。

`cash_runway` 里的 `receivables` 回款节奏已经按 `due_day` 算，平台分账的 T+1 自然进去。

- [ ] **Step 3：跑测试，提交**

```bash
cd server && cargo test -p daijia --test contract --test receivables --test ledger
git commit -am "历史线 T12：平台单分账先扣，佣金 T+1 进应收"
```

守恒断言（`cash0 + flow.net() == cash`）必须继续成立：`PlatformPayout` 走 `record_night_cash`，跑 `cargo test -p daijia` 全套确认没有 `debug_assert` 触发。

---

### Task 13：月度考核卡

**Files:** 改 `types.rs`（`MonthStat`、`MorningCard::ContractScore`）、`rules/contract.rs`（`month_close`）、`night.rs`（完单、事故、投诉、日结处累计）、`config/groups.rs`（`MonthlyCfg`）、`tests/contract.rs`。

- [ ] **Step 1：配置和先写失败的测试**

```jsonc
"monthly": {
  // 五类考核，每类一个「达标」判定；达标数 → 档位。月份由日历决定（每月 1 日结算上个月）。
  "scale_min_daily_done": 25,          // 规模：日均平台单量
  "safety_max_accidents": 0,           // 安全：当月平台单上的事故件数
  "gov_min_manager_cover": 0.8,        // 治理：司管覆盖率
  "complaint_max_rate": 0.03,          // 客诉：当月平台单投诉率
  // compliance：当月没有被查到招揽
  "tier_by_passed": [3, 3, 2, 1, 0, 0],// 达标 0..=5 项对应的档位（0 最好）
  "heavy_accident_expels": true        // 平台单上发生重事故（伤人）：当场清退
}
```

```rust
#[test]
fn month_close_passes_five_categories_into_a_tier() {
    let mut st = signed_kuaima_state();
    let c = &mut st.contracts[0];
    c.month = MonthStat { nights: 30, done: 900, accidents: 0, orders: 900, complaints: 10, solicit_hits: 0 };
    st.staff.managers = 3; st.drivers = drivers(12);          // 覆盖 3*span ≥ 12 × 0.8
    let card = daijia::rules::contract::month_close(&mut st, "kuaima");
    assert_eq!(card.passed, 5);
    assert_eq!(st.contracts[0].tier, 0);
}

#[test]
fn heavy_accident_on_a_platform_order_expels_the_provider() {
    let mut st = signed_kuaima_state();
    daijia::rules::contract::on_heavy_accident(&mut st, "kuaima");
    assert!(st.contracts.is_empty());
    assert!(st.contract_banned.contains(&"kuaima".to_string()));
}

#[test]
fn month_rolls_on_the_calendar_not_every_30_nights() {
    // 2/6/8/31 收工 → 9/1：触发上月结算
    let mut st = signed_kuaima_state();
    st.date = city::calendar::ordinal(6, 8, 31).unwrap();
    assert!(daijia::rules::contract::month_boundary(&st, st.date + 1));
}
```

- [ ] **Step 2：实现**

```rust
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct MonthStat { pub nights: u32, pub done: u32, pub orders: u32, pub accidents: u32, pub complaints: u32, pub solicit_hits: u32 }

pub struct ScoreCard { pub key: String, pub passed: u8, pub items: [bool; 5], pub tier_before: u8, pub tier_after: u8 }

/// 日期跨月：把 n 和 n-1 的 DayInfo 月份比较。
pub fn month_boundary(st: &State, new_date: u32) -> bool {
    city::calendar::day(new_date, st.map_seed).month != city::calendar::day(new_date - 1, st.map_seed).month
}

pub fn month_close(st: &mut State, key: &str) -> ScoreCard {
    let m = &cfg().contracts.monthly;
    let cover = st.manager_cover() as f64 / st.drivers.len().max(1) as f64;
    let c = st.contracts.iter_mut().find(|c| c.key == key).unwrap();
    let nights = c.month.nights.max(1) as f64;
    let items = [
        c.month.done as f64 / nights >= m.scale_min_daily_done,
        c.month.accidents <= m.safety_max_accidents,
        cover >= m.gov_min_manager_cover,
        c.month.orders == 0 || (c.month.complaints as f64 / c.month.orders as f64) <= m.complaint_max_rate,
        c.month.solicit_hits == 0,
    ];
    let passed = items.iter().filter(|x| **x).count() as u8;
    let before = c.tier;
    c.tier = m.tier_by_passed[passed as usize];
    c.month = Default::default();
    ScoreCard { key: key.into(), passed, items, tier_before: before, tier_after: c.tier }
}

/// 平台单上的重事故：当场清退，本章不能再签。
pub fn on_heavy_accident(st: &mut State, key: &str) {
    if !cfg().contracts.monthly.heavy_accident_expels { return; }
    st.contracts.retain(|c| c.key != key);
    st.contract_banned.push(key.to_string());
}
```

`night.rs` 日结：每份合同的 `month.nights += 1`、`done += 平台单完单数`、`orders += 平台单数`、`accidents`（事故结算处：事故订单 `o.platform == Some(i)` 时累计；重事故调 `on_heavy_accident`）、`complaints`（投诉生成处同理）；`date + 1` 跨月时对每份合同 `month_close`，把 `MorningCard::ContractScore { key, passed, items, tier_before, tier_after }` 插入明早晨间卡队首。「目标提前一周下发」：每月 24 日（`DayInfo.day == 24`，配置 `monthly.target_notice_day`）推一张只读的 `ContractNotice` 型提示，写下一个月的五项目标（任务 14 的通知卡样式复用），玩家有一周准备，初值 24；校验 `1..=28`。

- [ ] **Step 3：跑测试，提交**

```bash
cd server && cargo test -p daijia --test contract
git commit -am "历史线 T13：月度考核卡，五类达标定档，重事故清退"
```

---

### Task 14：规则单方改、不得招揽

**Files:** 改 `rules/contract.rs`（`push_due_notices`、`answer_notice`、`solicit_check`）、`types.rs`（`MorningCard::ContractNotice`）、`command.rs`（`AnswerNotice`）、`night.rs`、`config`（`rule_changes`）；`jump.rs`（`ContractRule` 事件）；`tests/contract.rs`。

- [ ] **Step 1：配置和先写失败的测试**

```jsonc
"rule_changes": [
  // 平台只通知不商量。到 date 当天推一张通知卡；notice_nights 晚没答复视为接受；拒绝 = 解约（保证金不退）。
  // era：邮件原文（时代的声音），用【】框起来。effect 是接受后的变化。
  { "id": 1, "contract": "kuaima", "date": {"y": 6, "m": 9, "d": 4},
    "era": "【合作伙伴佣金规则调整通知】自下月起，月度考核提高规模目标。如有异议，请于三个工作日内书面反馈，逾期视为接受。",
    "effect": { "scale_min_daily_done_add": 5 } }
]
```

`ContractRule` 跳年事件：江城八年三月的那封邮件发生在第 3 → 4 章跳年里，玩家不能操作，`JumpKind::ContractRule` 直接生效：`effect.commission_shift = -0.02`（佣金比例少 2 个点，试写稿「比例比上一年少 2 个点」），并给报告加一行「佣金比例」。`JumpKind` 加这个变体、`JumpEvent` 加 `contract: Option<String>`。

```rust
#[test]
fn notice_card_is_pushed_on_its_date_and_auto_accepted_after_3_nights() {
    let mut st = signed_kuaima_state();
    st.date = city::calendar::ordinal(6, 9, 4).unwrap();
    daijia::rules::contract::push_due_notices(&mut st);
    assert!(matches!(st.morning_q.first(), Some(MorningCard::ContractNotice { id: 1, .. })));
    for _ in 0..cfg().contracts.notice_nights { daijia::rules::contract::notice_tick(&mut st); }
    assert_eq!(st.contracts[0].pending_notice, None, "没答复就是接受");
    assert_eq!(st.contract_effects(0).scale_add, 5);
}

#[test]
fn refusing_the_notice_terminates_the_contract() {
    let mut st = signed_kuaima_state();
    st.date = city::calendar::ordinal(6, 9, 4).unwrap();
    daijia::rules::contract::push_due_notices(&mut st);
    apply_command(&mut st, &Command::AnswerNotice { accept: false }).unwrap();
    assert!(st.contracts.is_empty());
}

#[test]
fn soliciting_ops_while_signed_can_be_caught_and_three_catches_expel() {
    let mut st = signed_kuaima_state();
    st.ops.insert("coupon".into(), true);
    let mut rng = simcore::rng::Rng::new(1);
    let mut caught = 0;
    for _ in 0..200 { if daijia::rules::contract::solicit_check(&mut st, &mut rng) { caught += 1; } if st.contracts.is_empty() { break; } }
    assert!(caught >= 1);
    assert!(st.contracts.is_empty(), "累计 solicit_max 次清退");
}

#[test]
fn no_solicit_ops_no_risk() {
    let mut st = signed_kuaima_state();
    let mut rng = simcore::rng::Rng::new(1);
    for _ in 0..200 { assert!(!daijia::rules::contract::solicit_check(&mut st, &mut rng)); }
}
```

- [ ] **Step 2：实现**

`solicit_check`：每份已签合同，若 `solicit_ops` 里有开着的运营手段，以 `solicit_detect_p` 摇一次（用夜间 rng，位置固定在日结里，**加在随机数流的末尾**，减少对现有序列的扰动）；命中：`solicit_hits += 1`、`month.solicit_hits += 1`、现金 `−solicit_fine`（`CashCat::ContractPenalty`）、夜报一句；`solicit_hits >= solicit_max` 清退。和自有渠道占比的冲突是玩家要权衡的：开着 `member`、`recall`（第 5 章才开放）、`coupon`、`ground`、`referral`（第 1 章开放）能拉老客，但被查到有罚款和考核惩罚；不开就守约，自有渠道占比靠签约商户（`partner_*` 不在 `solicit_ops` 里，它们是商户渠道，不是平台用户）。

`push_due_notices`：日结后遍历 `rule_changes`，`date == st.date` 且合同已签：插 `ContractNotice { id }` 到晨间队首，设 `pending_notice`、`notice_deadline = st.day + notice_nights`。`notice_tick`：夜末 `st.day >= notice_deadline` 且 `pending_notice.is_some()`：按接受处理。`AnswerNotice { accept }`：接受则把 `effect` 记进 `ContractState.applied_rules: Vec<u32>`（考核计算时叠加），拒绝则 `terminate`。时代事件当天（`ContractNotice` 在队首）`can_batch` 返回 false（客户端 `save.ts:batchContinues` 读 `morningQ.length > 0` 已经覆盖；加测试）。

- [ ] **Step 3：跑测试，提交**

```bash
cd server && cargo test -p daijia --test contract --test jump
git commit -am "历史线 T14：规则单方改通知卡，不得招揽检查，跳年里的佣金调整"
```

---

### Task 15：第 2 章：飞鸽冲击、三条路

**Files:** 改 `config/games/daijia.jsonc`、`command.rs`（`MorningCard::Fork` 型事件？用现有的 `Pool`/事件卡机制，见下）、`types.rs`、`tests/wave.rs`。

第 2 章的内容：飞鸽的市场台阶（任务 6 已有）、共享订单（结盟，任务 6 已按章解锁）、「三条路」的拍板。

- [ ] **Step 1：三条路是第 2 章第一天的一张拍板卡**

`MorningCard::Chapter2Fork`（不新造机制，三个选项各对应现有命令的效果）：

| 选项 | 效果（全部读配置 `chapter_events.fork`） | 对应现有机制 |
|---|---|---|
| 自己做 App | 付 `app_cost`（设定 30000，试写稿 30 万按比例）；买到后 `app_demand_mult` 抵消一部分飞鸽的散客倍率；钱不够这个选项不可选（`NotEnoughCash`） | 新增一个一次性开关 `st.own_app: bool`，在 `market_walkin_mult` 里 `max(m, m + app_recover)` |
| 接共享订单 | 直接开通结盟资格（`alliance_unlocked` 已按章），并送一个同城盟友（`FormAlliance` 的第一次免门槛） | 现有 `alliance` |
| 守住商户和老客 | 开通 `partner_food`/`partner_night` 的第一次免费签约（现有的签约费 `ops.fixed`，首月减免） | 现有 `ops` |

三选一，可以多选（有钱就可以都做），第 2 章第一天出现，之后不再出。卡的文字（narrator 白描三段，每段一个成本数字）按任务 9 的规矩写，进 `chapter_events.fork.text`。

```rust
#[test]
fn chapter2_fork_app_option_needs_cash_and_softens_feige() {
    let mut st = chapter2_first_day();
    st.cash = 100;
    assert_eq!(apply_card(&mut st, &MorningCard::Chapter2Fork, 0), Err(CmdError::NotEnoughCash));
    st.cash = 100_000;
    let before = daijia::rules::platform::market_walkin_mult(&st);
    apply_card(&mut st, &MorningCard::Chapter2Fork, 0).unwrap();
    assert!(daijia::rules::platform::market_walkin_mult(&st) > before);
}
```

- [ ] **Step 2：被挖走的司机进复盘**

任务 3 已加 `stat.poached`；第 2 章复盘卡展示它。飞鸽挖人用 `market_poach_p`（任务 6）。事件文字：被挖走时夜报写一句「{司机名}穿上了飞鸽的蓝马甲」（narrator，白描，一句；司机名取自 `st.drivers`，不是占位符，是代码里 `format!` 带入的运行时值，文案模板进配置 `narrative.narrator.poach_feige`）。

- [ ] **Step 3：跑测试，提交**

```bash
cd server && cargo test -p daijia --test wave && cargo test -p daijia -- --skip golden
git commit -am "历史线 T15：第 2 章三条路拍板卡，被挖走的司机计数"
```

---

### Task 16：第 3 章：快马、飞鸽回击、筛司机

**Files:** 改 `config/games/daijia.jsonc`、`rules/contract.rs`、`night.rs`、`tests/contract.rs`、`tests/wave.rs`。

- [ ] **Step 1：筛司机（签约时发生一次）**

快马签约前先筛一遍：按配置 `contracts.defs[].screen`（`min_age`、`min_years`、`reject_tattoo`）。游戏里司机没有年龄、驾龄、纹身字段，**不新加字段**，用确定性哈希从 `driver.id` 和 `map_seed` 派生三项（`fnv1a64(id, seed, salt)`），派生规则写进配置 `screen.reject_ratio`（设定值 0.19，试写稿 47 个筛掉 9 个）：签约时按 `reject_ratio` 比例标记「被快马筛掉」的司机（不能接平台单，仍可接夜鹰自己的电话单），人选按哈希排序取前几个，确定性。事件文字写一条：被筛的司机里最早入职的一位的名字和一句话（narrator）。测试：筛掉的比例落在 `ceil/floor(n × 0.19)`；同一存档同一结果；被筛掉的司机不接平台单（派单时 `o.platform.is_some() && driver.screened` 跳过）。`Driver` 加 `screened: bool`（无 serde default，D10）。

- [ ] **Step 2：飞鸽回击的免单周三**

快马波窗口内，8 月起每周三（`DayInfo.weekday == 2`）是飞鸽「全城免单」夜：当晚全城需求 ×`feige_free_night_mult`（设定值 3.0，试写稿「周三是平时的三倍」），夜鹰代管的快马司机当晚完单数上升自然来自需求；公司自己的电话单这些夜晚被分流（`walkin_mult` 额外 ×0.6）。配置：`platform.waves[kuaima].event_days: [{ "weekday": 2, "from": {6,8,1}, "to": {6,9,30}, "dem": 3.0, "walkin": 0.6, "headline": "feige_free_day" }]`，`calendar::react` 之外，在 `spawn.rs` 需求倍率处读（`platform::event_day_mult(st)`）。时代事件当天不让快进（测试）。

- [ ] **Step 3：停补和飞鸽裁员**

快马波 `ebb` 日（6/10/1）进入 `Ebb`：散客倍率按 `walkin_mult_after`，导流倍率降到 `traffic_by_tier` 的 0.5（`ContractDef.ebb_traffic_k`，设定值 0.5）。飞鸽的市场台阶在 6/11/15 回升（任务 6 已有）。头条文字属任务 17。

- [ ] **Step 4：测试，提交**

```bash
cd server && cargo test -p daijia --test contract --test wave
git commit -am "历史线 T16：快马筛司机、飞鸽免单周三、停补"
```

---

### Task 17：前端：合同页、考核卡、通知卡、头条栏、纪年头条

**Files:** 新建 `apps/web/src/games/daijia/core/day/contractView.ts`、`screens/contract.ts`、`hud/headlineBar.ts`；改 `core/day/morningView.ts`（`ContractNotice`、`ContractScore`、`PlatformWar` 新文案）、`screens/manage.ts`（运营页加「合同」入口）、`config/games/daijia.jsonc`（`era` 头条表 `headlines`）；小游戏同步；测试 `apps/web/tests/contract-view.test.ts`。

- [ ] **Step 1：头条表（纪年里的当天头条）**

```jsonc
"headlines": [
  // era：时代的声音，用【】框起来，照它们自己的腔调写，可以有感叹号；从不提夜鹰。date 当天的晨报头条栏显示；同一天多条按顺序。
  { "date": {"y": 2, "m": 5, "d": 1}, "era": "【江城晚报】五月一日起，醉酒驾车按危险驾驶罪论处" },
  { "date": {"y": 5, "m": 1, "d": 1}, "era": "【江城晚报】飞鸽代驾登陆江城：手机一键叫代驾，十公里只要三十九元" },
  { "date": {"y": 6, "m": 7, "d": 28}, "era": "【江城晚报 · 头版】快马代驾今日登陆江城：全民首单免费，每单最高三百万保障，「喝了酒，人和车都平安到家」" },
  { "date": {"y": 6, "m": 8, "d": 3}, "era": "【江城晚报】飞鸽宣布投入一亿元：八月每周三全城免单" },
  { "date": {"y": 6, "m": 11, "d": 15}, "era": "【江城晚报】飞鸽代驾宣布组织优化，裁员两成" }
]
```

M2 只写第 1–3 章的头条；第 4、5 章在任务 20。头条文字来自试写稿，**逐条换成脱敏后的架空版本核对**（试写稿本身已架空；任务 9 的行业常识扫描对 `era` 同样跑）。校验：`date` 在某章窗口内或跳年事件里；同一日期不超过 3 条。

- [ ] **Step 2：头条栏**

`headlineBar.ts`：读 `snap.headlines`（`day_info_json` 增加 `headlines: string[]`，由 `daijia::calendar::day_info` 从配置按 `st.date` 查）；白天面板和晨报卡顶部一条，只显示当天有头条的日子；没有头条的日子不占位。

- [ ] **Step 3：合同页**

`screens/contract.ts`：每份合同一块——未开放时灰（显示「{日期}起开放」，日期用 `formatJiangchengDate`）；开放时显示条款摘要（固定费分三笔、保证金、分账顺序、考核五项、不得招揽的违约后果，文字来自配置的 `contracts.defs[].summary`，一条一行，narrator 的白描）和「签约」按钮（现金不够置灰并写差多少）；已签时显示当前档位、本月累计五项进度、保证金、下一笔付款日，和「终止合同」按钮（二次确认：保证金不退）。「平台拿走多少、司机拿到多少、公司剩多少」三个数放在复盘卡（`stat.platformTaken` 等，任务 12）。

- [ ] **Step 4：测试，提交**

```bash
(cd apps/web && npx tsc --noEmit && npx vitest run)
node scripts/narrative-lint.mjs && node scripts/copy-scan.mjs --diff origin/main > /tmp/m2-copy-scan.txt
git commit -am "历史线 T17：合同页、考核卡和通知卡、头条栏"
```

- [ ] **Step 5：M2 的版本和 PR**

`SIM_VERSION` 60 → 61，黄金用例重录（第 1 个里程碑已经是 60，每个里程碑的 PR 各加一）；`scripts/check.sh` 全绿；PR 描述贴 `copy-scan --diff`、本里程碑新增的 `CashCat`、被删的 `aggregator` 六个钩子的 `grep` 为零证明。**不运行 `deploy/release.sh`。**

---

## 里程碑 M3：第 4、5 章机制和跳年事件

### Task 18：第 4 章：固定日期的事故、保险合同、慰问金

**Files:** 改 `config/games/daijia.jsonc`（`chapter_events`、`insurance`）、`rules/accident.rs`、`night.rs`（保险计费、日结）、`command.rs`（`ToggleIns` 改 `SetInsurance`）、`types.rs`、`rules/contract.rs`（保险合同按 `contracts` 同一套？不，保险是独立的小模块 `rules/insurance.rs`）；新建 `rules/insurance.rs`、`tests/insurance.rs`、`tests/chapter4.rs`。

- [ ] **Step 1：固定日期的全城事故（规格 §11 倾向固定日期）**

第 4 章里江城九年 9 月 12 日凌晨（配置 `chapter_events.fatal: {"date": {"y": 9, "m": 9, "d": 12}}`）：快马平台上一名司机骑电动车赶去接单的路上被撞身亡。这是**全城的大事，不是夜鹰自己的事故**（夜鹰自己的事故走现有 `accident` 随机机制）。效果：当晚结算后插入一张拍板卡 `MorningCard::Condolence`，选项（读配置 `chapter_events.fatal.options`，成本和效果都是设定值）：

| 选项 | 成本 | 效果 |
|---|---|---|
| 给家属慰问金 | `condolence_amount`（初值 8000，试写稿 8 万按比例） | 全员士气 +`morale_gain`；口碑不变 |
| 按平台保险流程走 | 0 | 全员士气 −`morale_loss`；`paper_mentions` 不变 |
| 给全体司机加意外险 | 一份一个月的按人包月 × 司机数 | 同「保险」的包月选项开启（见 Step 2） |

时代的声音：当天头条（任务 20 补）。夜鹰这一层的事件文字是白描：一个物件、一句原话（试写稿：白板上还写着陈卫东的名字）。**文案里不出现真实地名、品牌名和案件年份（`narrative-lint` 的真实名单扫描兜底）**；快马的「居间关系」说法作为 `era` 引用。

- [ ] **Step 2：保险（D8 第 10 条，缩小版）**

现有：`ins_per_order: bool` + `economy.ins_per_order`（每单扣司机的单次险）。改成：

```rust
pub enum InsPlan { None, PerOrder, MonthlyPerHead }
// State { pub ins_plan: InsPlan, pub ins_strikes: BTreeMap<u32, u32> /*司机 id → 出险次数*/, pub ins_claims_month: i64, pub ins_premium_month: i64, pub ins_bad_months: u32, pub ins_dropped: bool }
```

配置：

```jsonc
"insurance": {
  "per_order": 3,                    // 按单：每单元（现有 economy.ins_per_order）
  "monthly_per_head": 120,           // 按人包月：每人每月元（试写稿 120）
  "max_strikes": 2,                  // 同一司机出险 2 次不再承保
  "bad_ratio": 2.0,                  // 当月赔付 / 保费 > 2.0 算赔付率过高
  "bad_months_drop": 3,              // 连续 3 个月过高，保险方解约
  "excluded": ["private_settle"]     // 免责：私了不赔
}
```

`Command::SetInsurance { plan }` 替换 `ToggleIns`（`ins_per_order` 字段、`economy.ins_per_order` 配置项删，`insPerOrder` 在 `tables_json` 里换成 `insurance` 对象）。事故赔付（`accident::settle`）：`ins_plan != None` 且该司机 `ins_strikes < max_strikes` 且保险没解约时，「代驾责任险」那一层赔，否则为 0（公司自掏）；理赔后 `ins_strikes[driver] += 1`；「私了」（现有 `scratch` 拍板选项里的私了/息事宁人路径）不赔：理赔金额记 `ins_claims_month` 之外，直接公司付。每月边界（和合同月度同一个 `month_boundary`）：`ratio = claims / premium`，`> bad_ratio` 则 `ins_bad_months += 1` 否则清零；`>= bad_months_drop`：`ins_dropped = true`（本局后面买不了，除非跳年——跳年把 `ins_dropped` 清掉：保险方换了一家）。**只做「私了不赔」一项免责**：「超时超距不赔」「30 分钟内报案」依赖事故没有的时长和距离字段，不做（见 D8 第 10 条理由）。

```rust
#[test]
fn second_claim_for_the_same_driver_is_not_covered() { … }
#[test]
fn three_bad_months_in_a_row_drop_the_insurer() { … }
#[test]
fn private_settlement_is_never_covered() { … }
```

每个测试写完整用例（构造状态、调 `accident::settle`、断言赔付分层），不省略。

- [ ] **Step 3：测试，提交**

```bash
cd server && cargo test -p daijia --test insurance --test chapter4 --test accident
git commit -am "历史线 T18：第 4 章固定日期事故和慰问金；保险按单/按人包月、出险两次不保、赔付率解约"
```

### Task 19：第 5 章：万象合同

**Files:** 改 `config/games/daijia.jsonc`（`contracts.defs` 加万象、`rule_changes`、`delist`）、`rules/contract.rs`、`rules/accident.rs`、`night.rs`、`command.rs`、`types.rs`、`tests/contract.rs`。

万象合同在引擎里是同一套，数据量级大；独有的四条机制：

- [ ] **Step 1：配置（初值，设定值；量级按规格「量级大」，数字为快马的 4 倍左右）**

```jsonc
{ "key": "wanxiang", "name": "万象服务商合同",
  "offer_from": {"y": 15, "m": 4, "d": 1}, "offer_ch": 4,
  "fixed_fee": 120000, "tranches": [0.3, 0.5, 0.2], "setup_nights": 10, "open_nights": 20,
  "deposit": 30000, "deposit_topup_nights": 5,
  "attach_rate": 0.02, "platform_take": 0.18, "saas_per_order": 0.2,
  "commission_by_tier": [0.09, 0.07, 0.05, 0.03],
  "traffic_by_tier": [0.60, 0.45, 0.30, 0.10],
  "fixed_per_night": 30, "layers": 2,
  "solicit_ops": ["coupon", "ground", "referral", "member", "recall"],
  "solicit_detect_p": 0.12, "solicit_fine": 8000, "solicit_max": 3,
  "ar_nights": 30, "bad_debt_rate": 0.03,
  "subsidy_account": { "min_balance": 0, "daily_burn_per_order": 4, "fee_discount_per_10k": 0.005, "fee_discount_max": 0.04 },
  "advance_pay": { "recoup_markup": 1.2 },
  "delist": { "date": {"y": 15, "m": 7, "d": 10}, "notice_nights": 20, "negotiate_cost": 15000, "negotiate_p": 0.5 }
}
```

`platform_take` 0.18（万象是聚合入口，抽成上限量级取总编年里聚合抽成「上限 27%、信息服务费 9%」的下方，设定值；**代驾聚合的服务费未查到**，写进文末「待核」）。

- [ ] **Step 2：坏账账期（第 3 条）**

万象平台单的佣金应收 `due_day = day + ar_nights`（30），不是 T+1。到期时 `bad_debt_rate` 比例核销（`CashCat::PlatformPayout` 只记实收），核销部分进复盘「坏账」一行（`stat.bad_debt`）。账期内的钱算应收不算现金：`cash_runway` 已按 `due_day` 算回款节奏（现有逻辑），复盘卡「现金能撑几晚」自然反映。

```rust
#[test]
fn wanxiang_commission_is_due_in_30_nights_and_a_share_goes_bad() { … }
```

- [ ] **Step 3：补贴账户（第 7 条）**

`ContractState.subsidy_balance: i64`。命令 `TopUpSubsidy { amount }`（现金 → 账户）。平台补贴订单（导流单里被补贴的部分，`traffic_by_tier` 的一半视为补贴单）每单按 `daily_burn_per_order` 从账户扣；余额为 0 时 `traffic_by_tier` 的补贴部分归零（平台停发）。账户里累计充值每满 1 万换 `fee_discount_per_10k` 的服务费折扣（`attach_rate` 下降，封顶 `fee_discount_max`）。三条测试：余额耗尽导流量下降；充值换折扣；`TopUpSubsidy` 现金不够返回 `NotEnoughCash`。

- [ ] **Step 4：先行赔付再追偿（第 9 条）**

万象平台单上的事故赔付和投诉赔付：平台先赔客人，当晚公司不掏钱（`accident::settle` 对 `o.platform == Some(wanxiang)` 的订单，公司自掏部分为 0，记 `ContractState.advance_owed += amount`）；下一次分账（任务 12 的 T+1/账期到账日）从佣金里扣 `advance_owed × recoup_markup`，扣不够的留到下次。`stat.accident_paid` 仍按「追偿扣款」累计（这才是公司的真实成本）。复盘卡「平台拿走」一行把追偿扣款计入。测试：先赔后追偿的差额等于 `markup`；佣金不够扣时留账。

- [ ] **Step 5：平台单方下线（第 6 条）**

`delist.date` 当天推 `MorningCard::ContractNotice` 型通知（文字 `era`：「提前 20 日通知，不视为违约」的格式邮件）；`notice_nights`（20）晚后合同终止，`contract_banned`。玩家可以选「协商」：付 `negotiate_cost`，以 `negotiate_p` 概率撤销（用 `day_rng(day)` 派生的确定性随机数，不进夜间随机流）；选「接受」则 20 晚后终止。固定日期，不随机。测试：不答复 20 晚后终止；协商成功撤销、失败仍终止且钱不退。

- [ ] **Step 6：测试，提交**

```bash
cd server && cargo test -p daijia --test contract
git commit -am "历史线 T19：万象合同（大额签约、坏账账期、补贴账户、先赔追偿、单方下线）"
```

### Task 20：跳年事件、第 4、5 章头条、大事记页

**Files:** 改 `config/games/daijia.jsonc`（`headlines` 补第 4、5 章，`chapter_events`）、`jump.rs`、`screens/chronicle.ts`（新）、`morningView.ts`；`tests/jump.rs`。

- [ ] **Step 1：跳年事件（疫情等）数据核对**

`jumps[3].events`（第 4 → 5 章）已在任务 5 写了初值，这里按史料核对每一项并补 `label` 文案：停摆周数（试写稿「两个多月」→10 周）、跑腿抽调（60 人走、41 人回，取 0.7）、共享后台停服（`AllyDissolve`，结算款提不出：加一条 `CashDelta`，量级 −5000，试写稿 1.2 万按比例）。**资料里没有的不编**：总编年 A0 写明疫情期夜间餐饮停摆对代驾的冲击「未查到可靠的全国数字」，所以停摆周数 10 是试写稿的设定值，不是史料数字，在配置注释里写明；这一条记入文末「待核」。

- [ ] **Step 2：第 4、5 章头条**

补：第 4 章快马联合保险公司推出司机保障计划（试写稿头条）、事故当天无头条（时代的声音里没有这一天，事件是夜鹰这一层的）；第 5 章本地平台开城（每单补贴 20 元、内环一小时 38 元）、万象开放服务商入驻（试写稿头条）。抽成、补贴、起步价的数字全部从配置读，`era` 文案里的数字和配置一致（任务 21 核对）。

- [ ] **Step 3：大事记页**

通关（第 5 章 `ReviewAck` 之后进入自由经营前）出一页「江城 O2O 大事记」：`chronicle.ts` 读配置 `chronicle: { "title": "【江城晚报 · 年终特刊】江城 O2O 十五年…", "lines": […], "note": "特刊一共四个版面，没有出现夜鹰代驾。", "object": "…" }`，前四行是平台的里程碑（醉驾入刑、飞鸽登陆、快马进城、万象开放服务商、价格行为规则施行），夜鹰不在上面；`note` 是白描一句；`object` 是最后一行物件细节（试写稿「一个细节」：白板背面写着万象这个月的五项考核指标，每项后面画了一个空方框；正面还留着没擦干净的一格）。白板上那一格的内容进配置，不写进代码。放在 `jumps[4]` 的跳年页之前（`review` → `chronicle` → `jump`）：`DayScreen` 加 `{ k: "chronicle" }`，条件是 `st.ch == 5 && st.jumpReport.fromCh == 4`，用一个 `chronicleSeen` 标记（`State` 里不加，客户端会话内变量即可，刷新后跳过）。

- [ ] **Step 4：测试，提交**

```bash
cd server && cargo test -p daijia --test jump && (cd ../apps/web && npx vitest run)
git commit -am "历史线 T20：跳年事件核对、第 4/5 章头条、大事记页"
```

### Task 21：全量文案和行业常识核对

**Files:** `config/games/daijia.jsonc`（全部 narrator 和 era 文案）、`scripts/narrative-lint.mjs` 的路径表。

- [ ] **Step 1：补齐未写的文案**

清单（grep 配置里值为空字符串、或含「（任务 … 填）」的）：

```bash
grep -n '（任务' config/games/daijia.jsonc       # 应为 0 行
grep -n '"era": ""\|"text": ""\|"intro": ""' config/games/daijia.jsonc   # 应为 0 行
```

覆盖：合同条款摘要（`summary`，每份合同 6–8 条）、通知卡、考核卡的「原因」一栏文字（短句，一句一个原因，带数字）、第 2 章三条路卡、慰问金卡、事故当晚的白描、保险相关提示、复盘卡每项指标一句话（`METRIC.d` 里现有文案按刘韧体复核，去掉口号和感叹）、倒闭屏和跳年页的固定文字、「现有游戏里把『叫车入口』改成『叫代驾的入口』」（`rules/ops.rs` 里的运营说明、`platform.rs` 的头条，旧的万象邀请文案 `command.rs:439`、`platform.rs:178–190` 已随多轮机制删除或改读配置）。

- [ ] **Step 2：脚本和人工两遍**

```bash
node scripts/narrative-lint.mjs && node --test scripts/narrative-lint.test.mjs
grep -rn '叫车入口' server apps config docs/superpowers --include='*.rs' --include='*.ts' --include='*.jsonc'   # 0（规格文件里的引用除外）
node scripts/copy-scan.mjs && node scripts/copy-scan.mjs --diff origin/main > /tmp/m3-copy-scan.txt
```

人工清单同任务 9 Step 5 的六项，再加：
- [ ] 每份 `era` 引用都被 `【】` 或「」整段框住，叙述者没有接话、没有附和、没有嘲讽
- [ ] 时代的声音里没有提夜鹰（头条、公告抬头是「各位合作伙伴」）
- [ ] 平台对玩家的决定写成原文通知，带时长或发送时间这类细节
- [ ] 旁白里的每个数字要么是占位符，要么等于配置里的设定值（逐条对照，写进 PR）
- [ ] 没有真实公司名、地区名、合同编号、日期；金额只用量级

- [ ] **Step 3：提交，开 PR（M3）**

SIM_VERSION 61 → 62，黄金用例重录，`check.sh` 全绿；PR 描述贴 `copy-scan --diff`。

```bash
git commit -am "历史线 T21：全量叙事文案、行业常识核对"
```

---

## 里程碑 M4：平衡

### Task 22：`sim_balance` 改按章跑

**Files:** 重写 `server/crates/daijia/src/bin/sim_balance.rs`；改 `config/games/daijia.jsonc`（`chapters.targets`）、`config/groups.rs`（`Targets`）；新建 `server/crates/daijia/src/bin/sim_balance/bots.rs`（机器人策略拆出来）。

现有 `sim_balance` 926 行：前 40 晚的成长线检查（BUFF 中位数晚、司管、8 人车队）、长局的万象补贴战检查（回撤、第 3 轮份额、「不建护城河」和「一律跟着烧」两种机器人）。这些检查围绕旧的阶段目标和多轮补贴战，两者都已删除，所以整个 bin 重写；机器人的招人、装备、培训、价格、返佣策略（`run_seed_range` 里的白天经营段，约 :170–300）原样搬进 `bots.rs`，只改与 `st.ch`、`NightEnd::Rescue`、`share_rank1_weeks`、`giant_week` 相关的判断。

- [ ] **Step 1：目标区间进配置（D13，待确认 #8）**

```jsonc
"targets": {
  "seeds": 500, "holdout_seeds": [501, 1000],
  "default_bankrupt_max": [0.10, 0.10, 0.25, 0.25, 0.25],     // 每章，Default 机器人
  "careless_bankrupt_min_ch1": 0.20, "careless_cum_bankrupt_min_ch3": 0.60,
  "goal_rate": [0.35, 0.70],
  "contract_vs_none_cash_ratio": [0.7, 1.4],
  "carry_min_driver_ratio": 0.55,
  "clear_rate": [0.25, 0.60]
}
```

- [ ] **Step 2：机器人和一次完整历史线**

```rust
pub enum BotKind { Default, Careless, Contract }

pub struct ChapterOutcome { pub ch: u32, pub bankrupt: bool, pub goals_met: Vec<bool>,
    pub cash_end: i64, pub drivers_start: usize, pub drivers_end: usize, pub nights: u32 }

pub fn play_history(seed: u32, kind: BotKind, base: &str) -> Vec<ChapterOutcome> {
    let mut st: State = serde_json::from_str(base).unwrap();
    let mut out = vec![];
    loop {
        morning(&mut st, kind);                          // 复盘/跳年/章首/晨间卡/BUFF 用命令走完
        if st.ch as usize >= cfg().chapters.list.len() { break; }
        bot_day(&mut st, kind);                          // 白天经营（来自 bots.rs）
        let r = run_night(&st, &ctx(), seed.wrapping_mul(100).wrapping_add(st.day), &[]);
        st = r.state;
        if st.bankrupt { /* 记倒闭；Default 机器人选 AcceptBankrupt，Careless 同 */ }
        if st.ch_done { out.push(close_chapter(&st)); }
    }
    out
}
```

`morning` 里：`ch_done` → `ReviewAck`；`jump_report` → `AckJump`；`chSeen <= ch` → `AckChapter`；`buff_offer` → `PickBuff`；卡片按 `Default` 策略选（价格战、挖角波走「不跟」，万象/快马 `PlatformWar` 走「不跟」；`ContractNotice` 的 `Contract` 机器人接受、`Default` 机器人接受）；`Contract` 机器人在合同开放当天、现金够时签约，并关掉 `solicit_ops` 里的运营手段（守约）；`Careless` 白天什么都不做，只处理 `ReviewAck`/`AckJump`/`AckChapter`/`AcceptBankrupt`。

- [ ] **Step 3：报告和检查**

输出（逐行，便于 diff）：

```
章 | 进入人数 | 倒闭率 | 目标1达成 | 目标2达成 | 目标3达成 | 章末现金中位 | 章末司机中位 | 进入下一章司机/章末司机
```

三个机器人各一张表，再加留出种子（501–1000）一张。最后逐条对照 `targets`，不过的打印 `FAIL <条目> 实测 x 区间 [a,b]`，全部通过打印 `balance: all targets passed`，否则退出码 1。保留一个环境变量 `DEBUG_SEED=<n>` 逐晚打印（沿用现有 `DEBUG_SEED1` 的用法）。

- [ ] **Step 4：先跑一遍现状，存基线**

```bash
cd server
cargo run --release -p daijia --bin sim_balance > /tmp/history-balance-r0.txt 2>&1; echo exit=$?
```

这一份是第 0 轮，**预期不过**（初值都是占位的设定值），保存下来给任务 23 比对。500 种子 × 3 机器人 × 最多 627 晚，预计分钟级到十几分钟，用 `run_in_background` 跑，不要前台等。

- [ ] **Step 5：提交**

```bash
git commit -am "历史线 T22：sim_balance 改按章跑，三种机器人，验收区间进配置"
```

### Task 23：先定初值、跑机器人、再调

**Files:** `config/games/daijia.jsonc`（`chapters.list[*].goals`、`carry`、`bankrupt_days`、`jumps[*].market_new_users` 和 `events[*].v`、`platform.market`、`platform.waves`、`contracts.defs[*]` 的设定值）；`docs/superpowers/plans/2026-12-03-daijia-history-line.md` 的「平衡记录」小节（本文档末尾追加每一轮的表）。**不改代码，不改 `targets`**（要改区间找负责人）。

规则：**每一轮只动一类参数，改完整跑一次，记一行**。顺序固定，因为后面的参数依赖前面的：

| 轮 | 调什么 | 看哪个指标 | 目标 | 怎么调 |
|---|---|---|---|---|
| 1 | 每章的目标门槛 `goals[*].v` | `Default` 的目标达成率 | 落在 `goal_rate` 区间 [0.35, 0.70] | **不动玩法，只动门槛**：把门槛设到 `Default` 机器人该指标的第 50 百分位附近（`lt` 类取 P50，`gt` 类取 P50），再微调到区间内。门槛是评级，不是难度，所以先定它，后面调玩法时再回头确认 |
| 2 | 结转比例 `carry.*`、`jumps[*].market_new_users` | `Default` 进入下一章的司机数 / 章末司机数、现金；章 2–5 开局的公司规模是否和该章的难度匹配 | `carry_min_driver_ratio` ≥ 0.55，且进入第 k 章时的司机数中位数落在该章机器人「顺利」的区间（第 2 章 6–12、第 3 章 10–20、第 4 章 12–25、第 5 章 12–30，**这几个区间是 `Default` 机器人在 M1–M3 合并后的第 0 轮自己的 P25–P75 取整，不是预先拍的**：第 0 轮表里读出来写进记录） | 先调 `driver_keep_per_year`，再调 `market_new_users`，最后才碰 `overhead_share` |
| 3 | 倒闭天数 `bankrupt_days` | 各章 `Default` 和 `Careless` 的倒闭率 | `default_bankrupt_max` 内，`careless_*` 达到下限 | 取 1–7 的整数；`Default` 倒闭率随天数单调下降，取满足 `Default` 上限的最小值 |
| 4 | 平台和合同的设定值：`platform.market[*].walkin_mult`、`poach_p`、`waves[*]`、`contracts.defs[*]` 的 `commission_by_tier`、`traffic_by_tier`、`solicit_*` | 第 3、5 章 `Contract` 对 `Default` 的现金比；通关率 | `contract_vs_none_cash_ratio` 在 [0.7, 1.4]；`clear_rate` 在 [0.25, 0.60] | 比值 < 0.7 说明合同是陷阱：先提高 `traffic_by_tier[1]` 或降低 `fixed_fee`；> 1.4 说明签合同是白捡：降导流或提高考核难度 |
| 5 | 复核 | 全部指标，留出种子 | 全部通过 | 不改参数，只在留出种子（501–1000）上再跑一次，确认没有过拟合 |

停止条件：
- 每一轮：该轮的目标指标落进区间，且**之前已达标的指标没有退出区间**。一轮最多尝试 6 次调整；6 次仍不达标，停下来写一份说明（卡在哪个指标、已试了什么、实测数字）交给负责人，不继续硬调。
- 全部五轮：`cargo run --release -p daijia --bin sim_balance` 打印 `balance: all targets passed`，**且留出种子也通过**，连续两次运行输出逐字节相同（确定性）。
- 任何轮次里发现需要改代码才能达标（比如某个机制本身有 bug 导致倒闭率恒为 100%），停下来按 `systematic-debugging` 处理，作为独立的修复提交，不要用调参数掩盖。

每一轮在本文档末尾追加一行记录：轮次、改了哪些键（旧值 → 新值）、改后指标、是否达标。每改一个 `config` 数值，在配置里加一行注释写理由（这个数拉的是什么指标）。

- [ ] **Step 1–5：按上表跑五轮**，每轮一个提交：

```bash
cd server && cargo run --release -p daijia --bin sim_balance 2>&1 | tail -25
UPDATE_GOLDEN=1 cargo test --release -p daijia --test golden && cargo test --release -p daijia --test golden
git commit -am "历史线 T23 轮 N：<调了什么，一句话>"
```

- [ ] **Step 6：汇总**

把五轮表和最终 `sim_balance` 输出贴进 PR 描述；`SIM_VERSION` 62 → 63（数值改了模拟结果）。

### Task 24：文档、总验收、上线前核对清单

**Files:** `config/README.md`（`chapters`、`platform`、`contracts`、`title`、叙事文案的写法和 lint）、`CLAUDE.md`（目录和检查里提到 `check.sh` 的叙事自检、`scripts/narrative-lint.mjs`）、规格 §8（标注已按本计划实现；§3 表第 4 章年份按待确认 #1 改成江城九年，并把 `docs/knowledge/o2o/剧本试写-代驾老板.md` 里的「江城十年九月」同步改成江城九年九月；§11 待定里写定平衡结果）、`docs/superpowers/specs/2026-11-30-daijia-history-line-design.md` 状态改成「已实施」。

- [ ] **Step 1：改文档，提交**

```bash
git commit -am "历史线 T24：文档跟着改"
```

- [ ] **Step 2：总验收**

```bash
scripts/check.sh 2>&1 | tail -3                                          # check.sh: all steps passed
cd server && cargo run --release -p daijia --bin sim_balance 2>&1 | tail -3   # balance: all targets passed
cd .. && node scripts/narrative-lint.mjs && node scripts/copy-scan.mjs
git grep -n 'CHAPTERS\|FREE_PLAY\|goal_met\|ch_prog\|rival_ch\|rescue_cash\|buyout\|aggregator\|check_weekly_demotion\|share_rank1_weeks\|叫车入口' -- server apps config scripts   # 0 行
git grep -n '（任务' -- config                                            # 0 行
```

核对（逐条写进 PR）：
- 任务 0 Step 3 的三个数字全部归零。
- `SIM_VERSION` 是 63，黄金用例已重录且通过。
- `cargo test -p daijia --test {history,jump,bankrupt,contract,wave,insurance,chapter4}` 全过。
- 现金流守恒断言在整个 `cargo test --workspace` 里没触发。
- 存档体积实测记录（任务 4 Step 4）。
- 网页端新开一档：第 1 晚显示「江城二年 五月二日…」，章首旁白无感叹号；GM 把存档日期改到 `to` 当天，开工一晚，确认出复盘卡 → 跳年页 → 章首卡；把现金改成 −5 万连开三晚确认倒闭屏三个按钮；第 3 章第一天确认合同页能签、签后第 7 晚扣第二笔；小游戏开一档跑一晚，开局没有 426。
- PR 描述贴 `node scripts/copy-scan.mjs --diff origin/main` 输出。

- [ ] **Step 3：上线前核对清单（交给负责人，我不运行 `deploy/release.sh`）**

写进 PR 描述，由负责人逐条确认，**只从 main 发布**：

1. M1–M4 四个 PR 已全部合并进 `main`，`origin/main` 上 `scripts/check.sh` 绿；`SIM_VERSION` 是 63。
2. 平衡：`sim_balance` 在 `main` 上输出 `balance: all targets passed`（含留出种子）；五轮记录已在文档末尾。负责人认可第 D13 张表的验收区间（待确认 #8），或已改。
3. 待确认 #1–#8 都有结论（#1 已定九年，其余按默认），且计划里对应任务的默认写法已按结论改过。
4. **旧存档重置（会改生产数据）**：先备份，`pg_dump` 导出 `saves`、`runs` 两张表；在发新版服务端**之前或同时**运行 `reset_daijia_saves --yes`；运行前后各数一次代驾存档数和 `cumulative_earned` 总和（应不变）。这一步由负责人亲手执行，不由 agent 执行。重置前还没发新版，旧页面照常；重置后必须立刻发新版，否则旧版本读不了新存档。
5. 客户端（网页 + 小游戏分包）和服务端同时发版；小游戏分包过审状态确认；旧页面拿到 426 会刷新。
6. 配置哈希变了：生产机不设 `GAME_CONFIG_DIR`（沿用编进二进制的默认值），确认 ops-artifact 里复制的两份配置是新版。
7. 排行榜：重置后 `ch` 回到 0，排行榜上的「等级」显示是章名；赛季是否需要同时重置，由负责人定。
8. 回退方案：保留重置前的 `pg_dump`；旧版本二进制保留一份；重置不可逆（`data` 被覆盖），回退只能靠备份。
9. 用 `deploy/release.sh` 发布，**脚本会检查提交已在 `origin/main` 上，不要绕过**。

---

## 与规格有出入的地方

1. **「共享订单（新机制）」**：规格当新机制写，代码里已有结盟（`alliance`），复用，不新造（待确认 #7）。
2. **万象在现有代码里已经是第 8 周进城的补贴战**：规格把万象放在第 5 章。计划里把现有的多轮补贴战改成每个波一轮、按日期进场，快马和万象是两个波，飞鸽是常驻的市场台阶；现有的「接入平台」策略和 `aggregator` 运营手段被合同取代（D6、D7）。
3. **「目标」改成章末评级后，`rank1` 夺冠和每周降级判定整个删除**；规格 §6 说「原来第 5 阶段『连续 4 周全城第一』删掉」，降级没提，但名号不再是章节，降级失去对象，所以一并删。
4. **倒闭规则**：规格写「现金连续若干天为负」，现有代码有救济；按规格删救济（待确认 #3）。
5. **保险**：规格写「第 1 章起」，计划放在第 4 章做（D8 第 10 条），第 1–3 章用现有单一开关；免责只做「私了不赔」一项。
6. **合同「续约门槛」推迟**（D8 第 11 条）。
7. **规格 §5 说「现金原样带过去，扣掉固定开销折算」**：计划里同时把应收账款收回、未结官司按和解结清再带过去（D4 第 1 步），因为它们的到期计时按 `day`，跨年会悬空。
8. **「自由经营」只做到「继续玩，所有手段开放」**，17 年起的价格行为规则和续约不做（规格没有自由经营的设计）。

## 待核（资料里没有、计划里用的是设定值）

| 项 | 计划里用的 | 资料状态 |
|---|---|---|
| 快马给服务商的佣金比例和导流量 | `commission_by_tier`、`traffic_by_tier` | 人物与专访「未查到：分成或返佣比例、平台给服务商的系统和补贴」 |
| 万象（聚合入口）的服务费率 | `platform_take` 0.18 | 总编年「代驾业务的信息服务费：未查到」 |
| 疫情夜间餐饮停摆的周数 | 10 周 | 总编年「未查到可靠的全国数字」；试写稿写「两个多月」 |
| 飞鸽抽成 15% → 20% 的时点 | 江城八年 | 规格 §5 示例的设定；资料里 15% 来自单一来源，20% 来自进场口径 |
| 抽成「22%」 | 不用 | 单一来源（人物与专访） |
| 平台导流倍率、补贴波的周倍率 | 配置里的数 | 设定值，任务 23 按机器人校准 |

---

## 自查记录

- **规格覆盖**：§1 决策 → D2、D11；§2.1 行业常识 → D9、任务 9/21 的扫描；§2.2 主题（上压、下挤、无人在意）→ 任务 13/14/19（上压）、任务 12 的 `platform_taken`（下挤）、任务 3 的 `paperMentions` 和任务 20 大事记（无人在意）；§3 五章 → 任务 1、6、15、16、18、19；§3.1 史料锚点 → 任务 9、15、16、18、20；§3.2 合同 11 条 → D8 表（9 条做、1 条缩小做、1 条推迟）；§4 章内规则（时间窗、目标评级、倒闭、批量快进）→ D2、D5、D12、任务 2、3、4；§5 跳年 → D4、任务 5、20；§6 成长名号 → D11、任务 3、8；§7 文风 → D9、任务 9、21；§8 代码影响 → 文件结构表和各任务；§9 四步 → M1（含规格第 1 步和第 3 步的骨架部分）、M2 + M3（规格第 2 步）、M4（规格第 4 步）；§10 不做 → 范围表；§11 待定 → D13（门槛、结转比例、倒闭天数）、任务 23、任务 18 Step 1（固定日期）。
- **占位符扫描**：任务 1、5 的「（任务 9 填）」是显式的过渡写法，分别在任务 9、21 里有收口步骤和 `grep` 验收；`ContractDef` 的 `summary` 字段在任务 17 提到、任务 21 填，已写进任务 21 的清单。没有「TBD」「以后再说」「适当处理」类写法。
- **类型一致**：`State.date`、`chapter_start`、`negative_days`、`jump_report`、`contracts`、`contract_banned` 在任务 2/4/5/11 里写法一致；`ChapterDef`、`Goal`、`Cmp`、`JumpDef`、`JumpEvent`、`JumpKind` 在任务 1/5 一致；命令名 `AckJump`、`RestartChapter`、`AcceptBankrupt`、`SignContract`、`Terminate`、`AnswerNotice`、`TopUpSubsidy`、`SetInsurance` 前后一致；`CmdError` 新增 `NotBankrupt`、`NoJump`、`ContractUnavailable` 一致；前端 `DayScreen` 的 `jump`、`bankrupt`、`chronicle` 和 `flow.ts` 一致。
- **已知风险**：(a) 任务 4 的快照体积，已设判据和降级办法；(b) 任务 22 的 `sim_balance` 重写体量大，机器人策略搬运时容易漏掉现有行为，Step 2 要求先跑一遍旧版的 40 晚数据做对照（旧版结果存在任务 0 的基线里）；(c) 任务 6、11 动了 `night.rs`，随机数序列会变，黄金用例逐里程碑重录；(d) 1b 的服务端名字我没读到，任务 10 已标注以 main 为准。

## 平衡记录（任务 23）

每轮一行：轮次、改了哪些键（旧值 → 新值）、改后指标、是否达标。产出文件存 `.beluga/scratch/history-balance-r*.txt`。

| 轮 | 改动（旧 → 新） | 改后指标 | 达标 |
|---|---|---|---|
| 0（机制） | 加 `economy.rent_per_night` 0 → 150（负责人批准加机制；300 时 Default 第 2 章晚均收益 ~265 被拖死、93% 倒闭，150 是现在的设定值，轮 3 校准）。`SIM_VERSION` 62 → 63，golden 重录 | Default 倒闭率 0%/23%/90%/93%/100%（30 种子抽样），Careless 3%/70%/100%/100%/100%；500 种子全量表见 r0 文件 | 否（预期）：36→多项目标 FAIL，通关率、结转、合同比都要调 |
| 1（目标门槛） | goals 按 500 种子 P50 定：ch1 lostRate 0.25→0.41、pickup 22→14.64；ch2 idleRide 0.6→0.37、cac 60→5.62、poached 5→1；ch3 marginPerOrder 0→0.62、cashRunway 7→0；ch4 rating 4.2→3.7。其余维持初值（理由见 config 注释） | 入区间 6/13：ch1 40.6%/49.6%、ch2 idleRide 63.0%/cac 49.8%、ch3 margin 49.6%、ch4 rating 37.0%。贴边：ch2 poached 71.4%（v=1 已是最小可用档）、ch5 driverPay 34.8%（分布退化）。结构性出区间：ch3 cashRunway 19.6%（第 3 章经济待轮 2/4 调活后复核）、ch3/ch5 ownShare 100%（Default 不签合同，ownShare 恒 1，门槛调不进——待负责人定）、ch4 accidentPaid 85.6%、ch5 quitRate 100%（退化/饱和，轮 5 复核） | 部分（结构性项不在阈值可控范围，见上） |

轮 2 取数（Default 第 0 轮进章司机数 P25–P75，取整）：第 2 章 5–5、第 3 章 3–8、第 4 章 1–3、第 5 章 1–2。
这些区间是退化的（连锁倒闭把中段公司的规模压扁），只作对照；轮 3 修完倒闭率后进章规模会自然上移。
| 2（结转比例） | `carry.driver_keep_per_year` 0.8→0.9、`carry.bankrupt_keep_drivers` 0.25→0.45；`jumps[*].market_new_users` 600→800 / 800→950 / 800→950 / 2000→2200；`jumps[3].events CashDelta −5000→−2000（理由见 config 注释） | 30 种子探针：进下一章司机比 0.62→0.75、0.80→0.90、0.33→0.50、0.33→0.44；ch2 倒闭率 33.8%→26.7%；ch2 poached 达成率 71.4%→70.0%（入区间）。ch3→4、ch4→5 两章的司机比仍 <0.55——这两章进章走倒闭结转占多数，根子在第 3、4 章倒闭率（轮 3 修），结转比例已到合理档 | 部分（健康结转全达标；倒闭混合章待轮 3 后复核） |
| 3（倒闭天数+房租，3 次后暂停） | `bankrupt_days` 3→5；`rent_per_night` 150→230→180（试到边界） | days 5 对 Default ch2/ch3 倒闭率几乎无效（26.7%/80%，和 days 3 一样）——这些章是收支结构性为负/深亏，不是短暂连负，宽限天数救不了；Careless ch1 ≥20% 要求房租 ≳230，Default ch2 ≤10% 要求房租 ≲180（230 时 ch2 66.7% 倒闭），一个旋钮两头挤，冲突实测在案 | 不达标（暂停）：修 ch2/ch3 收入的手段在轮 4（walkin_mult、waves），轮 4 后回来自动重校（轮 3 续） |
| 3 续（轮 4 后重校） | `bankrupt_days` 维持 5；`rent_per_night` 180→240（散客盘子抬高后 Default ch2 存活空间出现，房租回升到 Careless 目标档）→终值 215 | Careless ch1 35.4% ✓（≥20%）；Default ch1 1.2% / ch2 3.2% / ch3 15.8% / ch4 27.2% 全入上限 | 达标 |
| 4（平台、合同、事故） | market walkin_mult 0.45→0.62、0.60→0.78、0.60→0.88，poach_p 0.02→0.03；快马波地板 0.62→0.78、停补后 0.85→0.90；万象波地板→0.84–0.94、停补后 0.86；kuaima commission[1] 0.08→0.03、traffic[1] 0.35→0.22、fixed_fee 3 万→5.2 万；wanxiang fixed_fee 12 万→9 万、traffic[1] 0.45→0.55；事故四项（负责人批准）：trip_base_p 0.005→0.003、heavy_p 0.015→0.010、light_claim 上界 1.5 万→6 千、heavy_claim [15,40] 万→[10,25] 万、insurance.max_strikes 2→3；目标换指标（负责人批准）：ch3 goal3 ownShare→poached、ch5 goal1 ownShare→rating、goal3 quitRate→laborShare；D13 修正（负责人批准）：ch4 上限 0.25→0.30、ch5 上限 0.25→0.50（原表与 clear_rate 数学互斥）；门槛随漂移重定（margin 2.4、cashRunway 130、driverPay 900、laborShare 0.075 等） | 500 种子主跑+留出：Contract/Default 第 3 章现金比 主 1.29 / 留出 1.31（[0.7,1.4] ✓）；13 项目标达成率全入 [0.35,0.70]；通关率 ~48% ✓ | 达标 |
| 5（留出复核） | 不改参数，只在留出种子（501–1000）上复核 + 确定性双跑 | `balance: all targets passed`（主跑 + 留出，500 种子 × 3 机器人），两次运行输出逐字节相同 | 达标 |

最终配置快照（config/games/daijia.jsonc，全部带理由注释）：rent_per_night 215、bankrupt_days 5、carry {overhead_share 0.02, driver_keep 0.95, bankrupt_keep_drivers 0.45}、market walkin {0.62, 0.78, 0.88}、快马波地板 0.78/停补 0.90、万象波 0.84–0.94/停补 0.86、kuaima {fee 5.2 万, commission[1] 0.03, traffic[1] 0.22}、wanxiang {fee 9 万, traffic[1] 0.55}、事故 {trip 0.003, heavy_p 0.010, light [3k,6k], heavy [10万,25万], strikes 3}。SIM_VERSION 63，golden 重录。
产出：.beluga/scratch/history-balance-final.txt（全过）、history-balance-pass1/2.txt（确定性双跑）。
负责人决策记录（待确认 #8 的一部分）：① 加每晚房租机制；② 授权调 accident.* 四项；③ 饱和目标换指标（ch3 ownShare→poached、ch5 ownShare→rating、quitRate→laborShare）；④ D13 修正 ch4 上限 0.30、ch5 上限 0.50（原表 ch5 行与 clear_rate 数学互斥）。

## 上线前核对清单（交给负责人；agent 不运行 deploy/release.sh）

只从 main 发布，逐条确认：

1. M1–M4 四个 PR 已全部合并进 `main`，`origin/main` 上 `scripts/check.sh` 绿；`SIM_VERSION` 是 63。
2. 平衡：`sim_balance` 在 `main` 上输出 `balance: all targets passed`（含留出种子 501–1000）；五轮记录在本文档「平衡记录」。D13 验收区间的两处修正（第 4 章 ≤30%、第 5 章 ≤50%）和四项机制决策（每晚房租、事故数值、饱和目标换指标）需要你认可（即待确认 #8 的结论，见「平衡记录」末尾）。
3. 待确认 #1–#8 都有结论：#1 已定江城九年（规格 §3 和试写稿已同步改）；#8 按上文平衡记录的区间和决策。其余按默认。
4. **旧存档重置（会改生产数据，负责人亲手做，先备份）**：先 `pg_dump` 导出 `saves`、`runs` 两张表；在发新版服务端**之前或同时**运行 `reset_daijia_saves --yes`；运行前后各数一次代驾存档数和 `cumulative_earned` 总和（应不变）。重置前还没发新版，旧页面照常；重置后必须立刻发新版，否则旧版本读不了新存档。
5. 客户端（网页 + 小游戏分包）和服务端同时发版；小游戏分包过审状态确认；旧页面拿到 426 会刷新。
6. 配置哈希变了：生产机不设 `GAME_CONFIG_DIR`（沿用编进二进制的默认值），确认 ops-artifact 里复制的两份配置是新版。
7. 排行榜：重置后 `ch` 回到 0，排行榜上的「等级」显示是章名；赛季是否同时重置由负责人定。
8. 回退方案：保留重置前的 `pg_dump`；旧版本二进制保留一份；重置不可逆（`data` 被覆盖），回退只能靠备份。
9. 用 `deploy/release.sh` 发布，**脚本会检查提交已在 `origin/main` 上，不要绕过**。

另附总验收数据：check.sh 全绿（含 wasm 包体 2.71MB < 2.8MB 上限、native-vs-wasm 确定性、101 个网页测试文件、golden 用例 v63）；`git grep` 旧名字（CHAPTERS/FREE_PLAY/goal_met/buyout/aggregator 等）与 config「（任务」均 0 行；`node scripts/narrative-lint.mjs` 0 问题、`node scripts/copy-scan.mjs` ok。存档体积实测在任务 4 Step 4 的记录里（M1 已录）。
