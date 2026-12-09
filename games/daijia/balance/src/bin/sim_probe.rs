//! 因果体检（规格 docs/superpowers/specs/2026-11-29-balance-causality-probe-design.md）。
//! 用法（在 server/ 下）：cargo run --release -p balance --bin sim_probe
//!   GAME_CONFIG_DIR=<目录>  用另一份配置跑（目录下有 city.jsonc 和 games/daijia.jsonc，缺哪个用默认）
//!   PROBE=<id>              只跑一条（不写报告文件）
//!   SEEDS=<n>               缩小样本（不写报告文件）
//! 有任何「反向」时退出码为 1。

use balance::probe::{judge, load, run_seed, SeedRun, PROBES_JSONC};
use balance::report::{line, markdown, Header};
use balance::stats::ProbeVerdict;
use daijia::types::State;

fn main() {
    let hash = match std::env::var_os("GAME_CONFIG_DIR") {
        Some(dir) => {
            let dir = std::path::PathBuf::from(dir);
            let read = |rel: &str| -> Option<String> {
                match std::fs::read_to_string(dir.join(rel)) {
                    Ok(text) => Some(text),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                    Err(e) => panic!("读不到 {} 下的 {rel}：{e}", dir.display()),
                }
            };
            daijia::config::install_all(read("city.jsonc").as_deref(), read("games/daijia.jsonc").as_deref())
                .expect("配置不合法")
        }
        None => daijia::config::install_all(None, None).expect("默认配置"),
    };
    let only = std::env::var("PROBE").ok();
    let seeds_override = std::env::var("SEEDS").ok().and_then(|v| v.parse::<u32>().ok());

    let mut probes = load(PROBES_JSONC).unwrap_or_else(|e| panic!("{e}"));
    if let Some(id) = &only {
        probes.retain(|p| &p.id == id);
        assert!(!probes.is_empty(), "清单里没有体检 {id}");
    }
    if let Some(n) = seeds_override {
        for p in &mut probes {
            p.seeds = n;
        }
    }

    let base: State = serde_json::from_str(&daijia::json::new_state_json()).expect("new_state");
    let workers = std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(4);

    let mut results = Vec::new();
    for p in &probes {
        let chunk = p.seeds.div_ceil(workers);
        let runs: Vec<SeedRun> = std::thread::scope(|scope| {
            let hs: Vec<_> = (0..workers)
                .filter_map(|w| {
                    let s0 = w * chunk + 1;
                    let s1 = ((w + 1) * chunk).min(p.seeds);
                    (s0 <= s1).then(|| {
                        let base = &base;
                        scope.spawn(move || (s0..=s1).map(|s| run_seed(p, s, base)).collect::<Vec<_>>())
                    })
                })
                .collect();
            hs.into_iter().flat_map(|h| h.join().expect("体检线程")).collect()
        });
        let r = judge(p, &runs);
        println!("{}", line(&r));
        results.push(r);
    }

    if only.is_none() && seeds_override.is_none() {
        let md = markdown(&Header { config_hash: &hash, sim_version: daijia::SIM_VERSION }, &results);
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/balance/causality-report.md");
        std::fs::create_dir_all(std::path::Path::new(path).parent().expect("报告目录")).expect("建报告目录");
        std::fs::write(path, md).expect("写报告");
        println!("报告已写入 docs/balance/causality-report.md");
    }

    if results.iter().any(|r| r.verdict == ProbeVerdict::Reverse) {
        eprintln!("因果体检有反向项！");
        std::process::exit(1);
    }
}
