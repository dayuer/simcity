//! 新旧日历的需求倍率对比（DS-391 平衡重调的量化工具）：
//! 按开局后前 40 晚 / 前 450 晚，分别算旧日历（16 晚节日循环 + 4 晚一季 + 每晚按季节权重抽天气）
//! 和新日历（真实日历，天气和节日由日期 + 地图种子决定）的平均需求倍率。
//! 需求倍率只取进总单量的三项：星期曲线 × 天气 dem × 节日 dem（商圈倍率不改总单量）。
//! 用法：cargo run --release -p daijia --bin cal_compare

use daijia::calendar::{day_info, demand_dow, react};
use daijia::config::cfg;
use daijia::types::new_state;

fn main() {
    let st = new_state();
    let dm = &cfg().demand;
    let dow_mult = &cfg().economy.dow_mult;
    // 历史线任务 2 起 day_info 读 st.date：探针把 day 和 date 一起推（跳年前一一对应）。
    let start = city::calendar::ordinal(2, 5, 2).expect("开局日合法");
    let at = |st: &daijia::types::State, d: u32| {
        let mut p = st.clone();
        p.day = d;
        p.date = start + d - 1;
        day_info(&p)
    };

    // 旧日历的表（改动前的 config/gameplay.jsonc，git b4b9c05~1）。
    let old_hol: [(u32, f64); 10] =
        [(2, 1.15), (4, 1.35), (6, 1.2), (7, 1.1), (10, 1.2), (11, 1.45), (12, 0.75), (13, 1.2), (14, 1.15), (15, 2.0)];
    let old_hol_dem = |d: u32| -> f64 {
        let key = (d - 1) % 16 + 1;
        old_hol.iter().find(|(k, _)| *k == key).map_or(1.0, |&(_, v)| v)
    };
    // 旧天气：每 4 晚一季（春夏秋冬循环），按季节权重抽，取期望 dem。
    // spring(sun4 cloud3 rain3 fog1) summer(sun5 cloud2 rain2 storm2)
    // autumn(sun5 cloud3 rain2 fog2) winter(sun3 cloud3 snow3 fog2)
    let old_wx_dem = [12.15 / 11.0, 12.70 / 11.0, 12.95 / 12.0, 12.70 / 11.0];
    let old_season = |d: u32| -> usize { ((d - 1) / 4) as usize % 4 };

    let n_max = 450u32;
    let mut sums = [0.0f64; 2]; // [old, new]
    let mut hol_nights = [0u32; 2];
    let mut rows = Vec::new();
    for d in 1..=n_max {
        let old = dow_mult[(d - 1) as usize % 7] * old_wx_dem[old_season(d)] * old_hol_dem(d);
        if old_hol_dem(d) != 1.0 {
            hol_nights[0] += 1;
        }
        let info = at(&st, d);
        let r = react(&info);
        let new = dow_mult[demand_dow(&info)] * r.dem;
        if r.hol_dem != 1.0 {
            hol_nights[1] += 1;
        }
        sums[0] += old;
        sums[1] += new;
        if d <= 40 || [110, 111, 112, 141, 142, 143, 144, 274, 284, 285].contains(&d) {
            rows.push((d, old, new));
        }
        if d == 40 {
            println!("前 40 晚：旧日历平均需求倍率 {:.4}（节日 {} 晚），新日历 {:.4}（节日 {} 晚），比值 新/旧 = {:.4}",
                sums[0] / 40.0, hol_nights[0], sums[1] / 40.0, hol_nights[1], sums[1] / sums[0]);
            println!("  旧 = 星期 {:.4} × 天气期望 {:.4} × 节日 {:.4}；新 = 星期 {:.4} × 天气+节日 {:.4}",
                (0..40u32).map(|i| dow_mult[(i % 7) as usize]).sum::<f64>() / 40.0,
                (0..40u32).map(|i| old_wx_dem[((i / 4) % 4) as usize]).sum::<f64>() / 40.0,
                (1..=40u32).map(old_hol_dem).sum::<f64>() / 40.0,
                (1..=40u32).map(|d| { let i = at(&st, d); dow_mult[demand_dow(&i)] }).sum::<f64>() / 40.0,
                (1..=40u32).map(|d| react(&at(&st, d)).dem).sum::<f64>() / 40.0);
        }
    }
    println!("前 450 晚：旧日历平均需求倍率 {:.4}（节日 {} 晚），新日历 {:.4}（节日 {} 晚），比值 新/旧 = {:.4}",
        sums[0] / 450.0, hol_nights[0], sums[1] / 450.0, hol_nights[1], sums[1] / sums[0]);
    println!("\n关键夜晚（d, 旧倍率, 新倍率）：");
    for (d, o, n) in &rows {
        println!("  d={d:>3}  旧 {o:.3}  新 {n:.3}");
    }
    let _ = &dm;
}
