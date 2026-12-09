//! 黄金用例回归检查（DS-44）：固定种子 + 操作日志的哈希必须与 golden/cases.json 一致；
//! 任何改动导致哈希变化时，必须同时提升 SIM_VERSION 并更新 golden/cases.json。

use serde::{Deserialize, Serialize};
use simcore::hash::state_hash;
use daijia::json::new_state_json;
use daijia::night::run_night;
use daijia::types::{Input, NightCtx, State};
use daijia::SIM_VERSION;

#[derive(Debug, Serialize, Deserialize)]
struct GoldenFile {
    sim_version: u32,
    cases: Vec<GoldenCase>,
}

#[derive(Debug, Serialize, Deserialize)]
struct GoldenCase {
    name: String,
    seed: u32,
    inputs: Vec<Input>,
    state_hash: String,
    night_hash: String,
}

fn build_specs() -> Vec<(&'static str, u32, Vec<Input>)> {
    // 点名调人用的场所下标（第 6 个场所，确定性取自城市静态数据）。
    let venue = city::city().venues[5] as u32;
    vec![
        ("idle_seed_1", 1, vec![]),
        (
            // 改版前的 manual_assign_and_rest：按 rw-spec §10 改写成点名调人 + 休息。
            "call_zone_and_rest",
            42,
            vec![
                Input::CallZone { tick: 12, lot: venue },
                Input::Rest { tick: 400, driver: 1 },
                Input::Decide { tick: 600, choice: 0 },
            ],
        ),
        (
            // 改版前的 auto_toggle_mid_night：派单开关已删，换成整晚多段休息 + 拍板。
            "rests_and_decide",
            20261119,
            vec![
                Input::Rest { tick: 100, driver: 2 },
                Input::Rest { tick: 1200, driver: 3 },
                Input::Decide { tick: 900, choice: 1 },
            ],
        ),
        ("busy_weekend_seed_777", 777, vec![]),
    ]
}

#[test]
fn golden_cases_match_and_require_version_bump() {
    let base: State = serde_json::from_str(&new_state_json()).expect("new_state");
    let ctx = NightCtx {
        owned_slots: vec![1, 3],
        fare_bonus_pct: 5,
    };

    if std::env::var("UPDATE_GOLDEN").as_deref() == Ok("1") {
        let mut cases = Vec::new();
        for (name, seed, inputs) in build_specs() {
            let res = run_night(&base, &ctx, seed, &inputs);
            cases.push(GoldenCase {
                name: name.to_string(),
                seed,
                inputs,
                state_hash: format!("{:016x}", state_hash(&res.state)),
                night_hash: format!("{:016x}", state_hash(&res)),
            });
        }
        let gf = GoldenFile {
            sim_version: SIM_VERSION,
            cases,
        };
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/cases.json");
        std::fs::create_dir_all(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden")).unwrap();
        std::fs::write(path, serde_json::to_string_pretty(&gf).unwrap() + "\n").unwrap();
        return;
    }

    let raw = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/cases.json"))
        .expect("缺少 tests/golden/cases.json");
    let gf: GoldenFile = serde_json::from_str(&raw).expect("golden JSON 格式错误");

    for case in &gf.cases {
        let res = run_night(&base, &ctx, case.seed, &case.inputs);
        let sh = format!("{:016x}", state_hash(&res.state));
        let nh = format!("{:016x}", state_hash(&res));
        if sh != case.state_hash || nh != case.night_hash {
            assert_ne!(
                SIM_VERSION, gf.sim_version,
                "黄金用例「{}」哈希变化（state {} vs {}, night {} vs {}），但 SIM_VERSION 仍为 {}，请同时提升 SIM_VERSION 并更新 golden/cases.json",
                case.name, sh, case.state_hash, nh, case.night_hash, SIM_VERSION
            );
            panic!(
                "SIM_VERSION 已升至 {}（golden 为 {}），请运行 UPDATE_GOLDEN=1 cargo test -p daijia --test golden 更新黄金用例",
                SIM_VERSION, gf.sim_version
            );
        }
    }
    assert_eq!(
        SIM_VERSION, gf.sim_version,
        "SIM_VERSION ({}) 与 golden/cases.json ({}) 不一致",
        SIM_VERSION, gf.sim_version
    );
}
