//! 区域口碑（v49）。
//!
//! 全局口碑（`State.rating`）照旧每单微调、乘在全城单量上；另外 9 个商圈各有一份口碑
//! （`State.zone_rep`，星），收工时按这个商圈今晚的服务打分：
//!
//! - 等车时长：平均等车不超过 `wait_ok_min` 分钟满分，之后每多 1 分钟扣 `wait_per_min` 星；
//! - 取消率：丢单（超时没人接、盟友失约、被对手抢走、事件退单）÷ 下单，每 10 个百分点扣 `cancel_per_10pct` 星；
//! - 司机评分：在这个商圈接到客人的司机星级平均。
//!
//! 三项按权重合成当晚的服务分，口碑向它靠 `ema_w`（单量少的商圈按比例少动）。
//! 口碑决定这个商圈的新单量倍率（`zone_mult`，在 `spawn::zone_lambda` 里乘上去）：
//! 服务好的商圈客人越叫越多，服务差的商圈客人改叫别家。所有数值在 `config.reputation`。

use crate::config::cfg;
use crate::ledger::{zone_idx, ZoneAcc, ZONE_KEYS};
use city::Zone;
use crate::types::State;

/// 某商圈当前的口碑（星）。旧档没有这份数据时按初始值算。
pub fn zone_rep(st: &State, z: Zone) -> f64 {
    st.zone_rep.get(zone_idx(z)).copied().unwrap_or(cfg().reputation.start)
}

/// 口碑换算成新单倍率。
pub fn mult_of(rep: f64) -> f64 {
    let r = &cfg().reputation;
    (1.0 + (rep - r.neutral) * r.mult_per_star).clamp(r.mult_min, r.mult_max)
}

/// 某商圈的新单倍率。
pub fn zone_mult(st: &State, z: Zone) -> f64 {
    mult_of(zone_rep(st, z))
}

/// 一个商圈一晚的服务分（星）。没有下单的商圈返回 None（口碑不动）。
pub fn service_score(a: &ZoneAcc) -> Option<f64> {
    let r = &cfg().reputation;
    if a.orders == 0 && a.lost == 0 {
        return None;
    }
    let wait_s = if a.wait_n > 0 {
        let w = a.wait_sum / f64::from(a.wait_n);
        5.0 - (w - r.wait_ok_min).max(0.0) * r.wait_per_min
    } else {
        // 一单都没接到：等待项按最差算
        1.0
    };
    let cancel = f64::from(a.lost) / f64::from(a.orders.max(a.lost).max(1));
    let cancel_s = 5.0 - cancel * 10.0 * r.cancel_per_10pct;
    let driver_s = if a.wait_n > 0 { a.stars_sum / f64::from(a.wait_n) } else { r.neutral };
    let s = r.w_wait * wait_s.clamp(1.0, 5.0) + r.w_cancel * cancel_s.clamp(1.0, 5.0) + r.w_driver * driver_s.clamp(1.0, 5.0);
    Some(s.clamp(1.0, 5.0))
}

/// 收工时更新各商圈口碑。返回 (商圈, 服务分) 列表，没下单的商圈不在里面。
pub fn close_night(st: &mut State, acc: &[ZoneAcc]) -> Vec<Option<f64>> {
    let r = &cfg().reputation;
    if st.zone_rep.len() != ZONE_KEYS.len() {
        st.zone_rep = vec![r.start; ZONE_KEYS.len()];
    }
    let mut scores = Vec::with_capacity(ZONE_KEYS.len());
    for (i, a) in acc.iter().enumerate().take(ZONE_KEYS.len()) {
        let s = service_score(a);
        if let Some(s) = s {
            let w = r.ema_w * (f64::from(a.orders) / r.full_orders).min(1.0);
            let rep = st.zone_rep[i] + (s - st.zone_rep[i]) * w;
            // 存两位小数，存档稳定、前端好显示
            st.zone_rep[i] = (rep.clamp(1.0, 5.0) * 100.0).round() / 100.0;
        }
        scores.push(s);
    }
    scores
}
