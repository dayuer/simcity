//! 合纵、连横与吞并规则（W6 / DS-226，江城第一 §3.5、§4.2）。
//! - 连横：与保险、银行、4S 店、酒企签跨界渠道合作（平台入口由服务商合同控制，历史线 D7）。
//! - 合纵：与同城小公司结盟（溢出订单轮流分给所有盟友并分账、统一价格不打价格战、小概率可能被背叛）。
//! - 吞并：当对手现金流断裂（cash <= ACQUIRE_CASH_THRESHOLD）时收购，接收对方司机（士气需磨合）与商户合同。

use crate::config::cfg;
use city::Zone;
use crate::rules::rivals::RivalCompany;
use crate::types::State;


pub use crate::config::ChannelDef;

pub fn channel_def(key: &str) -> Option<&'static ChannelDef> {
    cfg().alliance.channels.iter().find(|c| c.key == key)
}

/// 结盟/吞并是否已解锁：第 2 章起（待确认 #7：复用现有结盟，门槛从「万象进城」改成按章），且用户、司机规模达标。
pub fn alliance_unlocked(st: &State) -> bool {
    let a = &cfg().alliance;
    st.ch >= 1 && st.users >= a.min_users && st.drivers.len() as u32 >= a.min_drivers
}

/// 连横渠道合作是否已解锁（第 2 章起，门槛比结盟更高）。
pub fn channels_unlocked(st: &State) -> bool {
    let a = &cfg().alliance;
    st.ch >= 1 && st.users >= a.channel_min_users && st.drivers.len() as u32 >= a.channel_min_drivers
}

pub fn acquire_cost(r: &RivalCompany) -> i64 {
    cfg().alliance.acquire_base_cost + i64::from(r.drivers) * cfg().alliance.acquire_per_driver_cost
}

pub fn channel_demand_mult(st: &State) -> f64 {
    let mut m = 1.0;
    for k in &st.channel_partners {
        if let Some(def) = channel_def(k) {
            m *= def.demand_mult;
        }
    }
    m
}

pub fn channel_zone_mult(st: &State, z: Zone) -> f64 {
    let zk = z.as_str();
    let mut m = 1.0;
    for k in &st.channel_partners {
        if let Some(def) = channel_def(k) {
            if def.zones.iter().any(|z| z == zk) {
                m *= def.zone_mult;
            }
        }
    }
    m
}

pub fn acquired_zone_mult(st: &State, z: Zone) -> f64 {
    let zk = z.as_str();
    let cnt = st.acquired_zones.iter().filter(|s| s.as_str() == zk).count();
    if cnt == 0 {
        1.0
    } else {
        (1.0 + 0.10 * cnt as f64).min(1.35)
    }
}
