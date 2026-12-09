//! 一次性旧存档重置（历史线 M1，待确认 #4）：把所有代驾存档的 `data` 换成新开局，
//! 保留 `cumulative_earned`（排行榜）、`charges`（夜晚储备）、`tokens`（出车令）；
//! 正在跑的夜晚作废（历史线的状态反序列化不兼容旧档，见 D10，不迁移）。
//!
//! 用法：`DATABASE_URL=… reset_daijia_saves [--yes]`
//! 不带 `--yes` 只打印会动多少行，不写库。上线流程：先 `pg_dump` 备份 `saves` 和 `runs`，
//! 再由负责人手动运行本工具（不在发布脚本里自动执行）。必须在新版启动、迁移 0020 跑完之后执行（要 `runs` 表）；
//! 二进制随镜像发布：`docker exec sim-server reset_daijia_saves [--yes]`（容器里已有 DATABASE_URL）。

use sqlx::postgres::PgPoolOptions;
use simcore::Game;

/// 一个玩家的新开局：和 /api/reset 一样每人重抽一张地图（`new_player_seed`），不能全服共用一个种子。
fn initial_state_json() -> Result<String, String> {
    let data = serde_json::to_string(&daijia::Daijia::new_state(
        server::base::engine::new_player_seed(),
        &serde_json::Value::Null,
    ))
    .map_err(|e| format!("开局状态序列化失败：{e}"))?;
    // 反序列化自检：写进去的新开局必须能读回成新 State（否则宁可不写）。
    serde_json::from_str::<daijia::State>(&data).map_err(|e| format!("新开局自身反序列化失败：{e}"))?;
    Ok(data)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let yes = std::env::args().any(|a| a == "--yes");
    let url = std::env::var("DATABASE_URL").map_err(|_| "需要 DATABASE_URL 环境变量")?;
    let pool = PgPoolOptions::new().max_connections(2).connect(&url).await?;
    let mut tx = pool.begin().await?;
    let ids: Vec<(i64,)> =
        sqlx::query_as("SELECT player_id FROM saves WHERE game = 'daijia' FOR UPDATE").fetch_all(&mut *tx).await?;
    let running: Vec<(i64,)> = sqlx::query_as("SELECT player_id FROM runs WHERE game = 'daijia' AND status = 'running' FOR UPDATE")
        .fetch_all(&mut *tx)
        .await?;
    println!("代驾存档 {} 个；进行中的夜晚 {} 个", ids.len(), running.len());
    if !yes {
        println!("干跑结束。加 --yes 才会写入。");
        return Ok(());
    }
    for (pid,) in &ids {
        let data = initial_state_json()?;
        sqlx::query("UPDATE saves SET data = $2::jsonb, version = version + 1, updated_at = now() WHERE player_id = $1 AND game = 'daijia'")
            .bind(pid)
            .bind(&data)
            .execute(&mut *tx)
            .await?;
    }
    let n = sqlx::query("UPDATE runs SET status = 'expired', settled_at = now() WHERE game = 'daijia' AND status = 'running'")
        .execute(&mut *tx)
        .await?
        .rows_affected();
    tx.commit().await?;
    println!("重置完成：{ids_len} 个存档换成新开局，作废进行中的夜晚 {n} 个。", ids_len = ids.len());
    Ok(())
}
