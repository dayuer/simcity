//! 成长名号（历史线 D11）：个体户 → 小车队 → 区级公司 → 连锁品牌 → 江城巨头。
//! 名号按司机数和全城份额从配置 `title.tiers` 取，只在看板显示；
//! `st.ch`（第几章）不再兼任名号，周降级判定已随历史线删除。

use crate::config::cfg;
use crate::types::State;

/// 当前存档的成长名号（借 `cfg()` 的生命周期）。取满足司机数和份额门槛的最后一档；
/// 一档都不满足时是最低档（个体户）。
pub fn title_of(st: &State) -> &str {
    let t = &cfg().title.tiers;
    let share = st.player_share;
    let drivers = st.drivers.len() as u32;
    t.iter()
        .rev()
        .find(|x| drivers >= x.min_drivers && share >= x.min_share)
        .map_or(t[0].n.as_str(), |x| x.n.as_str())
}

#[cfg(test)]
mod tests {
    use crate::types::{new_state, Driver};

    /// 名号跟着公司体量走，不跟章走（历史线任务 3）。
    #[test]
    fn title_follows_company_size_not_chapter() {
        let mut st = new_state();
        assert_eq!(super::title_of(&st), "个体户");
        st.ch = 4; // 章不决定名号
        assert_eq!(super::title_of(&st), "个体户");
        // 体量到了，名号才升
        let tpl = st.drivers[0].clone();
        let fleet = |n: usize, id0: u32| -> Vec<Driver> {
            (0..n)
                .map(|i| {
                    let mut d = tpl.clone();
                    d.id = id0 + i as u32;
                    d
                })
                .collect()
        };
        st.drivers = fleet(8, 100);
        st.player_share = 0.15;
        assert_eq!(super::title_of(&st), "小车队");
        st.player_share = 0.36;
        st.drivers = fleet(80, 200);
        assert_eq!(super::title_of(&st), "江城巨头");
    }
}
