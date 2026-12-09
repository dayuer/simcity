//! `Daijia` 走 `simcore::Game` 接口和直接调规则（run_night_with_checkpoints、apply_command）
//! 的结果必须逐字节相同（DS-370）；黄金用例同时核对哈希仍与 cases.json 一致。

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use simcore::{state_hash, CmdError, Game};

use daijia::json::new_state_json;
use daijia::night::run_night_with_checkpoints;
use daijia::types::{Input, NightCtx, NightEnd, State};
use daijia::{Daijia, SIM_VERSION};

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

fn golden_file() -> GoldenFile {
    let raw = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/cases.json"))
        .expect("缺少 tests/golden/cases.json");
    serde_json::from_str(&raw).expect("golden JSON 格式错误")
}

/// 对每个黄金用例：走 Game 接口的 run 和直接调 run_night_with_checkpoints 的
/// hash、checkpoints、result、state 逐字节相同；哈希也和 cases.json 记录的一致。
#[test]
fn interface_run_matches_direct_rules_byte_for_byte() {
    let gf = golden_file();
    assert_eq!(SIM_VERSION, gf.sim_version, "SIM_VERSION 与黄金文件不一致");
    assert_eq!(<Daijia as Game>::SIM_VERSION, SIM_VERSION, "Daijia 的 SIM_VERSION 未跟上");

    let base_json: Value = serde_json::from_str(&new_state_json()).expect("new_state");
    let ctx = NightCtx {
        owned_slots: vec![1, 3],
        fare_bonus_pct: 5,
    };
    let ctx_json = serde_json::to_value(&ctx).expect("ctx 序列化");

    for case in &gf.cases {
        let input_log = serde_json::to_value(&case.inputs).expect("inputs 序列化");

        // 走接口。
        let outcome = Daijia::run(&base_json, &ctx_json, case.seed as u64, &input_log)
            .unwrap_or_else(|e| panic!("用例「{}」接口 run 失败：{e}", case.name));

        // 直接调规则（照 server/src/engine.rs 的做法）。
        let mut st: State = serde_json::from_value(base_json.clone()).expect("start state");
        st.migrate_legacy();
        let (r, checkpoints) = run_night_with_checkpoints(&st, &ctx, case.seed, &case.inputs);
        let mut direct_result = serde_json::to_value(&r).expect("result 序列化");
        direct_result["bankrupt"] = json!(r.end == NightEnd::Bankrupt);
        let direct_state = serde_json::to_value(&r.state).expect("state 序列化");

        assert_eq!(
            outcome.hash,
            format!("{:016x}", state_hash(&r.state)),
            "用例「{}」hash 不一致",
            case.name
        );
        assert_eq!(
            outcome.hash, case.state_hash,
            "用例「{}」哈希与黄金文件不一致（规则变了？）",
            case.name
        );
        assert_eq!(outcome.checkpoints, checkpoints, "用例「{}」checkpoints 不一致", case.name);
        assert_eq!(
            serde_json::to_string(&outcome.result).unwrap(),
            serde_json::to_string(&direct_result).unwrap(),
            "用例「{}」result 字节不一致",
            case.name
        );
        assert_eq!(
            serde_json::to_string(&outcome.state).unwrap(),
            serde_json::to_string(&direct_state).unwrap(),
            "用例「{}」state 字节不一致",
            case.name
        );
        assert!(outcome.ledger.is_empty(), "用例「{}」ledger 应为空（DS-53 未做）", case.name);
        assert_eq!(
            outcome.checkpoint_ticks,
            daijia::config::cfg().night.checkpoint_ticks,
            "用例「{}」checkpoint_ticks 不一致",
            case.name
        );
    }
}

/// 合法命令走接口和直接调 apply_command 的存档字节相同；非法命令返回
/// Rejected（字符串是 sim 错误名的 snake_case）；存档读不出来返回 Invalid。
#[test]
fn apply_command_matches_direct_rules() {
    let base_json: Value = serde_json::from_str(&new_state_json()).expect("new_state");

    // 合法命令：SetFocus 落在正常范围内。
    let cmd = json!({"type": "setFocus", "slots": [0]});
    let via_api = Daijia::apply_command(&base_json, &cmd).expect("setFocus 应当成功");
    let mut st: State = serde_json::from_value(base_json.clone()).expect("start state");
    st.migrate_legacy();
    st.focus = vec![0];
    // 接口和现在服务端的 engine.rs 一样经 to_value 返回：两边都过一遍 Value 再比字节。
    let direct_via_value = serde_json::to_value(&st).expect("state 序列化");
    assert_eq!(
        serde_json::to_string(&via_api).unwrap(),
        serde_json::to_string(&direct_via_value).unwrap(),
        "合法命令后的存档字节应与直接调规则一致"
    );

    // 规则拒绝：新档没有待选 BUFF，PickBuff 被拒；字符串是 sim 的错误名（snake_case）。
    let err = Daijia::apply_command(&base_json, &json!({"type": "pickBuff", "i": 0}))
        .expect_err("pickBuff 应被拒绝");
    assert_eq!(err, CmdError::Rejected("no_buff_offer".to_string()));

    // 命令 JSON 解析失败：bad_command（400）。
    let err = Daijia::apply_command(&base_json, &json!({"type": "noSuchCommand"}))
        .expect_err("未知命令应被拒绝");
    assert_eq!(err, CmdError::Rejected("bad_command".to_string()));

    // 存档读不出来：Invalid（500）。
    let err = Daijia::apply_command(&Value::Null, &cmd).expect_err("空存档应为 Invalid");
    assert!(matches!(err, CmdError::Invalid(_)), "实际是 {err:?}");
}

/// is_over：破产的存档为真，新存档为假。
#[test]
fn is_over_matches_bankruptcy() {
    let fresh: Value = serde_json::from_str(&new_state_json()).expect("new_state");
    assert!(!Daijia::is_over(&fresh), "新存档不应结束");

    let mut st: State = serde_json::from_value(fresh).expect("start state");
    st.bankrupt = true;
    let bankrupt = serde_json::to_value(&st).expect("state 序列化");
    assert!(Daijia::is_over(&bankrupt), "破产存档应结束");
}

/// new_state(seed) 和现在的 initial_state（同一地图种子）结果一致。
#[test]
fn new_state_matches_initial_state_for_same_map_seed() {
    let expected = serde_json::to_value(daijia::new_state()).expect("initial_state");
    let via_api = Daijia::new_state(city::MAP_SEED as u64, &Value::Null);
    assert_eq!(
        serde_json::to_string(&via_api).unwrap(),
        serde_json::to_string(&expected).unwrap(),
        "同一地图种子的初始存档应逐字节一致"
    );

    // 种子 0 退回 MAP_SEED（new_state_with_seed 的既有行为）。
    let via_api_zero = Daijia::new_state(0, &Value::Null);
    assert_eq!(
        serde_json::to_string(&via_api_zero).unwrap(),
        serde_json::to_string(&expected).unwrap()
    );
}

/// start_run 给出的 ctx 和 routes/night.rs 现在拼的字节相同；破产存档被拒。
#[test]
fn start_run_context_shape_matches_night_route() {
    let fresh: Value = serde_json::from_str(&new_state_json()).expect("new_state");
    let env = json!({ "ownedSlots": [1, 3] });

    let ctx = Daijia::start_run(&fresh, 7, &env).expect("正常存档可以开局");
    // routes/night.rs 现在拼的就是这个 json!，序列化字节必须完全一样。
    let expected = json!({
        "ownedSlots": env["ownedSlots"],
        "fareBonusPct": 0,
    });
    assert_eq!(
        serde_json::to_string(&ctx).unwrap(),
        serde_json::to_string(&expected).unwrap(),
        "开局 ctx 字节要和 night 路由拼的完全一样"
    );
    assert_eq!(ctx["fareBonusPct"], json!(0));

    // 破产存档不能开局。
    let mut st: State = serde_json::from_value(fresh).expect("start state");
    st.bankrupt = true;
    let over = serde_json::to_value(&st).expect("state 序列化");
    let err = Daijia::start_run(&over, 7, &env).expect_err("破产存档不能开局");
    assert_eq!(err, CmdError::Rejected("bankrupt".to_string()));
}
