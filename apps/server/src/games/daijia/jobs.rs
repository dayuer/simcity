//! 代驾的周期任务：在底座通用任务（过期结算、剪枝、统计）之上，加身家榜推送
//! 和赛季推进。由 main.rs 启动（`main` → [`spawn`]）。

use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;

use crate::app::AppState;
use crate::base::clock::now_ms;
use crate::base::error::ApiError;
use crate::base::game_server::GameServer;
use crate::base::jobs::{
    expire_stale_nights_players, prune_cmd_log, prune_game_events, refresh_nights_running,
};
use crate::base::ws::WsHub;
use crate::games::daijia::GAME_ID;
use crate::games::daijia::district::rank::{notify_player_rank_changed, RankCache};

/// 结算所有过期的局，并在提交后刷新身家榜与推送 `rank.changed`。
pub async fn expire_stale_nights_notify(
    pool: &PgPool,
    srv: &Arc<dyn GameServer>,
    ws: &Arc<WsHub>,
    ranks: &Arc<RankCache>,
    now: i64,
) -> Result<u64, ApiError> {
    let settled_players = expire_stale_nights_players(pool, srv, now).await?;
    let count = settled_players.len() as u64;
    for player_id in settled_players {
        notify_player_rank_changed(pool, ws, ranks, player_id).await;
    }
    Ok(count)
}

/// 每分钟检查一次，在后台运行。
pub fn spawn(state: AppState) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        loop {
            tick.tick().await;
            let Ok(srv) = state.games.get(GAME_ID) else {
                tracing::error!("注册表里没有代驾，周期任务空转");
                continue;
            };
            let srv = Arc::clone(srv);
            match expire_stale_nights_notify(
                &state.pool,
                &srv,
                &state.ws,
                &state.ranks,
                now_ms(),
            )
            .await
            {
                Ok(0) => {}
                Ok(n) => tracing::info!(settled = n, "过期的局已自动结算"),
                Err(e) => tracing::error!(error = ?e.code, "自动结算失败"),
            }
            if let Err(e) = refresh_nights_running(&state.pool).await {
                tracing::error!(error = ?e.code, "统计进行中的局数失败");
            }
            if let Err(e) = crate::games::daijia::season::advance_season(&state.pool, now_ms()).await {
                tracing::error!(error = ?e.code, "赛季推进失败");
            }
            if let Err(e) =
                prune_cmd_log(&state.pool, state.config.cmd_history_days, now_ms()).await
            {
                tracing::error!(error = ?e.code, "清理命令历史失败");
            }
            if let Err(e) = prune_game_events(&state.pool, state.config.events_retention_days, now_ms()).await
            {
                tracing::error!(error = ?e.code, "清理业务事件失败");
            }
        }
    });
}
