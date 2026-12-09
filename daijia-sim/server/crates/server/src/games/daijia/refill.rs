//! 夜晚储备和出车令的按时间补充（规格 2.3、roadmap B5）。代驾专有。数值在 `config/games/daijia.jsonc` 的 `refill`。
//!
//! 纯函数，时间用 Unix 毫秒，便于单测（当前时刻在 [`crate::base::clock`]）。补充规则：
//! - 每个间隔 +1，不超过上限；
//! - 已到上限时，计时起点跟着当前时间走（到上限后重新计时）：之后消耗一张，计时从消耗的那刻开始；
//! - 奖励可以超过上限：超过上限时不补，也不回退；
//! - 时钟倒退时不做任何补充。
//!
//! 夜晚储备另有每日上限：每个自然日（北京时间）自动补充最多 `charge_daily_max` 晚。
//! 当天额度用完后不再自动补，计时从第二天 0 点重新开始；这期间储备用完只能看 30 秒经营小知识补一晚（`routes/ad.rs`）。

const DAY_MS: i64 = 86_400_000;
/// 北京时间相对 UTC 的偏移（毫秒）。
const BJ_OFFSET_MS: i64 = 8 * 3_600_000;

/// 某个时刻在北京时间是第几天（自 1970-01-01 起）。
pub fn bj_day(ms: i64) -> i32 {
    (ms + BJ_OFFSET_MS).div_euclid(DAY_MS) as i32
}

/// 北京时间第 `day` 天 0 点的 Unix 毫秒。
fn bj_day_start_ms(day: i32) -> i64 {
    i64::from(day) * DAY_MS - BJ_OFFSET_MS
}

/// 按时间补充（出车令用）。返回 (新数量, 新的计时起点)。
pub fn refill(value: i32, at_ms: i64, now_ms: i64, interval_ms: i64, cap: i32) -> (i32, i64) {
    if now_ms <= at_ms {
        return (value, at_ms);
    }
    if value >= cap {
        // 已到上限（或奖励超过上限）：不补，计时起点跟着现在走。
        return (value, now_ms);
    }
    let elapsed = now_ms - at_ms;
    let full = elapsed / interval_ms;
    let missing = (cap - value) as i64;
    if full >= missing {
        // 补满上限的那一刻之后的时间不累计，直接从现在开始计时。
        return (cap, now_ms);
    }
    (value + full as i32, at_ms + full * interval_ms)
}

/// 下一次补充的时刻（毫秒）；已满则为 None（出车令用）。
pub fn next_refill_at(value: i32, at_ms: i64, cap: i32, interval_ms: i64) -> Option<i64> {
    if value >= cap {
        None
    } else {
        Some(at_ms + interval_ms)
    }
}

/// 出车令的补充间隔（毫秒）和上限。
pub fn token_rule() -> (i64, i32) {
    let r = &daijia::config::cfg().refill;
    (r.token_interval_min * 60_000, r.token_cap)
}

/// 夜晚储备的补充规则。
#[derive(Debug, Clone, Copy)]
pub struct ChargeRule {
    pub interval_ms: i64,
    pub cap: i32,
    pub daily_max: i32,
}

impl ChargeRule {
    /// 当前玩法配置里的规则。
    pub fn current() -> Self {
        let r = &daijia::config::cfg().refill;
        ChargeRule {
            interval_ms: r.charge_interval_min * 60_000,
            cap: r.charge_cap,
            daily_max: r.charge_daily_max,
        }
    }
}

/// 夜晚储备和它的计时。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Charges {
    pub value: i32,
    /// 计时起点。
    pub at_ms: i64,
    /// `refilled` 记的是北京时间哪一天。
    pub day: i32,
    /// 那一天已经自动补了几晚。
    pub refilled: i32,
}

impl Charges {
    /// 换到更晚的一天时，当天的自动补充计数清零。
    fn roll_to(&mut self, ms: i64) {
        let d = bj_day(ms);
        if d > self.day {
            self.day = d;
            self.refilled = 0;
        }
    }
}

/// 按时间补充夜晚储备（含每日上限）。
pub fn refill_charges(mut c: Charges, now_ms: i64, r: ChargeRule) -> Charges {
    if now_ms <= c.at_ms {
        return c;
    }
    loop {
        if c.value >= r.cap {
            // 已到上限：不补，计时起点跟着现在走。
            c.at_ms = now_ms;
            c.roll_to(now_ms);
            return c;
        }
        c.roll_to(c.at_ms);
        if c.refilled >= r.daily_max {
            // 当天额度用完：第二天 0 点重新计时。
            let next_day = bj_day_start_ms(c.day + 1);
            if now_ms < next_day {
                return c;
            }
            c.at_ms = next_day;
            continue;
        }
        let tick = c.at_ms + r.interval_ms;
        if tick > now_ms {
            return c;
        }
        c.roll_to(tick);
        c.value += 1;
        c.refilled += 1;
        c.at_ms = tick;
    }
}

/// 下一次自动补充的时刻（毫秒）；已满则为 None。当天额度用完时是第二天 0 点后一个间隔。
pub fn next_charge_at(c: Charges, r: ChargeRule) -> Option<i64> {
    if c.value >= r.cap {
        None
    } else if c.refilled >= r.daily_max {
        Some(bj_day_start_ms(c.day + 1) + r.interval_ms)
    } else {
        Some(c.at_ms + r.interval_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: i64 = 3_600_000;
    const R: ChargeRule = ChargeRule {
        interval_ms: H,
        cap: 5,
        daily_max: 5,
    };
    /// 北京时间某一天的 0 点。
    const D0: i64 = 20_000 * DAY_MS - BJ_OFFSET_MS;

    fn ch(value: i32, at_ms: i64, refilled: i32) -> Charges {
        Charges {
            value,
            at_ms,
            day: bj_day(at_ms),
            refilled,
        }
    }

    #[test]
    fn bj_day_boundary_is_midnight_beijing() {
        assert_eq!(bj_day(D0), bj_day(D0 - 1) + 1);
        assert_eq!(bj_day(D0 + DAY_MS - 1), bj_day(D0));
        assert_eq!(bj_day_start_ms(bj_day(D0 + 5 * H)), D0);
    }

    #[test]
    fn charges_cross_several_periods_and_count_toward_the_day() {
        let c = refill_charges(ch(0, D0 + H, 0), D0 + 4 * H + 100, R);
        assert_eq!((c.value, c.at_ms, c.refilled), (3, D0 + 4 * H, 3));
        assert_eq!(next_charge_at(c, R), Some(D0 + 5 * H));
    }

    #[test]
    fn charges_stop_at_cap_and_restart_the_timer() {
        let c = refill_charges(ch(3, D0 + H, 0), D0 + 9 * H, R);
        assert_eq!((c.value, c.at_ms, c.refilled), (5, D0 + 9 * H, 2));
        assert_eq!(next_charge_at(c, R), None);
    }

    #[test]
    fn spending_from_cap_starts_the_countdown_from_the_spend() {
        let mut c = refill_charges(ch(5, D0, 0), D0 + 10 * H, R);
        c.value -= 1;
        assert_eq!(refill_charges(c, D0 + 11 * H - 1, R).value, 4);
        assert_eq!(refill_charges(c, D0 + 11 * H, R).value, 5);
    }

    #[test]
    fn daily_quota_stops_auto_refill_until_next_day() {
        // 当天已经自动补了 5 晚、储备用完：当天不再补，第二天 0 点重新计时、1 点补第一晚。
        let c = ch(0, D0 + 15 * H, 5);
        assert_eq!(next_charge_at(c, R), Some(D0 + DAY_MS + H));
        let late = refill_charges(c, D0 + 23 * H, R);
        assert_eq!(late.value, 0);
        assert_eq!(next_charge_at(late, R), Some(D0 + DAY_MS + H));
        let just_after_midnight = refill_charges(c, D0 + DAY_MS + H - 1, R);
        assert_eq!(just_after_midnight.value, 0);
        assert_eq!(just_after_midnight.refilled, 0, "换天清零");
        let next = refill_charges(c, D0 + DAY_MS + H, R);
        assert_eq!((next.value, next.refilled), (1, 1));
    }

    #[test]
    fn a_long_absence_refills_at_most_the_daily_quota_per_day() {
        // 上限调大到 20：跨了两天只补当天额度之和。
        let r = ChargeRule { cap: 20, ..R };
        let c = refill_charges(ch(0, D0, 0), D0 + DAY_MS + 12 * H, r);
        assert_eq!(c.value, 10);
        assert_eq!(c.refilled, 5);
    }

    #[test]
    fn the_tick_past_midnight_counts_for_the_new_day() {
        let c = refill_charges(ch(0, D0 - H / 2, 4), D0 + H / 2, R);
        assert_eq!((c.value, c.refilled, c.day), (1, 1, bj_day(D0)));
    }

    #[test]
    fn rewards_above_cap_are_not_reduced_and_not_refilled() {
        let c = refill_charges(ch(7, D0, 0), D0 + 3 * H, R);
        assert_eq!((c.value, c.at_ms), (7, D0 + 3 * H));
        assert_eq!(refill(7, 0, 100 * H, 4 * H, 5), (7, 100 * H));
    }

    #[test]
    fn clock_going_backwards_changes_nothing() {
        let c = ch(2, D0 + 5 * H, 1);
        assert_eq!(refill_charges(c, D0 + 4 * H, R), c);
        assert_eq!(refill(2, 5 * H, 4 * H, H, 5), (2, 5 * H));
    }

    #[test]
    fn tokens_refill_by_interval_up_to_cap() {
        assert_eq!(refill(0, 0, 4 * H, 4 * H, 5), (1, 4 * H));
        assert_eq!(refill(0, 0, 4 * H - 1, 4 * H, 5), (0, 0));
        assert_eq!(refill(3, 0, 100 * H, 4 * H, 5), (5, 100 * H));
        assert_eq!(next_refill_at(5, 0, 5, 4 * H), None);
        assert_eq!(next_refill_at(3, 2 * H, 5, 4 * H), Some(6 * H));
    }

    #[test]
    fn default_config_matches_the_product_rule() {
        let r = ChargeRule::current();
        assert_eq!((r.interval_ms, r.cap, r.daily_max), (H, 5, 5));
    }
}
