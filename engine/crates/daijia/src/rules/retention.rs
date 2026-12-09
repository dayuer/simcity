//! 司机留存与招募广告（v46）。
//!
//! 司机不是买断的固定资产，是有自己经济账的个体：每晚收工时拿这一晚的单位时间净收入
//! （到手 ÷ 在线小时）和空驶率，更新各自的滑动平均，再和城市平均预期比——
//! 收入比不过、空驶太多就掉士气，士气掉到线下就退网（离职摇骰在 night.rs 里）。
//!
//! 玩家维持运力池水位的手段：抽成档（`economy.take_morale` 和到手收入）、冲单奖励（peak）、
//! 控制车队规模（人多单少空驶率就高）、招募广告（本模块）。所有数值在 `config.retention`。

use crate::config::cfg;
use simcore::rng::Rng;
use crate::types::{Driver, State};

/// 一晚收工后更新司机的收入 / 空驶滑动平均，返回收入项 + 空驶项的士气变化。
/// 一晚收工后更新司机的收入 / 空驶滑动平均，返回收入项 + 空驶项的士气变化（支持自定义预期时薪，DS-295）。
pub fn night_update_with_expect(d: &mut Driver, earn: f64, on_min: f64, idle_min: f64, busy_min: f64, expect_hourly: f64) -> i64 {
    let r = &cfg().retention;
    if on_min < r.min_online_min {
        return 0;
    }
    let hourly = (earn / (on_min / 60.0)).max(0.0);
    let work = idle_min + busy_min;
    let idle = if work > 0.0 { idle_min / work } else { 1.0 };
    if d.income_ema <= 0.0 {
        // 第一晚：直接用这一晚的数起步
        d.income_ema = hourly;
        d.idle_ema = idle;
    } else {
        d.income_ema += (hourly - d.income_ema) * r.ema_w;
        d.idle_ema += (idle - d.idle_ema) * r.ema_w;
    }
    income_morale_with_expect(d.income_ema, expect_hourly) + idle_morale(d.idle_ema)
}

/// 一晚收工后更新司机的收入 / 空驶滑动平均，返回收入项 + 空驶项的士气变化。
/// 在线不到 `min_online_min` 的晚上不更新、不加减（早早收工的不算数）。
pub fn night_update(d: &mut Driver, earn: f64, on_min: f64, idle_min: f64, busy_min: f64) -> i64 {
    night_update_with_expect(d, earn, on_min, idle_min, busy_min, cfg().retention.expect_hourly)
}

/// 收入项：时薪比城市预期每高 / 低 10%，士气 ± income_per_10pct，截到上下限（支持自定义预期时薪，DS-295）。
pub fn income_morale_with_expect(income_ema: f64, expect_hourly: f64) -> i64 {
    let r = &cfg().retention;
    let x = (income_ema / expect_hourly - 1.0) * 10.0 * r.income_per_10pct;
    (x.round() as i64).clamp(r.income_morale_min, r.income_morale_max)
}

/// 收入项：时薪比城市预期每高 / 低 10%，士气 ± income_per_10pct，截到上下限。
pub fn income_morale(income_ema: f64) -> i64 {
    income_morale_with_expect(income_ema, cfg().retention.expect_hourly)
}

/// 空驶项：空驶率超过容忍线后，每多 10 个百分点扣 idle_per_10pct，最多扣到下限。
pub fn idle_morale(idle_ema: f64) -> i64 {
    let r = &cfg().retention;
    let over = (idle_ema - r.idle_tol).max(0.0);
    (-(over * 10.0 * r.idle_per_10pct).round() as i64).max(r.idle_morale_min)
}

/// 车队的平均时薪（有收入记录的司机取平均；一个都没有时按新人时薪估算）。
pub fn fleet_hourly(st: &State) -> f64 {
    let xs: Vec<f64> = st
        .drivers
        .iter()
        .map(|d| d.income_ema)
        .filter(|&v| v > 0.0)
        .collect();
    if xs.is_empty() {
        st.drivers
            .first()
            .map(|d| crate::rules::constants::driver_hourly_yuan(st, d))
            .unwrap_or(cfg().retention.expect_hourly)
    } else {
        xs.iter().sum::<f64>() / xs.len() as f64
    }
}

/// 招募广告每次摇骰的来人概率：基础概率 × 车队平均时薪 ÷ 城市预期时薪，截到上限。
pub fn recruit_p(st: &State) -> f64 {
    let r = &cfg().retention;
    (r.recruit_base_p * fleet_hourly(st) / r.expect_hourly).clamp(0.0, r.recruit_p_max)
}

/// 收工时：招募广告还在投放就摇这一晚来了几个人，招进车队，返回新人的名字。
/// 只有投放期间才用随机数，没投广告的晚上随机流不变。
pub fn step_recruit(st: &mut State, rng: &mut Rng) -> Vec<String> {
    if st.recruit_left == 0 {
        return Vec::new();
    }
    st.recruit_left -= 1;
    let r = &cfg().retention;
    let p = recruit_p(st);
    let mut names = Vec::new();
    for _ in 0..r.recruit_tries {
        if rng.frac() < p {
            let d = crate::command::new_plain_driver(st, r.recruit_morale);
            names.push(d.name.clone());
            let note = format!("第{}天看到招募广告来应聘", st.day);
            crate::rules::characters::record_memory(
                st,
                &format!("driver:{}", d.id),
                &d.name,
                "司机",
                0,
                note,
                "冲着收入来的，看重每小时能挣多少。".to_string(),
            );
            st.drivers.push(d);
        }
    }
    names
}

/// 有离职风险的司机数（白天面板提示用）。
pub fn at_risk(st: &State) -> usize {
    st.drivers
        .iter()
        .filter(|d| d.morale < cfg().retention.risk_morale)
        .count()
}
