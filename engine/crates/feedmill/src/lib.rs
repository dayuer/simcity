//! 饲料加工坊模拟内核：实现 simcore::Game 确定性接口。
//! 工艺链严格对应厂房平面图：
//! 西南地磅进场 → 右转西门卸料 → 东北办公室取样测水 → 8道流水线（含高架配料与碎屑回流） → 东门装车发运 → 东南门离场。

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use simcore::{state_hash, CmdError, Game, LedgerEntry, Rng, RunOutcome};

pub const DEFAULT_JSONC: &str = include_str!("../../../../config/games/feedmill.jsonc");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedMillConfig {
    pub economy: EconomyCfg,
    pub quality: QualityCfg,
    pub production: ProductionCfg,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EconomyCfg {
    pub initial_cash: i64,
    pub corn_price_per_ton: f64,
    pub pellet_price_per_ton: f64,
    pub truck_base_tons: f64,
    pub daily_fixed_cost: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualityCfg {
    pub max_moisture_pct: f64,
    pub moisture_range: [f64; 2],
    pub excess_moisture_penalty_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductionCfg {
    pub stages: Vec<String>,
    pub yield_rate: f64,
    pub crumb_recycle_rate: f64,
    pub shipping_pallets_per_truck: u32,
    pub tons_per_pallet: f64,
}

pub fn strip_jsonc_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for line in input.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

pub fn load_default_config() -> Result<FeedMillConfig, String> {
    let clean = strip_jsonc_comments(DEFAULT_JSONC);
    serde_json::from_str(&clean).map_err(|e| format!("feedmill config parse error: {e}"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedMillState {
    pub day: u32,
    pub cash: i64,
    pub raw_corn_tons: f64,
    pub finished_pellet_tons: f64,
    pub total_trucks_weighed: u32,
    pub total_trucks_shipped: u32,
    pub last_moisture_pct: f64,
    pub quality_passed: bool,
    pub line_speed_level: u32,
    pub over: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FeedMillCmd {
    UpgradeLineSpeed,
    OrderCornTruck { trucks: u32 },
}

pub struct FeedMillGame;

impl Game for FeedMillGame {
    const ID: &'static str = "feedmill";
    const SIM_VERSION: u32 = 1;

    fn new_state(_seed: u64, _opts: &Value) -> Value {
        let cfg = load_default_config().expect("valid embedded feedmill config");
        let st = FeedMillState {
            day: 1,
            cash: cfg.economy.initial_cash,
            raw_corn_tons: 12.0,
            finished_pellet_tons: 0.0,
            total_trucks_weighed: 0,
            total_trucks_shipped: 0,
            last_moisture_pct: 13.4,
            quality_passed: true,
            line_speed_level: 1,
            over: false,
        };
        serde_json::to_value(st).expect("serialize FeedMillState")
    }

    fn apply_command(state: &Value, cmd: &Value) -> Result<Value, CmdError> {
        let mut st: FeedMillState =
            serde_json::from_value(state.clone()).map_err(|e| CmdError::Invalid(e.to_string()))?;
        let parsed: FeedMillCmd =
            serde_json::from_value(cmd.clone()).map_err(|e| CmdError::Invalid(e.to_string()))?;

        match parsed {
            FeedMillCmd::UpgradeLineSpeed => {
                let cost = 4500_i64 * (st.line_speed_level as i64);
                if st.cash < cost {
                    return Err(CmdError::Rejected("现金不足，无法升级产线".into()));
                }
                st.cash -= cost;
                st.line_speed_level += 1;
            }
            FeedMillCmd::OrderCornTruck { trucks } => {
                if trucks == 0 || trucks > 4 {
                    return Err(CmdError::Rejected("单日进料车数需在 1~4 之间".into()));
                }
                let cfg = load_default_config().map_err(CmdError::Invalid)?;
                let est_cost = (cfg.economy.truck_base_tons
                    * cfg.economy.corn_price_per_ton
                    * (trucks as f64)
                    * 0.2) as i64;
                if st.cash < est_cost {
                    return Err(CmdError::Rejected("定金不足，无法预约进料车".into()));
                }
                st.cash -= est_cost;
                st.raw_corn_tons += cfg.economy.truck_base_tons * (trucks as f64);
                st.total_trucks_weighed += trucks;
            }
        }
        serde_json::to_value(st).map_err(|e| CmdError::Invalid(e.to_string()))
    }

    fn start_run(state: &Value, _seed: u64, env: &Value) -> Result<Value, CmdError> {
        let st: FeedMillState =
            serde_json::from_value(state.clone()).map_err(|e| CmdError::Invalid(e.to_string()))?;
        if st.over {
            return Err(CmdError::Rejected("工厂已停产，无法开启新生产日".into()));
        }
        Ok(json!({
            "day": st.day,
            "weather": env.get("weather").cloned().unwrap_or(json!("clear")),
        }))
    }

    fn run(start: &Value, _ctx: &Value, seed: u64, _input: &Value) -> Result<RunOutcome, String> {
        let cfg = load_default_config()?;
        let mut st: FeedMillState =
            serde_json::from_value(start.clone()).map_err(|e| e.to_string())?;
        let mut rng = Rng::new((seed as u32) ^ st.day.wrapping_mul(0x9E37_79B9));

        // 1. 地磅进车 + 取样测水分
        let arrived_tons = cfg.economy.truck_base_tons + (rng.frac() - 0.5) * 1.2;
        let lo = cfg.quality.moisture_range[0];
        let hi = cfg.quality.moisture_range[1];
        let moisture = lo + rng.frac() * (hi - lo);
        let moisture_rounded = (moisture * 10.0).round() / 10.0;
        st.last_moisture_pct = moisture_rounded;
        st.quality_passed = moisture_rounded <= cfg.quality.max_moisture_pct;

        let effective_tons = if st.quality_passed {
            arrived_tons
        } else {
            let excess = moisture_rounded - cfg.quality.max_moisture_pct;
            let penalty = (excess * cfg.quality.excess_moisture_penalty_pct / 100.0).min(0.15);
            arrived_tons * (1.0 - penalty)
        };
        st.raw_corn_tons += effective_tons;
        st.total_trucks_weighed += 1;

        // 2. 8道流水线加工（含碎屑回流二次制粒）
        let max_capacity = 26.0 * (1.0 + 0.25 * ((st.line_speed_level - 1) as f64));
        let processed_corn = st.raw_corn_tons.min(max_capacity);
        st.raw_corn_tons -= processed_corn;
        let produced_pellets = processed_corn * cfg.production.yield_rate;
        let recycled_crumbs = produced_pellets * cfg.production.crumb_recycle_rate;
        st.finished_pellet_tons += produced_pellets;

        // 3. 东大门满载装车发运（4托盘/车）
        let truck_load_tons =
            (cfg.production.shipping_pallets_per_truck as f64) * cfg.production.tons_per_pallet;
        let mut shipped_trucks = 0_u32;
        let mut shipped_tons = 0.0_f64;
        while st.finished_pellet_tons >= truck_load_tons {
            st.finished_pellet_tons -= truck_load_tons;
            shipped_trucks += 1;
            shipped_tons += truck_load_tons;
        }
        st.total_trucks_shipped += shipped_trucks;

        // 4. 财务结算
        let corn_cost = (effective_tons * cfg.economy.corn_price_per_ton).round() as i64;
        let revenue = (shipped_tons * cfg.economy.pellet_price_per_ton).round() as i64;
        let fixed_cost = cfg.economy.daily_fixed_cost;
        let net_profit = revenue - corn_cost - fixed_cost;
        st.cash += net_profit;
        st.day += 1;
        if st.cash < -50000 {
            st.over = true;
        }

        let state_val = serde_json::to_value(&st).map_err(|e| e.to_string())?;
        let hash = format!("{:016x}", state_hash(&state_val));
        let result = json!({
            "day": st.day - 1,
            "weighed_tons": (arrived_tons * 10.0).round() / 10.0,
            "moisture_pct": moisture_rounded,
            "quality_passed": st.quality_passed,
            "processed_corn_tons": (processed_corn * 10.0).round() / 10.0,
            "produced_pellet_tons": (produced_pellets * 10.0).round() / 10.0,
            "recycled_crumb_tons": (recycled_crumbs * 10.0).round() / 10.0,
            "shipped_trucks": shipped_trucks,
            "revenue": revenue,
            "corn_cost": corn_cost,
            "fixed_cost": fixed_cost,
            "net_profit": net_profit,
            "cash": st.cash,
        });

        Ok(RunOutcome {
            state: state_val,
            result,
            hash,
            checkpoints: vec![],
            checkpoint_ticks: 0,
            ledger: vec![
                LedgerEntry { kind: "corn_purchase".into(), amount: -corn_cost },
                LedgerEntry { kind: "pellet_sales".into(), amount: revenue },
                LedgerEntry { kind: "factory_fixed".into(), amount: -fixed_cost },
            ],
        })
    }

    fn is_over(state: &Value) -> bool {
        state.get("over").and_then(|v| v.as_bool()).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_daily_production_flow() {
        let s0 = FeedMillGame::new_state(42, &json!({}));
        let ctx = FeedMillGame::start_run(&s0, 42, &json!({"weather": "clear"})).unwrap();
        let out1 = FeedMillGame::run(&s0, &ctx, 1001, &json!({})).unwrap();
        let out2 = FeedMillGame::run(&s0, &ctx, 1001, &json!({})).unwrap();
        assert_eq!(out1.hash, out2.hash);
        assert_eq!(out1.result["moisture_pct"], out2.result["moisture_pct"]);
        assert!(out1.result["produced_pellet_tons"].as_f64().unwrap() > 20.0);
    }
}
