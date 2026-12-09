//! 历史线平衡探针（计划 2026-12-03 Task 22 / D13，待确认 #8）：
//! Default / Careless / Contract 三种机器人各跑 `targets.seeds` 个完整五章历史线，
//! 逐章输出进入人数、倒闭率、进章现金中位、各目标达成率、章末现金和司机中位数、进下一章司机比，
//! 再加留出种子（`targets.holdout_seeds`）同样的表；末尾逐条对照 `chapters.targets`，
//! 不过的打印 `FAIL <条目> 实测 x 区间 [a,b]`，全过打印 `balance: all targets passed`（否则退出码 1）。
//! 用法：cargo run --release -p daijia --bin sim_balance
//! 试数值用环境变量：SEEDS=n 缩小样本、SKIP_HOLDOUT=1 跳过留出种子、DEBUG_SEED=n 逐晚打印该种子、
//! PROGRESS=1 在 stderr 打进度（正式校验别开，两次输出要逐字节相同）。

mod bots;

use std::collections::BTreeMap;

use bots::{play_history, BotKind, ChapterOutcome};

use daijia::config::{cfg, Cmp};
use daijia::json::new_state_json;

const BOTS: [BotKind; 3] = [BotKind::Default, BotKind::Careless, BotKind::Contract];

fn median_i64(mut xs: Vec<i64>) -> i64 {
    if xs.is_empty() {
        return 0;
    }
    xs.sort_unstable();
    xs[xs.len() / 2]
}

fn median_usize(mut xs: Vec<usize>) -> usize {
    if xs.is_empty() {
        return 0;
    }
    xs.sort_unstable();
    xs[xs.len() / 2]
}

fn median_u32(mut xs: Vec<u32>) -> u32 {
    if xs.is_empty() {
        return 0;
    }
    xs.sort_unstable();
    xs[xs.len() / 2]
}

/// 最近秩百分位（p 取 0..=1）。样本空返回 0。
fn percentile_f64(mut xs: Vec<f64>, p: f64) -> f64 {
    if xs.is_empty() {
        return 0.0;
    }
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let idx = (((p * xs.len() as f64).ceil() as usize).max(1) - 1).min(xs.len() - 1);
    xs[idx]
}

fn fmt_metric(v: f64) -> String {
    if v.abs() >= 1000.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.2}")
    }
}

/// 任务 23 轮 1/2 的取数表：每章每个目标指标的 P25/P35/P50/P70/P75（门槛按 P50 定），
/// 加每章进章司机数的 P25/P50/P75（轮 2 对照「开局规模」）。只对 Default 的主跑打印。
fn print_metric_dist(s: &BotStats) {
    println!("== Default 目标指标分布（主跑；轮 1 门槛按 P50 定）==");
    for (ch, goals) in cfg().chapters.list.iter().enumerate() {
        for g in &goals.goals {
            let samples = s.metric_samples[ch].get(&g.metric).cloned().unwrap_or_default();
            if samples.is_empty() {
                continue;
            }
            let q = |p: f64| fmt_metric(percentile_f64(samples.clone(), p));
            println!(
                "第{}章 {} {} {}：P25 {} P35 {} P50 {} P70 {} P75 {}",
                ch + 1,
                g.metric,
                cmp_sign(&g.cmp),
                g.v,
                q(0.25),
                q(0.35),
                q(0.50),
                q(0.70),
                q(0.75)
            );
        }
    }
    println!("== Default 进章司机数分布（主跑；轮 2 对照开局规模）==");
    for (ch, samples) in s.drivers_start_samples.iter().enumerate() {
        if samples.is_empty() {
            continue;
        }
        let q = |p: f64| percentile_f64(samples.iter().map(|&x| x as f64).collect(), p);
        println!(
            "第{}章进章司机：P25 {} P50 {} P75 {}",
            ch + 1,
            q(0.25) as usize,
            q(0.50) as usize,
            q(0.75) as usize
        );
    }
}

fn median_f64(mut xs: Vec<f64>) -> f64 {
    if xs.is_empty() {
        return 0.0;
    }
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    xs[xs.len() / 2]
}

/// 一章的汇总行（一个机器人 × 一段种子）。
struct ChapterRow {
    entered: usize,
    bankrupt: usize,
    /// 每个目标的达成率（顺序同配置 goals）。
    goal_rates: Vec<f64>,
    med_cash_start: i64,
    med_cash_end: i64,
    med_drivers_end: usize,
    med_nights: u32,
    /// 进下一章司机数 / 章末司机数 的中位数（第 5 章 None）。
    carry_ratio: Option<f64>,
}

impl ChapterRow {
    fn bankrupt_rate(&self) -> f64 {
        self.bankrupt as f64 / self.entered.max(1) as f64
    }
}

/// 一个机器人 × 一段种子的全部汇总。
struct BotStats {
    runs: usize,
    rows: Vec<ChapterRow>,
    /// 每章每指标的全部样本（任务 23 轮 1 按 P50 定门槛用；0 基章号 → 指标 → 值列表）。
    metric_samples: Vec<BTreeMap<String, Vec<f64>>>,
    /// 每章进章司机数样本（轮 2 对照「开局规模」用）。
    drivers_start_samples: Vec<Vec<usize>>,
    /// 第 1–3 章里倒闭过至少一次的局数（Careless 累计倒闭率用）。
    cum_bankrupt_13: usize,
    /// 通关数（第 5 章没倒闭）。
    cleared: usize,
}

fn stats_of(runs: &[Vec<ChapterOutcome>]) -> BotStats {
    let mut rows = Vec::new();
    for ch in 0..cfg().chapters.list.len() {
        let mine: Vec<&ChapterOutcome> =
            runs.iter().flat_map(|r| r.iter()).filter(|o| o.ch as usize == ch).collect();
        let entered = mine.len();
        let bankrupt = mine.iter().filter(|o| o.bankrupt).count();
        let goals_n = cfg().chapters.list[ch].goals.len();
        let goal_rates = (0..goals_n)
            .map(|i| {
                let met = mine.iter().filter(|o| o.goals_met.get(i).copied().unwrap_or(false)).count();
                met as f64 / entered.max(1) as f64
            })
            .collect();
        let carry_ratio = if ch + 1 < cfg().chapters.list.len() {
            let samples: Vec<f64> = runs
                .iter()
                .filter_map(|r| match (r.get(ch), r.get(ch + 1)) {
                    (Some(a), Some(b)) if a.drivers_end > 0 => {
                        Some(b.drivers_start as f64 / a.drivers_end as f64)
                    }
                    _ => None,
                })
                .collect();
            if samples.is_empty() { None } else { Some(median_f64(samples)) }
        } else {
            None
        };
        rows.push(ChapterRow {
            entered,
            bankrupt,
            goal_rates,
            med_cash_start: median_i64(mine.iter().map(|o| o.cash_start).collect()),
            med_cash_end: median_i64(mine.iter().map(|o| o.cash_end).collect()),
            med_drivers_end: median_usize(mine.iter().map(|o| o.drivers_end).collect()),
            med_nights: median_u32(mine.iter().map(|o| o.nights).collect()),
            carry_ratio,
        });
    }
    let mut metric_samples: Vec<BTreeMap<String, Vec<f64>>> =
        (0..cfg().chapters.list.len()).map(|_| BTreeMap::new()).collect();
    for o in runs.iter().flat_map(|r| r.iter()) {
        let m = &mut metric_samples[o.ch as usize];
        for (k, v) in &o.metrics {
            m.entry(k.clone()).or_default().push(*v);
        }
    }
    let drivers_start_samples: Vec<Vec<usize>> = (0..cfg().chapters.list.len())
        .map(|ch| {
            runs.iter()
                .flat_map(|r| r.iter())
                .filter(|o| o.ch as usize == ch)
                .map(|o| o.drivers_start)
                .collect()
        })
        .collect();
    BotStats {
        runs: runs.len(),
        rows,
        metric_samples,
        drivers_start_samples,
        cum_bankrupt_13: runs.iter().filter(|r| r.iter().take(3).any(|o| o.bankrupt)).count(),
        cleared: runs.iter().filter(|r| r.get(4).is_some_and(|o| !o.bankrupt)).count(),
    }
}

/// 一个机器人 × 一段种子跑完（多线程按种子切块）。
fn run_range(kind: BotKind, seeds: &[u32], base_json: &str, workers: usize) -> Vec<Vec<ChapterOutcome>> {
    let progress = std::env::var_os("PROGRESS").is_some();
    let chunk = seeds.len().div_ceil(workers.max(1)).max(1);
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for cs in seeds.chunks(chunk) {
            let bj = &base_json;
            handles.push(scope.spawn(move || {
                let mut v = Vec::with_capacity(cs.len());
                for (i, &s) in cs.iter().enumerate() {
                    v.push(play_history(s, kind, bj));
                    if progress && (i + 1) % 25 == 0 {
                        eprintln!("[progress] {} 已完成 {} 个种子", kind.name(), i + 1);
                    }
                }
                v
            }));
        }
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("机器人线程没跑完"))
            .collect()
    })
}

/// 一条验收结论。
struct Check {
    name: String,
    measured: String,
    lo: Option<f64>,
    hi: Option<f64>,
    pass: bool,
}

fn check_num(name: String, measured: f64, decimals: usize, lo: Option<f64>, hi: Option<f64>) -> Check {
    let pass = measured >= lo.unwrap_or(f64::NEG_INFINITY) && measured <= hi.unwrap_or(f64::INFINITY);
    Check { name, measured: format!("{measured:.decimals$}"), lo, hi, pass }
}

fn check_cash(name: String, measured: i64, lo: Option<i64>) -> Check {
    let pass = measured >= lo.unwrap_or(i64::MIN);
    Check {
        name,
        measured: format!("{measured}"),
        lo: lo.map(|v| v as f64),
        hi: None,
        pass,
    }
}

fn cmp_sign(c: &Cmp) -> &'static str {
    match c {
        Cmp::Lt => "<",
        Cmp::Gt => ">",
    }
}

/// 逐条对照 `chapters.targets`。label 区分主跑和留出（留出带前缀）。
fn build_checks(label: &str, s: &BTreeMap<BotKind, BotStats>) -> Vec<Check> {
    let t = &cfg().chapters.targets;
    let def = &s[&BotKind::Default];
    let careless = &s[&BotKind::Careless];
    let contract = &s[&BotKind::Contract];
    let mut out = Vec::new();

    for (k, row) in def.rows.iter().enumerate() {
        out.push(check_num(
            format!("{label}Default 第{}章倒闭率", k + 1),
            row.bankrupt_rate(),
            3,
            Some(0.0),
            Some(t.default_bankrupt_max[k]),
        ));
    }
    out.push(check_num(
        format!("{label}Careless 第1章倒闭率"),
        careless.rows[0].bankrupt_rate(),
        3,
        Some(t.careless_bankrupt_min_ch1),
        None,
    ));
    out.push(check_num(
        format!("{label}Careless 1–3章累计倒闭率"),
        careless.cum_bankrupt_13 as f64 / careless.runs.max(1) as f64,
        3,
        Some(t.careless_cum_bankrupt_min_ch3),
        None,
    ));
    for (k, row) in def.rows.iter().enumerate() {
        for (i, g) in cfg().chapters.list[k].goals.iter().enumerate() {
            out.push(check_num(
                format!(
                    "{label}Default 第{}章目标{}（{} {} {}）达成率",
                    k + 1,
                    i + 1,
                    g.metric,
                    cmp_sign(&g.cmp),
                    g.v
                ),
                row.goal_rates[i],
                3,
                Some(t.goal_rate[0]),
                Some(t.goal_rate[1]),
            ));
        }
    }
    for (k, row) in def.rows.iter().enumerate().skip(1) {
        if let Some(r) = row.carry_ratio {
            out.push(check_num(
                format!("{label}Default 进第{}章司机比", k + 1),
                r,
                3,
                Some(t.carry_min_driver_ratio),
                None,
            ));
        }
        out.push(check_cash(
            format!("{label}Default 进第{}章现金中位", k + 1),
            row.med_cash_start,
            Some(0),
        ));
    }
    // 第 3 章末现金中位数之比：Contract 对 Default（两条路都不是陷阱或白捡）。
    let base_cash = def.rows[2].med_cash_end as f64;
    let ratio = if base_cash > 0.0 {
        contract.rows[2].med_cash_end as f64 / base_cash
    } else if contract.rows[2].med_cash_end > 0 {
        f64::INFINITY
    } else {
        0.0
    };
    out.push(check_num(
        format!("{label}Contract/Default 第3章末现金中位比"),
        ratio,
        3,
        Some(t.contract_vs_none_cash_ratio[0]),
        Some(t.contract_vs_none_cash_ratio[1]),
    ));
    out.push(check_num(
        format!("{label}Default 通关率"),
        def.cleared as f64 / def.runs.max(1) as f64,
        3,
        Some(t.clear_rate[0]),
        Some(t.clear_rate[1]),
    ));
    out
}

fn print_table(title: &str, s: &BotStats) {
    println!("== {title} ==");
    println!("章 | 进入 | 倒闭率 | 进章现金中位 | 目标1达成 | 目标2达成 | 目标3达成 | 章末现金中位 | 章末司机中位 | 章夜数中位 | 进下一章司机比");
    for (k, r) in s.rows.iter().enumerate() {
        let goal = |i: usize| r.goal_rates.get(i).map_or("-".into(), |x| format!("{:.1}%", x * 100.0));
        let carry = r.carry_ratio.map_or("-".into(), |x| format!("{x:.2}"));
        println!(
            "{} | {} | {:.1}% | {} | {} | {} | {} | {} | {} | {} | {}",
            k + 1,
            r.entered,
            r.bankrupt_rate() * 100.0,
            r.med_cash_start,
            goal(0),
            goal(1),
            goal(2),
            r.med_cash_end,
            r.med_drivers_end,
            r.med_nights,
            carry
        );
    }
}

fn print_checks(checks: &[Check]) {
    for c in checks {
        let lo = c.lo.map_or("−∞".into(), |v| format!("{v}"));
        let hi = c.hi.map_or("∞".into(), |v| format!("{v}"));
        println!(
            "{} {} 实测 {} 区间 [{}, {}]",
            if c.pass { "ok  " } else { "FAIL" },
            c.name,
            c.measured,
            lo,
            hi
        );
    }
}

fn main() {
    // 和服务器一样：GAME_CONFIG_DIR 目录下有 city.jsonc 和 games/daijia.jsonc 就用它们跑（试数值用），
    // 缺哪个用哪个的内置默认配置，没设全用仓库默认配置
    if let Some(dir) = std::env::var_os("GAME_CONFIG_DIR") {
        let dir = std::path::PathBuf::from(dir);
        let read = |rel: &str| -> Option<String> {
            match std::fs::read_to_string(dir.join(rel)) {
                Ok(text) => Some(text),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => panic!("读不到 {} 下的 {rel}：{e}", dir.display()),
            }
        };
        let hash = daijia::config::install_all(read("city.jsonc").as_deref(), read("games/daijia.jsonc").as_deref())
            .expect("配置不合法");
        println!("使用配置 {}（哈希 {hash}）", dir.display());
    }
    let t = cfg().chapters.targets.clone();
    let env_u32 = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<u32>().ok());
    let seeds_n = env_u32("SEEDS").unwrap_or(t.seeds).max(1);
    let holdout_on = std::env::var_os("SKIP_HOLDOUT").is_none();
    let main_seeds: Vec<u32> = (1..=seeds_n).collect();
    let holdout_seeds: Vec<u32> = (t.holdout_seeds[0]..=t.holdout_seeds[1]).collect();
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let base_json = new_state_json();

    println!(
        "历史线平衡（主 {} 种子 × {} 机器人，留出 {}–{}{}；SIM_VERSION {}）",
        seeds_n,
        BOTS.len(),
        t.holdout_seeds[0],
        t.holdout_seeds[1],
        if holdout_on { "" } else { "（本次跳过）" },
        daijia::SIM_VERSION
    );
    for (i, c) in cfg().chapters.list.iter().enumerate() {
        let goals = c
            .goals
            .iter()
            .map(|g| format!("{} {} {}", g.metric, cmp_sign(&g.cmp), g.v))
            .collect::<Vec<_>>()
            .join("，");
        println!("  第{}章目标：{}", i + 1, goals);
    }

    let mut main_stats = BTreeMap::new();
    for kind in BOTS {
        let runs = run_range(kind, &main_seeds, &base_json, workers);
        let s = stats_of(&runs);
        print_table(&format!("{} 种子 1–{seeds_n}", kind.name()), &s);
        if kind == BotKind::Default {
            print_metric_dist(&s);
        }
        main_stats.insert(kind, s);
    }
    let mut holdout_stats = BTreeMap::new();
    if holdout_on {
        for kind in BOTS {
            let runs = run_range(kind, &holdout_seeds, &base_json, workers);
            let s = stats_of(&runs);
            print_table(
                &format!(
                    "{} 留出种子 {}–{}",
                    kind.name(),
                    t.holdout_seeds[0],
                    t.holdout_seeds[1]
                ),
                &s,
            );
            holdout_stats.insert(kind, s);
        }
    }

    println!("== 验收（chapters.targets，{}）==", if holdout_on { "主跑 + 留出" } else { "主跑" });
    let mut checks = build_checks("", &main_stats);
    if holdout_on {
        checks.extend(build_checks("留出 ", &holdout_stats));
    }
    print_checks(&checks);
    let fails = checks.iter().filter(|c| !c.pass).count();
    if fails == 0 {
        println!("balance: all targets passed");
    } else {
        println!("balance: {fails} 项不过");
        std::process::exit(1);
    }
}
