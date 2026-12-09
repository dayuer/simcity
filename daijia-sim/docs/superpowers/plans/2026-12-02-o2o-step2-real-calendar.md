# O2O 第 2 步：江城换成中国真实日历

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `city` 按 2010–2026 年的真实日历给出每一天的事实（公历、星期、农历、上不上班含调休、节假日、季节、气温、天气、城市事件）；代驾删掉「16 晚一轮的架空节日」和「4 晚一季」，改读 `city::day`，节日换成真实名称，平衡按 365 天一年重调。

**Architecture:** 日历是 `config/city.jsonc` 里按年份列的数据表（法定假日和调休、农历月份起始日、冬至日），由一次性工具从 tyme4rs 生成，测试里逐日和 tyme4rs 比对；运行时只查表，不依赖任何日期库，wasm 不变大。天气、赛事夜、政策冲击这些城市事件用「地图种子 + 日期序号」抽，同一座城同一天对所有剧本是同一套事实。代驾只保留对事实的反应（按节日 key、季节 key、天气 key 配倍率和提示）。模拟结果会变：`SIM_VERSION` 58 → 59，黄金用例重录。

**Tech Stack:** Rust（`city`、`daijia`、wasm-bindgen）、tyme4rs 1.5.1（只做 dev-dependency 和生成工具）、TypeScript（apps/web、apps/minigame）、Node 脚本。

**规格：** `docs/superpowers/specs/2026-11-30-o2o-multi-game-architecture-design.md` §4.1、§4.3、§4.4、§8 第 2 步。

**前置：** 1b（`city::config`、`config/city.jsonc`、`config/games/daijia.jsonc`、合成配置哈希）和 1c（前端搬到 `apps/web/src/games/daijia/`）都已合进 main。本计划里的前端路径按 1c 之后写。

---

## 范围

| 做 | 不做（原因） |
|---|---|
| `city::calendar`：`day(n) -> DayInfo`，17 年数据表，农历、法定假日、调休、传统节日、电商节点 | 代驾历史线的章节时间窗、跳年、纪年大事（`2026-11-30-daijia-history-line-design.md`，在本步之后单独出计划） |
| 江城逐月气候、天气物理影响、赛事夜和政策冲击搬进 `city` | 其他剧本的反应（还没有其他剧本） |
| 代驾改读 `DayInfo`，节日换真名，周的逻辑改按真实星期 | 章节结构（仍是现在的成长阶梯，按目标推进） |
| 客户端不再自己算日历，显示江城纪年和农历 | 首页、分包（1c 已做） |
| 平衡重调，`SIM_VERSION` +1 | |

## 关键决定

### D1：日期序号和年份轮转

- **日期序号** `n: u32`：江城元年一月一日（2010-01-01）为 0，一天加 1。
- 表里有 2010–2026 共 17 年，共 6209 天。`n` 超过最后一天后从 2010-01-01 重新轮：`k = n % 6209` 决定查表日期，`cycle = n / 6209`。
- **江城纪年**：`year_no = 1 + (表内年份 - 2010) + cycle * 17`。第二轮的 2010 年叫江城十八年，以此类推。
- 星期、农历、节假日都照查表那一年的真实情况，所以年内不会错位。2026-12-31（周四）之后接 2010-01-01（周五），轮转的那一天星期是连着的，这是巧合；代码不依赖这一点，一律从表里读星期。
- 游戏不显示公元纪年。所有对玩家的日期写成「江城二年 五月二日（三月三十）周一」这种形状：公历月日，括号里是农历。

### D2：代驾从哪天开局

开局日写进 `config/games/daijia.jsonc`：`calendar.start = { "year_no": 2, "month": 5, "day": 2 }`，也就是 2011-05-02，周一，2011 年劳动节假期的最后一天。

- 2011-05-01 醉驾入刑生效，代驾行业的现代史从这里开始（`docs/knowledge/o2o/代驾与O2O总编年.md` D1）。历史线第 1 章的窗口也是江城二年 5–7 月。
- 选周一，是为了让「第 1 晚」就是一周的第一天，周报在第 7 晚出，节奏和现在一样。
- 这一步没有跳年：代驾第 `day` 晚的日期序号就是 `start + day - 1`，用 `daijia::calendar::date_of(day)` 计算，不在 `State` 里加字段。历史线那一步加跳年时，再把它改成存档字段。

### D3：数据来源，以及怎么核对

| 数据 | 来源 | 怎么防错 |
|---|---|---|
| 法定假日放假日、调休上班日 | 国务院办公厅每年的放假通知；生成工具从 tyme4rs 的 `LEGAL_HOLIDAY_DATA` 取（它是这些通知的转录，覆盖 2001–2027） | 测试：表里每一天的「放假/上班」和 tyme4rs `SolarDay::get_legal_holiday()` 一致。另外人工把 17 年的春节、国庆两段和 gov.cn 原文逐年对一遍，链接写进 `docs/knowledge/o2o/江城日历数据来源.md` |
| 农历月份（含闰月）起始日 | 生成工具从 tyme4rs 取 | 测试：2010-01-01 到 2026-12-31 每一天的农历月、日、闰月标记和 tyme4rs `SolarDay::get_lunar_day()` 一致。这就是规格要求的「农历核对测试覆盖每一年的每一个农历节日」，而且比它更严 |
| 冬至日 | 生成工具从 tyme4rs 节气取 | 同上，逐年核对 |
| 不放假的传统节日（除夕、元宵、七夕、重阳、小年）、固定公历节点 | 规则写在配置里（农历几月几日、公历几月几日），运行时由农历和公历推出 | 测试逐年断言除夕是农历正月初一的前一天、元宵是正月十五等 |
| 电商节点 | 固定公历日期，带 `since`（这一年以前不存在）：情人节、618（2013 起）、双十一（2009 起）、双十二（2012 起）、圣诞、跨年夜；年货节定为腊八到小年（2016 起） | `since` 取值依据写进数据来源文档 |
| 江城逐月气候 | 长江中游城市（武汉）1991–2020 气候平均：逐月平均最高、最低气温，逐月雨日、雪日、雾日 | 数据来源文档写明出处和换算方法 |

tyme4rs 只出现在 `city` 的 `[dev-dependencies]` 和生成工具里，不进 wasm，不进服务端运行时。

### D4：`DayInfo` 长什么样

```rust
// server/crates/city/src/calendar.rs
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DayInfo {
    pub n: u32,              // 日期序号
    pub year_no: u32,        // 江城纪年
    pub month: u8,           // 公历月 1..=12
    pub day: u8,             // 公历日
    pub weekday: u8,         // 0 = 周一 … 6 = 周日
    pub lunar: Lunar,        // 农历
    pub is_workday: bool,    // 上不上班（含调休）
    pub season: Season,      // 按公历月：3–5 春、6–8 夏、9–11 秋、12–2 冬
    pub holiday: Option<HolidayInfo>,
    pub festivals: Vec<&'static str>,   // 当天的非假期节点 key（除夕不放假的年份也在这里），按配置顺序
    pub temp: (i32, i32),    // 当天气温区间（由当月气候和天气抽出，见 D5）
    pub weather: &'static str,          // 天气 key
    pub events: Vec<&'static str>,      // 城市事件 key：match_night、policy_shock
}

pub struct Lunar { pub month: u8, pub day: u8, pub leap: bool }

pub struct HolidayInfo {
    pub key: &'static str,   // yuandan / chunjie / qingming / laodong / duanwu / zhongqiu / guoqing
    pub off: bool,           // 放假（false 表示这是该假期的调休上班日）
    pub index: u8,           // 放假的第几天，从 1 起；调休上班日为 0
    pub len: u8,             // 这次假期一共放几天
}

pub fn day(n: u32, map_seed: u32) -> DayInfo;
pub fn ordinal(year_no: u32, month: u8, day: u8) -> Option<u32>;
```

`DayInfo` 是城市事实，不含任何业务字段。`festivals` 和 `events` 用 `&'static str` key，名字和说明在 `city.jsonc` 里。

### D5：天气和城市事件怎么抽

- 种子 `simcore::Rng::new(mix(map_seed, n, salt))`。`mix` 是 `simcore::fnv1a64` 对 `(map_seed, n, salt)` 小端字节取低 32 位，每种事件一个 salt 常量（写在 `city`，不是玩法数值）。同一座城的同一天，天气对所有剧本、所有局都相同。
- 天气：按当月权重抽 key，消耗 1 个 `frac()`。气温：当月区间里均匀抽，消耗 1 个 `frac()`；雪天上限 -1，雨天和暴雨减 3（这两条规则从现在的 `roll_forecast` 搬过来，数值进 `city.jsonc`）。
- 赛事夜（`match_night`）：照现在的规则（开局前 3 天不出、法定假日放假当天不出、概率 `match_night_p`），概率和判定搬进 `city`，种子改成上面的形式。
- 政策冲击（`policy_shock`）：照现在按周抽、持续 `policy_weeks` 周，按 ISO 周在 `city` 里算，种子改成上面的形式。
- 后果：代驾每晚的随机数流不再拿来抽明天的天气（现在 `night.rs:2363` 的 `roll_forecast(&mut n.rng, day)`），`command.rs:1280 ensure_fc` 和 `night.rs:338` 的补抽都删掉，`State.fc` 删掉（预报改成直接问 `city::day(n+1)`）。这会改变每晚的随机数序列，是本步哈希变化的主要来源之一。

### D6：城市事实和代驾反应怎么分（对照 §4.1）

| 现在 `calendar` 里的字段 | 去处 |
|---|---|
| `seasons[].t`、`seasons[].wx` | 删。改成 `city.jsonc` 的 `climate.months[12]`：`{ t: [lo, hi], wx: [[key, weight]…] }` |
| `seasons[].k`、`seasons[].n` | `city.jsonc` 的 `seasons`（四季的 key 和名字） |
| `seasons[].zone`、`seasons[].note` | `games/daijia.jsonc` 的 `calendar.season_react[key]` |
| `weather[].key/n/bike/car/dark` | `city.jsonc` 的 `weather` |
| `weather[].acc` | 现在没人读（`accident.rs:20 weather_k` 写死了 fog 1.25、rain 1.6、storm 2.2、snow 2.2）。把写死的这组数搬进 `city.jsonc` 的 `weather[].acc`，删掉 `weather_k` 里的字面量，改读配置。事故率数值不变 |
| `weather[].dem/zone/tip` | `games/daijia.jsonc` 的 `calendar.weather_react[key]` |
| `holidays[]`（16 晚一轮） | 删。换成 `games/daijia.jsonc` 的 `calendar.holiday_react`，见 D7 |
| `match_night_p`、`policy_from_week`、`policy_p`、`policy_weeks` | `city.jsonc` 的 `events` |
| `match_night_zone_mult`、`policy_cbd_mult` | 留在代驾 `calendar` |
| `annual_party_cbd_mult` | 改名 `layue_workday_cbd_mult`，触发条件改成「农历腊月且上班日」 |
| `penetration_yearly`、`penetration_cap` | 留在代驾，挪到 `demand` 组（它是代驾渗透率的增长，不是日历） |

### D7：代驾的节日反应

`calendar.holiday_react` 按 key 配，key 来自 `DayInfo.holiday.key` 或 `festivals`：

```jsonc
"holiday_react": {
  // key: { n?: 覆盖显示名, dem, zone, tip, bursts, on?: "all" | "first" | "last" | "mid" }
  "chuxi":    { "dem": 2.0, ... },   // 原 守岁夜
  "zhongqiu": { ... },               // 原 团月节
  "guoqing":  { ... },               // 原 开埠节
  "laodong":  { ... },               // 原 歇工节
  "shuang11": { ... },               // 原 囤货节
  "qixi":     { ... },               // 原 鹊桥夜
  "valentine":{ ... },               // 原 双灯节
  "yuanxiao": { ... },               // 原 雪灯夜
  "chunjie":  { ... }, "yuandan": { ... }, "qingming": { ... }, "duanwu": { ... },
  "kuanianye": { ... }, "christmas": { ... }
}
```

- 规格 §4.3 的七个对应关系照搬，倍率和爆单先原样继承旧节日的数值。原「大江杯决赛」改由城市事件 `match_night` 触发，倍率用 `match_night_zone_mult`，爆单搬进 `calendar.match_react.bursts`。原「公司年会」并入「腊月上班日」。
- 新出现的节日（春节、元旦、清明、端午、跨年夜、圣诞）没有旧值可继承。初值按真实代驾业务定：春节放假期间（初一到初六）是走亲访友的家宴，代驾单量高于平常周末；清明返乡祭扫，城里夜间餐饮偏淡。初值和理由写进配置注释，平衡任务里再调。
- `on` 决定多天假期里哪几天生效（默认 `all`）。比如国庆的爆单只放第一天。
- 一天同时有多个 key 时（比如情人节恰好是春节假期中的一天），`dem` 相乘、`zone` 逐项相乘、`bursts` 合并，顺序按配置里 key 的顺序。

### D8：星期和「周」

- `dow` 一律取 `DayInfo.weekday`，不再用 `(day-1)%7`。需求曲线的星期维度取「需求星期」：
  - 上班日：周一到周五取自己的星期。调休上班的周六、周日取 `calendar.shifted_workday_dow`（初值 3，即周四）。
  - 放假日：周六、周日取自己的星期。法定假日落在周一到周五的放假日，取 `calendar.holiday_off_dow`（初值 5，即周六）；假期最后一天取 `calendar.holiday_last_dow`（初值 6，即周日）。
- 周的边界按真实星期：每周一清零 `weekly_praises`、`weekly_complaints`（现在是 `day%7==1`）；每周日做周结算（`rivals::update_weekly_shares`、`share_rank1_weeks`、`platform::check_weekly_demotion`，现在是 `day.is_multiple_of(7)`）。开局是周一，所以和现在的节奏一致。
- 「过了几周」类的相对计数（`platform.rs` 的 `(day-1)/7`、`night.rs:1821`、`command.rs:1508`）不是日历，保持原样。
- 台词节奏（`day%6`、`day%5==2`、`day%4==3`）不是日历，不动。

### D9：客户端不再算日历

- 删掉 `games/daijia/core/day/tables.ts` 里的 `seasonOf`、`holidayOf`、`nextHoliday` 和 `DOW` 的星期推算，`tables_json` 里的 `seasons`、`holidays` 删掉。
- wasm 新增 `day_info_json(state_json, day)`：返回这一晚的 `DayInfo`，外加代驾对它的反应（显示名、提示、`dem`、每个商圈的 `zone`）。白天面板、晚间 HUD、结算页、看板都改读它。预报就是 `day_info_json(state, day + 1)`。
- 「下一个节日」：wasm 新增 `next_holidays_json(state_json, day, n)`，往后最多扫 60 天，返回最近 `n` 个有 `holiday_react` 的日子。
- 周报：`save.ts` 的 `recordWeekNight`、`batchContinues`，`summary/weekly.ts`、`hud/eveningNews.ts` 的「52 周一年」，小游戏 `sessionLoop.ts:71-90 buildWeeklySummary`，一律改按 `DayInfo.weekday == 6` 判断周日、用 `DayInfo.month` 和节日 key 选文案。客户端那套自己的 52 周年历（`weekOfYear`）删掉。
- 夜间画面的季节色板继续读 `snap.season`，键不变（`spring/summer/autumn/winter`）。

### D10：哈希和版本

`SIM_VERSION` 58 → 59。黄金用例重录（`cases.json` 整个重新生成）。配置哈希也会变。服务端开局时的版本校验会让旧页面收到 426 刷新。旧存档按「不保留向后兼容」处理：`State.fc`、`season_bonus_until`（从来没人读）删掉，反序列化时直接忽略未知字段；`day` 保留原义，所以老玩家的存档从第 `day` 晚对应的日期继续，不迁移、不重置。

## 文件结构

| 文件 | 动作 | 职责 |
|---|---|---|
| `tools/calendar/`（独立的 Cargo 项目，不进 workspace） | 新建 | 用 tyme4rs 生成 `city.jsonc` 的 `calendar.years` |
| `config/city.jsonc` | 改 | 加 `calendar`、`festivals`、`seasons`、`climate`、`weather`、`events` |
| `config/games/daijia.jsonc` | 改 | `calendar` 换成 `start`、`season_react`、`weather_react`、`holiday_react`、`match_react`、星期映射 |
| `server/crates/city/src/calendar.rs` | 新建 | 查表、`DayInfo`、`day()`、`ordinal()` |
| `server/crates/city/src/weather.rs` | 新建 | 天气、气温、城市事件的抽取 |
| `server/crates/city/src/config.rs` | 改 | 新配置组和校验 |
| `server/crates/city/Cargo.toml` | 改 | `[dev-dependencies] tyme4rs = "=1.5.1"`；`ts-rs`（导出 `DayInfo`） |
| `server/crates/city/tests/calendar_vs_tyme.rs` | 新建 | 逐日对照 tyme4rs |
| `server/crates/daijia/src/calendar.rs` | 新建 | `date_of(day)`、`day_info(st, day)`、需求星期、节日反应合并 |
| `server/crates/daijia/src/rules/{season,holidays}.rs` | 删 | |
| `server/crates/daijia/src/night/spawn.rs`、`night.rs`、`night/driver.rs`、`night/roads.rs`、`command.rs`、`stepper.rs`、`json.rs`、`wasm.rs`、`types.rs`、`rules/accident.rs`、`rules/demand.rs`、`config/{tables,groups,mod}.rs` | 改 | 见各任务 |
| `server/crates/daijia/tests/calendar.rs` | 重写 | 真实日期上的节日、腊月、赛事夜、政策冲击 |
| `server/crates/daijia/tests/proto_rules.rs`、`tests/fixtures/proto-rules.json` | 改 | 删掉 SEASONS、WEATHER、HOLIDAYS 三组和原型的对照（原型是阶段 0 的产物，日历已经不再照它） |
| `apps/web/src/games/daijia/…`、`apps/minigame/src/sessionLoop.ts` | 改 | 见 D9 |
| `scripts/copy-scan.mjs` | 改 | 扫描范围加上 `config/city.jsonc`、`config/games/*.jsonc` 里的字符串值 |
| `docs/knowledge/o2o/江城日历数据来源.md` | 新建 | 放假通知链接、气候数据出处、电商节点 `since` 的依据 |

## 本计划里用到的约定

- cargo 命令都在 `server/` 下跑。服务端测试要 Postgres（`TEST_DATABASE_URL`，本机没有就用 `ssh -N -L 5440:127.0.0.1:5440 m4` 的隧道）。
- 工作分支：从最新的 `main` 开 `o2o/step2-calendar`，在独立 worktree（`../daijia-sim-step2`）里做。
- 任务 1–3 不改代驾，代驾的黄金用例必须保持通过；任务 4 起允许哈希变化，任务 4 末尾重录黄金用例，之后每个任务都要求黄金用例通过。
- 改了玩家可见文案（节日名、提示、日期显示），PR 描述里贴 `node scripts/copy-scan.mjs --diff origin/main` 的输出。

---

### Task 1：日历数据表和生成工具

**Files:** 新建 `tools/calendar/{Cargo.toml,src/main.rs,README.md}`、`docs/knowledge/o2o/江城日历数据来源.md`；改 `config/city.jsonc`。

- [ ] **Step 1：写生成工具**

`tools/calendar/Cargo.toml` 只依赖 `tyme4rs = "=1.5.1"`、`serde_json`，`[workspace]` 空表，使它不属于 `server` 工作区。`main.rs` 对 2010..=2026 每一年输出：

```jsonc
{
  "year": 2011,
  "jan1_weekday": 5,                 // 0 = 周一
  // 农历月份起始：[公历月, 公历日, 农历月, 是否闰月]，从覆盖 1 月 1 日的那个农历月开始，到覆盖 12 月 31 日的为止
  "lunar_months": [[1, 1, 11, false], [1, 4, 12, false], [2, 3, 1, false], …],
  "lunar_first_day": 28,             // 1 月 1 日是该农历月的第几天
  "dongzhi": [12, 22],
  // 法定假日：每段一个 key，off 为放假日，work 为调休上班日
  "legal": [
    { "key": "yuandan", "off": [[1,1],[1,2],[1,3]], "work": [] },
    { "key": "chunjie", "off": [[2,2],…,[2,8]], "work": [[1,30],[2,12]] },
    …
  ]
}
```

`key` 由 tyme4rs `LegalHoliday` 的名称映射（元旦→yuandan、春节→chunjie、清明节→qingming、劳动节→laodong、端午节→duanwu、中秋节→zhongqiu、国庆节→guoqing）。中秋和国庆连放的年份（如 2015、2017、2020、2023、2025），tyme4rs 会给出两个名称，按它的名称原样分成两段，各自的 `index`/`len` 按段算。

运行方式写进 `tools/calendar/README.md`：

```bash
cd tools/calendar && cargo run --release > /tmp/calendar-years.json
```

- [ ] **Step 2：把输出写进 `config/city.jsonc`**

在 `city.jsonc` 加 `calendar` 组：`{ "first_year": 2010, "years": [ …17 项… ] }`，以及：

```jsonc
"festivals": [
  // 非法定、不放假的节点：kind lunar/solar；since 表示从哪一年起存在
  { "key": "chuxi",     "n": "除夕",   "kind": "lunar_eve" },          // 正月初一的前一天
  { "key": "xiaonian",  "n": "小年",   "kind": "lunar", "md": [12, 23] },
  { "key": "yuanxiao",  "n": "元宵",   "kind": "lunar", "md": [1, 15] },
  { "key": "qixi",      "n": "七夕",   "kind": "lunar", "md": [7, 7] },
  { "key": "chongyang", "n": "重阳",   "kind": "lunar", "md": [9, 9] },
  { "key": "dongzhi",   "n": "冬至",   "kind": "dongzhi" },
  { "key": "nianhuo",   "n": "年货节", "kind": "lunar_range", "from": [12, 8], "to": [12, 23], "since": 2016 },
  { "key": "valentine", "n": "情人节", "kind": "solar", "md": [2, 14] },
  { "key": "s618",      "n": "618",    "kind": "solar", "md": [6, 18], "since": 2013 },
  { "key": "shuang11",  "n": "双十一", "kind": "solar", "md": [11, 11], "since": 2009 },
  { "key": "shuang12",  "n": "双十二", "kind": "solar", "md": [12, 12], "since": 2012 },
  { "key": "christmas", "n": "圣诞",   "kind": "solar", "md": [12, 25] },
  { "key": "kuanianye", "n": "跨年夜", "kind": "solar", "md": [12, 31] }
],
"holidays": { "yuandan": "元旦", "chunjie": "春节", "qingming": "清明", "laodong": "劳动节", "duanwu": "端午", "zhongqiu": "中秋", "guoqing": "国庆" }
```

除夕：只要当天是正月初一的前一天就算，不论那一年放不放假；放假的年份它同时出现在 `holiday`（春节的第 1 天）和 `festivals` 里。名称不写品牌名（不写「天猫」「京东」）。

- [ ] **Step 3：人工核对，写数据来源文档**

在 gov.cn 上找 2010–2026 每年的国务院办公厅放假通知，把每年春节、国庆两段的放假日和调休日和 `city.jsonc` 对一遍，链接和核对结果逐年写进 `docs/knowledge/o2o/江城日历数据来源.md`。发现不一致就停下来报告，不要改生成结果去凑。同一文档里写 `festivals` 的 `since` 依据（例如 2016 年第一届年货节）。

- [ ] **Step 4：提交**

```bash
git add tools/calendar config/city.jsonc docs/knowledge/o2o/江城日历数据来源.md
git commit -m "第 2 步：江城 2010–2026 日历数据表和生成工具"
```

---

### Task 2：`city::calendar`，逐日对照 tyme4rs

**Files:** 新建 `city/src/calendar.rs`、`city/tests/calendar_vs_tyme.rs`；改 `city/src/{lib,config}.rs`、`city/Cargo.toml`。

- [ ] **Step 1：先写失败的测试**

```rust
// server/crates/city/tests/calendar_vs_tyme.rs
use tyme4rs::tyme::solar::SolarDay;

#[test]
fn every_day_2010_2026_matches_tyme() {
    let mut n = 0u32;
    for y in 2010..=2026isize {
        for m in 1..=12usize {
            for d in 1..=days_in_month(y, m) {
                let info = city::calendar::day(n, 1);
                let s = SolarDay::from_ymd(y, m, d);
                assert_eq!((info.month as usize, info.day as usize), (m, d), "n={n}");
                assert_eq!(info.weekday as usize, (s.get_week().get_index() + 6) % 7, "{y}-{m}-{d} 星期");
                let l = s.get_lunar_day();
                let lm = l.get_lunar_month();
                assert_eq!((info.lunar.month as usize, info.lunar.day as usize, info.lunar.leap),
                           (lm.get_month(), l.get_day(), lm.is_leap()), "{y}-{m}-{d} 农历");
                let legal = s.get_legal_holiday();
                let expect_work = match &legal { Some(h) => h.is_work(), None => (info.weekday as usize) < 5 };
                assert_eq!(info.is_workday, expect_work, "{y}-{m}-{d} 上班");
                assert_eq!(info.holiday.as_ref().map(|h| h.off), legal.as_ref().map(|h| !h.is_work()), "{y}-{m}-{d} 假期");
                n += 1;
            }
        }
    }
    assert_eq!(n, 6209);
}
```

另加：每年除夕是春节前一天且农历为腊月最后一天；每年元宵、七夕、重阳、小年的农历日期；冬至和 tyme4rs 节气一致；`since` 之前的年份不出现该节点；`day(6209, s)` 的月日等于 `day(0, s)`，`year_no` 为 18；`ordinal(2, 5, 2) == Some(486)`（2011-05-02）；每一个 `HolidayInfo` 的 `index` 从 1 连续到 `len`。

`tyme4rs` 星期的索引（0 = 周日）和 `days_in_month` 的写法以 1.5.1 的实际 API 为准，测试先编译过再看断言。

- [ ] **Step 2：实现**

- 启动时（`city::config` 安装后第一次调用）把 `calendar.years` 展开成每年一个 `YearTable { first_n, jan1_weekday, lunar: Vec<(u16 /*年内第几天*/, u8, bool)>, lunar_first_day, legal: Vec<(u16, key_idx, off: bool)>, dongzhi: u16 }`，用 `OnceLock` 存。`day(n)` 二分查年，再在年内查农历和假期。
- 季节按公历月。
- 校验（`city::config::validate`）：17 年齐全且连续；每年 `lunar_months` 首项是 1 月 1 日；同一天不能同时出现在两个 `legal` 段；`festivals` 的 key 唯一；`holidays` 覆盖 `legal` 里出现的所有 key。
- 天气、气温、事件在任务 3 填；这一步先返回固定值，测试不查这几个字段。

- [ ] **Step 3：跑测试，提交**

```bash
cargo test -p city && cargo test --release -p daijia --test golden
git commit -am "第 2 步：city::calendar 查表，逐日对照 tyme4rs"
```

---

### Task 3：江城气候、天气和城市事件

**Files:** 新建 `city/src/weather.rs`；改 `city/src/{calendar,config}.rs`、`config/city.jsonc`、`docs/knowledge/o2o/江城日历数据来源.md`。

- [ ] **Step 1：录气候**

`city.jsonc` 加：

```jsonc
"seasons": [ { "k": "spring", "n": "春" }, { "k": "summer", "n": "夏" }, { "k": "autumn", "n": "秋" }, { "k": "winter", "n": "冬" } ],
"weather": [  // 物理影响；bike/car/dark 抄现在 gameplay.jsonc 的值，acc 抄 accident.rs:20 的写死值
  { "key": "sun",   "n": "晴",   "bike": 1,    "car": 1,    "dark": 0,    "acc": 1.0 },
  { "key": "cloud", "n": "多云", "bike": 1,    "car": 1,    "dark": 0.04, "acc": 1.0 },
  { "key": "rain",  "n": "雨",   "bike": 0.84, "car": 0.8,  "dark": 0.06, "acc": 1.6 },
  { "key": "storm", "n": "暴雨", "bike": 0.7,  "car": 0.7,  "dark": 0.1,  "acc": 2.2 },
  { "key": "snow",  "n": "雪",   "bike": 0.62, "car": 0.68, "dark": 0.02, "acc": 2.2 },
  { "key": "fog",   "n": "雾",   "bike": 0.88, "car": 0.82, "dark": 0.03, "acc": 1.25 }
],
"climate": {
  "snow_cap": -1, "rain_minus": 3,
  "months": [ { "t": [lo, hi], "wx": [["sun", w], …] }, … ]   // 12 项
},
"events": { "match_night_p": 0.12, "match_night_skip_first": 3, "policy_from_week": 4, "policy_p": 0.04, "policy_weeks": 3 }
```

`months` 按武汉 1991–2020 气候平均取：`t` 用当月平均最低、平均最高气温（取整）；`wx` 的权重由当月雨日、雪日、雾日、晴日换算，6 月下旬到 7 月上旬的梅雨体现为 6、7 月雨和暴雨的权重高，7–8 月伏旱高温体现为晴的权重高，雪只出现在 12、1、2 月。出处和换算写进数据来源文档。暴雨权重取当月日降水 ≥50 mm 的天数。

- [ ] **Step 2：先写失败的测试**

`city/src/weather.rs` 单测：同一 `(map_seed, n)` 两次调用结果相同；不同 `map_seed` 的 6209 天天气序列不同；1000 个种子统计，雪只出现在 12–2 月；6、7 月雨和暴雨的比例高于 9、10 月；气温落在当月区间内（雪天 ≤ -1）；`match_night` 不出现在法定假日放假日；政策冲击按周连续 `policy_weeks` 周。

- [ ] **Step 3：实现 D5**，把 `DayInfo` 的 `temp`、`weather`、`events` 填上。`day(n, map_seed)` 是纯函数。

- [ ] **Step 4：跑测试，提交**

```bash
cargo test -p city && cargo clippy -p city --all-targets -- -D warnings && cargo test --release -p daijia --test golden
git commit -am "第 2 步：江城逐月气候、天气物理影响、赛事夜和政策冲击搬进 city"
```

---

### Task 4：代驾改读 `DayInfo`

**Files:** 新建 `daijia/src/calendar.rs`；删 `daijia/src/rules/{season,holidays}.rs`；改 `night/spawn.rs`（删 `roll_forecast`；`demand_n` :90-94、`biz_k` :116-138、曲线上下文 :145-149）、`night.rs`（:334-450 开局读日历、:745-746 速度、:941、:1578、:1941 周结算、:2341-2363 日推进、:2348 周一清零、:2521 事故）、`night/driver.rs:181-243,458,511`、`night/roads.rs:127-141`、`night/dispatch.rs:102,107,130`、`command.rs:1280`（删 `ensure_fc`）、`stepper.rs:154-162`、`types.rs`（删 `fc`、`Forecast`、`season_bonus_until`）、`rules/accident.rs:20`、`rules/demand.rs`、`rules/constants.rs:12,65,87`、`config/{tables,groups,mod}.rs`、`config/games/daijia.jsonc`、`lib.rs`（`SIM_VERSION = 59`）、`json.rs:56,64,109-118,175-177`；测试 `tests/calendar.rs`（重写）、`tests/proto_rules.rs`、`night/roads.rs:200`、`night.rs:4723`、`tests/driver_emotion.rs:95`、`tests/platform.rs:38-41`、`rules/demand.rs:247-264`。

- [ ] **Step 1：先重写 `tests/calendar.rs`，让它失败**

用真实日期构造用例（`daijia::calendar::day_for_date(st, year_no, month, day)` 找到对应的 `day`）：

1. 江城二年除夕（2011-02-02）当晚的需求 ≥ 前一周同一星期的 1.8 倍，曲线后移和原守岁夜相同（`holiday_dc`）。
2. 2011 年国庆第一天有爆单事件，第三天没有（`on: "first"`）。
3. 江城二年腊月里的一个上班日，商务区倍率 > 同月周末的 1.2 倍；正月里的上班日没有这个加成。
4. 调休上班的周六（2011-10-08 或表里任一调休周六），需求星期取 `shifted_workday_dow`，需求曲线和周四相同。
5. 落在周三的法定假日放假日，需求曲线和周六相同。
6. 第 1 晚是周一；第 7 晚结束时触发周结算，第 8 晚开始时 `weekly_praises` 清零。
7. 同一存档、同一晚，`day_info(st, day)` 的天气和 `city::day(date_of(day), st.map_seed)` 相同；改变夜晚种子不改变天气。
8. 赛事夜出现时有爆单，倍率等于 `match_night_zone_mult`。
9. 雨天的事故系数等于 `city.jsonc` 里 rain 的 `acc`。

- [ ] **Step 2：实现**

- `daijia/src/calendar.rs`：`date_of(day) -> u32`、`day_info(st, day) -> city::calendar::DayInfo`（`city::calendar::day(date_of(day), st.map_seed)`）、`demand_dow(&DayInfo) -> usize`（D8）、`react(&DayInfo) -> React { name: Option<String>, dem: f64, zone: BTreeMap<Zone, f64>, tip: Option<String>, bursts: Vec<BurstCfg>, is_hol: bool }`（D7 的合并规则；季节、天气、节日、腊月上班日、赛事夜、政策冲击全部在这里合成）。
- `spawn.rs`：`demand_n` = `dow_mult[demand_dow]` × `penetration_mult(day)` × `react.dem` × 天气 `dem`（已含在 `react.dem`）；`biz_k` 改成 `react.zone[z]`；曲线上下文 `(demand_dow, season == summer, react.is_hol)`。`is_hol` 为真的条件：当天有 `holiday_react` 里配置了的 key（放假日或节点）。
- `night.rs` 开局：`let info = day_info(&st, st.day); let react = calendar::react(&info);`，天气 key、速度、`dark`、`bad_wx` 都从 `info.weather` 和 `city` 的 `weather` 表取；爆单从 `react.bursts` 推入事件。
- 日推进：`day += 1` 之后不再抽预报。周一清零改为 `day_info(st, st.day).weekday == 0`；周结算改为当晚 `weekday == 6`。
- `accident.rs`：`weather_k` 改读 `city::config::cfg().weather[key].acc`。
- `stepper.rs` 快照：`weather` 字符串改成 `"{季}·{天气}"`，取名字的来源换成 `city`；`holiday` 换成 `react.name`；新增 `date`（江城纪年、月日、农历、星期，给 HUD 用）。
- 配置：`config/games/daijia.jsonc` 的 `calendar` 组按 D6/D7/D8 换成 `start`、`season_react`、`weather_react`、`holiday_react`、`match_react`、`layue_workday_cbd_mult`、`match_night_zone_mult`、`policy_cbd_mult`、`shifted_workday_dow`、`holiday_off_dow`、`holiday_last_dow`；`penetration_*` 挪进 `demand`。校验：`holiday_react` 的 key 必须在 `city.jsonc` 的 `holidays` 或 `festivals` 里；`season_react`、`weather_react` 的 key 必须在 `city` 的 `seasons`、`weather` 里。
- 删 `State.fc`、`Forecast`、`season_bonus_until`。`json.rs` 新建存档时不再 `ensure_fc`。
- `proto_rules.rs`：删掉 SEASONS、WEATHER、HOLIDAYS 的对照和 fixture 里对应的三段，测试文件头注释说明日历不再照原型。
- 其他钉死星期的测试（`roads.rs:200`、`night.rs:4723`、`driver_emotion.rs:95`、`platform.rs:38-41`、`demand.rs:247-264`）：开局是周一，第 `day` 晚的星期没变，这些测试原则上不用改；跑一遍，哪个失败就按真实日期改用例，不改断言的含义。

- [ ] **Step 3：重录黄金用例，跑测试，提交**

```bash
cargo test -p daijia
UPDATE_GOLDEN=1 cargo test --release -p daijia --test golden
cargo test --release -p daijia --test golden
grep -n 'SIM_VERSION: u32' crates/daijia/src/lib.rs   # 59
git commit -am "第 2 步：代驾改读 city::day，节日换真名，周按真实星期；SIM_VERSION 59"
```

---

### Task 5：wasm 导出和客户端

**Files:** `daijia/src/wasm.rs`、`daijia/src/json.rs`；`apps/web/src/games/daijia/core/day/{tables,manage,board,schedule}.ts`、`core/night/hudView.ts`、`main.ts`（结算副标题）、`hud/{preNightHud,eveningNews}.ts`、`summary/{weekly,settleView}.ts`、`core/save.ts`、`core/api/gen/*`（重新导出：`DayInfo.ts` 新增，`Forecast.ts` 删除，`Snapshot.ts`、`State.ts` 变化）；`apps/minigame/src/sessionLoop.ts:71-90`；测试 `apps/web/tests/{day,weekly-report,ds246-weeklog-online,w1-ui}.test.ts`。

- [ ] **Step 1：wasm**：加 `day_info_json(state_json, day) -> String`、`next_holidays_json(state_json, day, n) -> String`（D9）；`tables_json` 删掉 `seasons`、`holidays`，保留 `weather`（名字和提示）供图例用。
- [ ] **Step 2：先改客户端测试**：`day.test.ts` 里「第 2 晚是双灯节」改成「江城二年开局第 1 晚是劳动节最后一天」；`weekly-report.test.ts` 用 `DayInfo.weekday` 判断周日。运行确认失败。
- [ ] **Step 3：改客户端**：按 D9 删本地日历推算，改读 wasm。日期显示统一用一个函数 `formatJiangchengDate(info)`，放在 `games/daijia/core/day/date.ts`，输出 D1 规定的形状，如「江城二年 五月二日（三月三十）周一」。周报文案按 `DayInfo.month` 和节日 key 选，删掉 52 周年历。小游戏的 `buildWeeklySummary` 改读同一个 wasm 函数。
- [ ] **Step 4：跑测试，提交**

```bash
(cd server && cargo build --release --target wasm32-unknown-unknown -p daijia --lib)   # 再按 check.sh 里的命令跑 wasm-bindgen
(cd apps/web && npx tsc --noEmit && npx vitest run)
node scripts/determinism.mjs
git commit -am "第 2 步：客户端改读 city 日历，显示江城纪年和农历"
```

---

### Task 6：文案和文案扫描

**Files:** `scripts/copy-scan.mjs`、`config/games/daijia.jsonc`（节日和天气的 `tip`、显示名）、`config/city.jsonc`（名称）。

- [ ] **Step 1：扩 copy-scan**：扫描目标加上 `config/city.jsonc`、`config/games/*.jsonc`，只取 JSON 字符串值（用 1b 已有的 jsonc 解析，不扫注释和 key）。`--diff` 照常工作。
- [ ] **Step 2：写新节日的提示**：每条 `tip` 一句话，白描，写这一天代驾的事实（谁在喝、在哪喝、几点散），不写感叹号，不写品牌名。对照 `docs/superpowers/specs/2026-11-30-daijia-history-line-design.md` §2.1 行业常识清单（车是客人的，司机只开车）逐条自查。
- [ ] **Step 3：跑扫描，提交**

```bash
node scripts/copy-scan.mjs
node scripts/copy-scan.mjs --diff origin/main > /tmp/step2-copy-scan.txt
git commit -am "第 2 步：真实节日的显示名和提示；copy-scan 扫配置文件"
```

---

### Task 7：平衡重调

**Files:** `config/games/daijia.jsonc`（`economy.dow_mult`、`holiday_react` 各项、`demand` 的基数）、`daijia/src/bin/sim_balance.rs`（目标区间如有必要）。

- [ ] **Step 1：先跑一遍看差异**

```bash
cargo run --release -p daijia --bin sim_balance > /tmp/step2-balance-before-tune.txt 2>&1; echo exit=$?
```

旧日历里 16 晚有 10 晚是节日（约 62%），真实日历一年里节日和节点不到 15%，平均需求会明显下降。先量化：按开局后前 40 晚、前 450 晚分别算旧日历和新日历的平均需求倍率，写进 PR。

- [ ] **Step 2：调**：先调平常日子的基数，让前 40 晚的平均需求和旧日历接近（`sim_balance` 前期目标——BUFF 中位第 12–20 晚、经理第 20–28 晚、8 人车队第 25–35 晚——依赖它）；再调节日倍率，让除夕、国庆第一天、中秋这些日子的单量曲线符合真实业务（除夕家宴散场集中在 21–23 点；国庆长假前两天高、后几天回落；清明偏淡）。每改一项写一行理由进配置注释。不改目标区间，除非某个目标在真实日历下失去意义（比如它原本依赖 16 晚一轮的节日密度），这时在 PR 里单独说明。
- [ ] **Step 3：通过后提交**

```bash
cargo run --release -p daijia --bin sim_balance 2>&1 | tail -3   # 平衡目标检查全部通过
UPDATE_GOLDEN=1 cargo test --release -p daijia --test golden && cargo test --release -p daijia --test golden
git commit -am "第 2 步：按真实日历重调需求基数和节日倍率"
```

---

### Task 8：文档

**Files:** `config/README.md`（`city.jsonc` 的日历、气候、事件各节；代驾 `calendar` 组的反应怎么配）、规格 §4.3（开局日、数据来源、tyme4rs 只在测试和工具里）、§8 第 2 步（标注完成）、`docs/superpowers/specs/2026-11-30-daijia-history-line-design.md` §8（「配置 `calendar` 已经在架构第 2 步换成真实日历」一行补上新的组名）。

- [ ] **Step 1：改文档，提交**

```bash
git commit -am "第 2 步：文档跟着改"
```

---

### Task 9：总验收

- [ ] **Step 1：完整检查**：`scripts/check.sh`，最后一行 `check.sh: all steps passed`。
- [ ] **Step 2：核对清单**
  - `cargo test -p city --test calendar_vs_tyme` 通过，覆盖 6209 天。
  - `SIM_VERSION` 是 59，黄金用例已重录且通过。
  - 平衡报告和 Task 7 Step 1 的「调之前」都附在 PR 里，并说明差异为什么符合真实业务。
  - `grep -rn '守岁夜\|团月节\|开埠节\|歇工节\|囤货节\|鹊桥夜\|双灯节\|雪灯夜\|年会季' server apps config --include='*.rs' --include='*.ts' --include='*.jsonc'` 无结果。
  - `grep -rn 'roll_forecast\|holiday_of\|season_of\|weekOfYear' server apps` 无结果。
- [ ] **Step 3：玩**：网页端新开一档，确认第 1 晚显示「江城二年 五月二日（三月三十）周一 · 劳动节」；用 GM 把一个测试存档的 `day` 改到除夕那晚，开工跑一晚，看爆单和结算；小游戏开一档跑一晚，开局没有 426。
- [ ] **Step 4：推送、开 PR 到 main**：描述写明 `SIM_VERSION` 59、配置哈希变化、客户端和服务端一起发版；贴 copy-scan 的 diff 输出、平衡对比。不运行 `deploy/release.sh`。

---

## 自查记录

- **规格覆盖（§8 第 2 步）**：录入日历数据表 → 任务 1；江城逐月气候 → 任务 3；`city::day(n)` → 任务 2；农历核对测试 → 任务 2（逐日，比「每个农历节日」更严）；代驾删架空节日循环和 4 晚一季、改读 `DayInfo` → 任务 4；节日真名 → 任务 4、6；调休周六按工作日曲线 → D8、任务 4 测试第 4 条；章节、解锁天数、平衡按 365 天重调 → 任务 7（`unlock_day` 现在全是 1、`suggest_day` 是建议天数，和日历无关，不改；章节在历史线那一步改成时间窗）；copy-scan 贴 PR → 任务 6、9。验收三条 → 任务 4、7、9。
- **§4.3 里「开局是那一年的哪一天，写进日历那一步的计划」**：D2。
- **§4.4「天气按当月的权重，用局种子 + 第几天抽取」**：D5 用地图种子而不是夜晚种子，理由是「同一天对所有剧本是同一套事实」；任务 8 把这句改准确。
- **和现状的出入**：`weather.acc` 原来没人读，事故系数写死在代码里；本步把写死的值搬进配置，事故结果不变（D6）。
- **类型一致**：`city::calendar::{day, ordinal, DayInfo, Lunar, HolidayInfo}`、`city::weather`、`daijia::calendar::{date_of, day_info, demand_dow, react, day_for_date}`、wasm `day_info_json`、`next_holidays_json` 在各任务里写法一致。
