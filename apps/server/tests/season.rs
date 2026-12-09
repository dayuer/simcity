//! 按周赛季调度与重启补做集成测试（DS-55）。

mod common;

use server::app::{router, AppState};
use server::games::daijia::district::challenge::execute_challenge;
use server::games::daijia::season::advance_season;
use server::base::ws::WsHub;

#[tokio::test]
async fn full_season_cycle_with_injectable_clock() {
    let (pool, url) = common::fresh_db().await;
    let app = router(AppState::new(pool.clone(), common::config(&url)));
    let ws = WsHub::default();

    let mon_1000_ms: i64 = (316_800 + 10 * 3600) * 1000;
    let sun_2200_ms: i64 = (316_800 + 6 * 86_400 + 22 * 3600) * 1000;
    let next_mon_0000_ms: i64 = (316_800 + 7 * 86_400) * 1000;

    let _c1 = common::anon_login(&app, "jiangcheng").await;
    let _c2 = common::anon_login(&app, "jiangcheng").await;
    let pids: Vec<i64> = sqlx::query_scalar("SELECT id FROM players ORDER BY id ASC")
        .fetch_all(&pool)
        .await
        .unwrap();
    let (p1, p2) = (pids[0], pids[1]);

    sqlx::query(
        "UPDATE saves SET tokens = 5, tokens_at = to_timestamp(($1)::float8 / 1000.0)",
    )
    .bind(mon_1000_ms)
    .execute(&pool)
    .await
    .unwrap();

    // 周一 10:00 开启赛季并由 p1 占领 0 号商圈、p2 在周二占领 1 号商圈。
    advance_season(&pool, mon_1000_ms).await.unwrap();
    assert!(
        execute_challenge(&pool, &ws, p1, 0, mon_1000_ms, None)
            .await
            .unwrap()
            .won
    );
    // p1 此时剩 4 张，再补回 5 张验证赛季奖励可超过 5 张上限。
    sqlx::query("UPDATE saves SET tokens = 5 WHERE player_id = $1")
        .bind(p1)
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        execute_challenge(&pool, &ws, p2, 1, mon_1000_ms + 86_400_000, None)
            .await
            .unwrap()
            .won
    );

    // 周日 22:00 进休赛期：结算分钟、发奖励、合并片区。
    advance_season(&pool, sun_2200_ms).await.unwrap();

    let status: String = sqlx::query_scalar("SELECT status FROM seasons ORDER BY id ASC LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "offseason");

    let (title, has_boost): (Option<String>, bool) = sqlx::query_as(
        "SELECT season_title, season_boost_until IS NOT NULL FROM players WHERE id = $1",
    )
    .bind(p1)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(title.as_deref(), Some("赛季冠军"));
    assert!(has_boost);

    let p1_tokens: i32 = sqlx::query_scalar("SELECT tokens FROM saves WHERE player_id = $1")
        .bind(p1)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(p1_tokens, 7, "前 10 名发 2 张出车令，可超过 5 张上限");

    let ledger_cnt: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ledger WHERE player_id = $1 AND kind = 'season_reward'",
    )
    .bind(p1)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(ledger_cnt, 1);

    // 周一 00:00 清空地盘并开新赛季。
    advance_season(&pool, next_mon_0000_ms).await.unwrap();
    let owned: i64 = sqlx::query_scalar("SELECT count(*) FROM turfs WHERE owner_id IS NOT NULL")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(owned, 0, "新赛季开始时地盘应全部清空");

    let season_cnt: i64 = sqlx::query_scalar("SELECT count(*) FROM seasons")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(season_cnt, 2, "应当开启第 2 个赛季");
}

#[tokio::test]
async fn restart_mid_offseason_catches_up_missed_steps_without_double_rewarding() {
    let (pool, url) = common::fresh_db().await;
    let app = router(AppState::new(pool.clone(), common::config(&url)));
    let ws = WsHub::default();

    let mon_1000_ms: i64 = (316_800 + 10 * 3600) * 1000;
    let sun_2200_ms: i64 = (316_800 + 6 * 86_400 + 22 * 3600) * 1000;
    let next_mon_0005_ms: i64 = (316_800 + 7 * 86_400 + 5 * 60) * 1000;

    let _c1 = common::anon_login(&app, "jiangcheng").await;
    let p1: i64 = sqlx::query_scalar("SELECT id FROM players LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE saves SET tokens = 3, tokens_at = to_timestamp(($1)::float8 / 1000.0)")
        .bind(mon_1000_ms)
        .execute(&pool)
        .await
        .unwrap();

    advance_season(&pool, mon_1000_ms).await.unwrap();
    execute_challenge(&pool, &ws, p1, 0, mon_1000_ms, None)
        .await
        .unwrap();
    advance_season(&pool, sun_2200_ms).await.unwrap();

    let tokens_after_first_settle: i32 =
        sqlx::query_scalar("SELECT tokens FROM saves WHERE player_id = $1")
            .bind(p1)
            .fetch_one(&pool)
            .await
            .unwrap();

    // 模拟在休赛期中途（merged_at 尚未完成时）进程崩溃重启：把 merged_at 置空后以周一 00:05 重启。
    sqlx::query("UPDATE seasons SET merged_at = NULL")
        .execute(&pool)
        .await
        .unwrap();

    advance_season(&pool, next_mon_0005_ms).await.unwrap();

    let (status, settled, merged, cleared): (String, bool, bool, bool) = sqlx::query_as(
        "SELECT status, settled_at IS NOT NULL, merged_at IS NOT NULL, cleared_at IS NOT NULL
         FROM seasons ORDER BY id ASC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(status, "finished");
    assert!(settled && merged && cleared);

    // 不会重复发奖。
    let tokens_after_restart: i32 =
        sqlx::query_scalar("SELECT tokens FROM saves WHERE player_id = $1")
            .bind(p1)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(tokens_after_restart, tokens_after_first_settle);

    let owned: i64 = sqlx::query_scalar("SELECT count(*) FROM turfs WHERE owner_id IS NOT NULL")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(owned, 0);
}
