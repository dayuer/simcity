//! 片区分配与赛季间合并集成测试（DS-48）。

mod common;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use server::app::{router, AppState};
use server::games::daijia::district::assign::{assign_player_to_district, rebalance_between_seasons};
use tower::ServiceExt;

#[tokio::test]
async fn concurrent_100_registrations_never_exceed_40_per_district() {
    let (pool, url) = common::fresh_db().await;
    let app = router(AppState::new(pool.clone(), common::config(&url)));

    let mut handles = Vec::with_capacity(100);
    for i in 0..100u32 {
        let app = app.clone();
        handles.push(tokio::spawn(async move {
            let ip = format!("10.1.{}.{}", i / 250, (i % 250) + 1);
            let req = Request::builder()
                .method("POST")
                .uri("/api/auth/anon")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ORIGIN, "https://game.example")
                .header("x-real-ip", ip)
                .body(Body::from(r#"{"city":"jiangcheng"}"#))
                .unwrap();
            let resp = app.oneshot(req).await.unwrap();
            assert_eq!(resp.status(), StatusCode::CREATED);
        }));
    }
    for h in handles {
        h.await.unwrap();
    }

    let unassigned: i64 = sqlx::query_scalar("SELECT count(*) FROM players WHERE district_id IS NULL")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(unassigned, 0, "所有注册玩家都必须落入片区");

    let counts: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT d.id, count(p.id) FROM districts d \
         LEFT JOIN players p ON p.district_id = d.id \
         GROUP BY d.id ORDER BY d.id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    assert_eq!(counts.len(), 3, "100 人应当建出 3 个片区 (40 + 40 + 20)");
    for (did, cnt) in &counts {
        assert!(*cnt <= 40, "片区 {did} 人数 {cnt} 超过 40");
    }
    let total: i64 = counts.iter().map(|(_, c)| *c).sum();
    assert_eq!(total, 100);
}

#[tokio::test]
async fn rebalance_merges_small_districts_and_moves_city_changers() {
    let (pool, _url) = common::fresh_db().await;
    let now_ms: i64 = 1_700_000_000_000;

    let mut tx = pool.begin().await.unwrap();
    // 造 2 个江城小片区（各 2 人，其中 1 人活跃，满足 < 10）和 1 个其他城市小片区（1 人）。
    let insert_player = |idx: u8, city: &str| {
        let mut h = vec![0x20u8; 32];
        h[0] = idx;
        (h, city.to_string())
    };
    let specs = [
        insert_player(1, "jiangcheng"),
        insert_player(2, "jiangcheng"),
        insert_player(3, "other_a"),
        insert_player(4, "other_b"),
    ];
    let mut pids = Vec::new();
    for (hash, city) in &specs {
        let pid: i64 = sqlx::query_scalar(
            "INSERT INTO players (city, recovery_hash) VALUES ($1, $2) RETURNING id",
        )
        .bind(city)
        .bind(hash)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        pids.push(pid);
    }

    // 建 4 个独立片区以便测试同城合并和跨城合并。
    let d1 = server::games::daijia::district::assign::create_district(&mut tx, "jiangcheng", false)
        .await
        .unwrap();
    let d2 = server::games::daijia::district::assign::create_district(&mut tx, "jiangcheng", false)
        .await
        .unwrap();
    let d3 = server::games::daijia::district::assign::create_district(&mut tx, "other_a", false)
        .await
        .unwrap();
    let d4 = server::games::daijia::district::assign::create_district(&mut tx, "other_b", false)
        .await
        .unwrap();

    sqlx::query("UPDATE players SET district_id = $1 WHERE id = $2")
        .bind(d1)
        .bind(pids[0])
        .execute(&mut *tx)
        .await
        .unwrap();
    // pids[1] 标记为城市已换成 other_a，但还在 d2，验证跨城调区。
    sqlx::query("UPDATE players SET district_id = $1, city = 'other_a' WHERE id = $2")
        .bind(d2)
        .bind(pids[1])
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE players SET district_id = $1 WHERE id = $2")
        .bind(d3)
        .bind(pids[2])
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE players SET district_id = $1 WHERE id = $2")
        .bind(d4)
        .bind(pids[3])
        .execute(&mut *tx)
        .await
        .unwrap();

    // 额外测试 assign_player_to_district：pid 5 加入 other_a 应该进 d3。
    let mut h5 = vec![0x20u8; 32];
    h5[0] = 5;
    let p5: i64 = sqlx::query_scalar(
        "INSERT INTO players (city, recovery_hash) VALUES ('other_a', $1) RETURNING id",
    )
    .bind(&h5)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    let assigned_p5 = assign_player_to_district(&mut tx, p5, "other_a").await.unwrap();
    assert_eq!(assigned_p5, d3);

    let plans = rebalance_between_seasons(&mut tx, now_ms - 3_600_000, now_ms)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    // 换城玩家 pids[1] 已落入 other_a 的片区，不再留在 jiangcheng。
    let p1_city: String = sqlx::query_scalar(
        "SELECT d.city FROM players p JOIN districts d ON d.id = p.district_id WHERE p.id = $1",
    )
    .bind(pids[1])
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(p1_city, "other_a");

    // 合并计划非空且包含跨城联合片区或同城合并。
    assert!(!plans.is_empty());
    let merged_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM districts WHERE is_merged")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(merged_count >= 1, "剩余小片区应跨城合并为联合片区");
}
