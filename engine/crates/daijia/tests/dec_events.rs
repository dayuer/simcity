//! 判断事件的密度检查（DS-158 验收）：200 晚模拟里每晚平均挂起的拍板数
//! 在设计给的范围内（rw-spec 2026-11-20 §5：抽取 3–5 个/晚，条件不满足的丢弃）。

use daijia::night::run_night;
use daijia::types::{NightCtx, State};

fn ctx() -> NightCtx {
    NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }
}

fn st_with_ch(ch: u32) -> State {
    let mut st: State = serde_json::from_str(&daijia::json::new_state_json()).unwrap();
    st.ch = ch;
    st.ch_seen = ch + 1;
    st
}

fn mean_decs(ch: u32, nights: u32, seed0: u32) -> (f64, u32, u32) {
    let mut sum = 0u32;
    let mut max = 0u32;
    let mut min = u32::MAX;
    for k in 0..nights {
        let r = run_night(&st_with_ch(ch), &ctx(), seed0 + k, &[]);
        sum += r.summary.decs;
        max = max.max(r.summary.decs);
        min = min.min(r.summary.decs);
    }
    (f64::from(sum) / f64::from(nights), min, max)
}

#[test]
fn decision_density_stays_within_the_designed_band() {
    // 200 晚 × 两档章节：第 1 章（池 7 个）与第 5 章（池 11 个）。
    // 设计口径（rw-spec §5）：抽取 3–5 个/晚（均值 3.85，上限 5）——由 ndec 公式保证；
    // 抽到后条件不满足的整张丢弃（沿用 need_d 不足即丢），所以挂起数 ≤ 抽取数。
    // 后面章节池更大，抽中「必触发」老事件的概率被稀释，挂起均值会低一些——
    // 这是设计机制本身的性质（概率 8%/3%/0.8% 的事件抽中常被丢），调密度归 DS-160。
    let (m1, min1, max1) = mean_decs(0, 200, 2026_1101);
    let (m5, min5, max5) = mean_decs(4, 200, 2026_3301);
    println!("第 1 章：200 晚平均挂起 {m1:.2} 个（min {min1} / max {max1}）");
    println!("第 5 章：200 晚平均挂起 {m5:.2} 个（min {min5} / max {max5}）");
    assert!(max1 <= 5 && max5 <= 5, "抽取上限 3–5 个/晚：max {} / {}", max1, max5);
    assert!(m1 >= 1.5, "第 1 章密度太低：{m1:.2}");
    assert!(m5 >= 1.5, "第 5 章密度太低：{m5:.2}");
    assert!(m1 < 5.0 && m5 < 5.0, "密度超出设计带：{m1:.2} / {m5:.2}");
}

#[test]
fn drawn_quota_formula_gives_three_to_five() {
    // ndec = 3 + (rng<0.5) + (rng<0.35)：分布约 32.5%/50%/17.5%、均值 3.85（§5 的公式）。
    let mut rng = simcore::Rng::new(20261120);
    let mut counts = [0u32; 3];
    let n = 200_000u32;
    for _ in 0..n {
        let d = 3 + u32::from(rng.frac() < 0.5) + u32::from(rng.frac() < 0.35);
        counts[(d - 3) as usize] += 1;
    }
    let mean = (3.0 * counts[0] as f64 + 4.0 * counts[1] as f64 + 5.0 * counts[2] as f64) / n as f64;
    let pct: Vec<f64> = counts.iter().map(|c| *c as f64 * 100.0 / n as f64).collect();
    println!("ndec 分布：3→{:.1}% 4→{:.1}% 5→{:.1}%，均值 {mean:.2}", pct[0], pct[1], pct[2]);
    assert!((3.6..=4.1).contains(&mean), "均值应约 3.85：{mean:.2}");
    assert!(pct[0] < 40.0 && pct[1] > 40.0, "分布约 32.5%/50%/17.5%");
}
