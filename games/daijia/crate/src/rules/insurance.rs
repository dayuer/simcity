//! 代驾责任险（历史线任务 18，D8 第 10 条缩小版）。
//!
//! - 计费二选一：按单（每完成一单从司机收入代扣 `per_order`）或按人包月
//!   （公司按人头每月付 `monthly_per_head`）。`InsPlan::None` 是没买。
//! - 承保：买了保险、保险方没解约、这个司机出险次数没满 `max_strikes`，
//!   三者都占，事故赔付里「代驾责任险」那一层才赔；否则那层为 0，公司自掏。
//! - 解约：当月理赔 ÷ 保费 > `bad_ratio` 算赔付率过高，连续 `bad_months_drop`
//!   个月过高，保险方解约（`ins_dropped`），本局买不了；跳年换保险方后清除。
//! - 免责只做「私了不赔」一项：拍板里的私了/息事宁人是公司直接掏钱，不走保险、
//!   不进理赔账。「超时超距不赔」「30 分钟内报案」依赖事故没有的时长和距离字段，
//!   不做（D8 第 10 条）。
//!
//! 月度结账和合同月度用同一个 `month_boundary`（按日历跨月，不是每 30 晚）。
//! 第 4 章的固定日期全城事故（江城九年 9 月 12 日）的慰问拍板卡也在这里触发。

use crate::config::cfg;
use crate::types::{InsPlan, MorningCard, State};

/// 这位司机现在出事，代驾责任险这一层赔不赔：买了保险、保险方没解约、
/// 这个司机出险次数没满 `max_strikes`，三者都占才行。
pub fn covers(st: &State, driver_id: u32) -> bool {
    if st.ins_dropped || st.ins_plan == InsPlan::None {
        return false;
    }
    st.ins_strikes.get(&driver_id).copied().unwrap_or(0) < cfg().insurance.max_strikes
}

/// 记一笔出险：司机出险次数 +1，理赔金额（代驾责任险那层实际赔的，可能为 0——
/// 车主两层兜住了）进当月理赔账。出险即计数，赔付分层在 `accident::settle`。
pub fn claim(st: &mut State, driver_id: u32, paid: i64) {
    *st.ins_strikes.entry(driver_id).or_insert(0) += 1;
    st.ins_claims_month += paid;
}

/// 按单保费：司机这一单要从收入里代扣的保险费。没按单买、解约或这个司机
/// 不在保时为 0（不参保就不扣钱）。包月计划下司机不按单交。
pub fn per_order_premium(st: &State, driver_id: u32) -> i64 {
    if st.ins_plan == InsPlan::PerOrder && covers(st, driver_id) {
        cfg().insurance.per_order
    } else {
        0
    }
}

/// 月度结账（历史线任务 18）：先结刚过完的这个月——赔付率（理赔 ÷ 保费）过高
/// 就累计 `ins_bad_months`，好的月份清零，连续 `bad_months_drop` 个月解约；
/// 再收新月保费（按人包月公司月付，进新月账；按单的单晚逐单代扣，不动）。
/// 返回（本晚收的保费, 是否解约）给调用方记现金和写结算行。
pub fn month_close(st: &mut State) -> (i64, bool) {
    let ins = &cfg().insurance;
    // 保费为 0 而理赔 > 0（全员出险满、没再收钱还赔了）按无穷大算，式子天然成立
    let bad = st.ins_claims_month as f64 > ins.bad_ratio * st.ins_premium_month as f64;
    st.ins_bad_months = if bad { st.ins_bad_months + 1 } else { 0 };
    let dropped = st.ins_bad_months >= ins.bad_months_drop;
    if dropped {
        st.ins_dropped = true;
    }
    st.ins_claims_month = 0;
    st.ins_premium_month = 0;
    let charged = match st.ins_plan {
        // 解约后不再收包月保费（也没有承保义务了）
        InsPlan::MonthlyPerHead if !st.ins_dropped => {
            let p = ins.monthly_per_head * st.drivers.len() as i64;
            st.ins_premium_month += p;
            p
        }
        _ => 0,
    };
    (charged, dropped)
}

/// 固定日期的全城事故（历史线任务 18）：配置 `chapter_events.fatal.date` 那天凌晨，
/// 快马司机赶去接单的路上被撞身亡。全城的大事，不是夜鹰自己的事故（随机事故照旧）。
/// 覆盖那段时间的夜晚（出事日凌晨 = 前一晚收工的时间）结算后，把慰问拍板卡插到
/// 晨间卡队首。同一张卡不重复插；跳年清卡后日期早已过去，不会再出。
pub fn maybe_fatal(st: &mut State) {
    let f = &cfg().chapter_events.fatal;
    let Some(ordinal) = city::calendar::ordinal(f.date.y, f.date.m, f.date.d) else {
        return;
    };
    if st.date == ordinal && !st.morning_q.iter().any(|c| matches!(c, MorningCard::Condolence)) {
        st.morning_q.insert(0, MorningCard::Condolence);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::new_state;

    #[test]
    fn coverage_needs_plan_no_drop_and_strikes_left() {
        let mut s = new_state();
        let id = s.drivers[0].id;
        assert!(covers(&s, id), "默认按单买，新司机在保");
        // 没买
        s.ins_plan = InsPlan::None;
        assert!(!covers(&s, id));
        // 解约
        s.ins_plan = InsPlan::MonthlyPerHead;
        s.ins_dropped = true;
        assert!(!covers(&s, id));
        // 出险满
        s.ins_dropped = false;
        s.ins_strikes.insert(id, cfg().insurance.max_strikes);
        assert!(!covers(&s, id), "出险满 max_strikes 的司机不再承保");
        // 没出过险的司机查不到次数，按 0 次算（在保）
        assert!(covers(&s, id + 1));
    }

    #[test]
    fn claims_accrue_strikes_and_month_money() {
        let mut s = new_state();
        let id = s.drivers[0].id;
        claim(&mut s, id, 500);
        claim(&mut s, id, 0); // 车主两层兜住、责任险实赔 0，出险次数照记
        assert_eq!(s.ins_strikes.get(&id), Some(&2));
        assert_eq!(s.ins_claims_month, 500);
    }

    #[test]
    fn monthly_premium_is_charged_at_month_close() {
        let mut s = new_state();
        s.ins_plan = InsPlan::MonthlyPerHead;
        let (charged, dropped) = month_close(&mut s);
        assert_eq!(charged, cfg().insurance.monthly_per_head * s.drivers.len() as i64);
        assert_eq!(s.ins_premium_month, charged);
        assert!(!dropped);
        // 按单计划不在月结时收钱（单晚逐单代扣）
        s.ins_plan = InsPlan::PerOrder;
        let (charged, _) = month_close(&mut s);
        assert_eq!(charged, 0);
        // 没买也不收
        s.ins_plan = InsPlan::None;
        let (charged, _) = month_close(&mut s);
        assert_eq!(charged, 0);
    }

    #[test]
    fn fatal_card_fires_once_on_the_configured_date() {
        let mut s = new_state();
        let f = &cfg().chapter_events.fatal;
        let Some(day) = city::calendar::ordinal(f.date.y, f.date.m, f.date.d) else {
            panic!("fatal.date 应是合法日期");
        };
        // 出事日凌晨属于前一晚：那晚收工后日期 +1 到出事日，卡插队首
        s.date = day - 1;
        maybe_fatal(&mut s);
        assert!(!s.morning_q.iter().any(|c| matches!(c, MorningCard::Condolence)));
        s.date = day;
        maybe_fatal(&mut s);
        assert!(matches!(s.morning_q.first(), Some(MorningCard::Condolence)));
        // 同一张卡不重复插
        maybe_fatal(&mut s);
        assert_eq!(s.morning_q.iter().filter(|c| matches!(c, MorningCard::Condolence)).count(), 1);
    }
}
