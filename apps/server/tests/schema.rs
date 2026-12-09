//! 数据库结构和迁移的集成测试（需要本机 PostgreSQL，见 tests/common）。

mod common;

#[tokio::test]
async fn empty_db_gets_the_six_tables_and_second_start_is_fine() {
    let (pool, _url) = common::fresh_db().await;

    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name FROM information_schema.tables \
         WHERE table_schema = 'public' AND table_type = 'BASE TABLE' \
         AND table_name <> '_sqlx_migrations' ORDER BY table_name",
    )
    .fetch_all(&pool)
    .await
    .expect("列出表");
    assert_eq!(
        tables,
        vec![
            "ad_views",
            "challenges",
            "cmd_log",
            "districts",
            "game_events",
            "gm_actions",
            "ledger",
            "name_changes",
            "ops_config",
            "players",
            "reports",
            "runs",
            "saves",
            "season_scores",
            "seasons",
            "sessions",
            "turfs",
        ]
    );

    // 四张按剧本分的表都有 game 列且无默认值；ledger 的夜列已改名 run_id（规格 §5.3）。
    for table in ["saves", "runs", "cmd_log", "ledger"] {
        let cols: Vec<(String, Option<String>)> = sqlx::query_as(
            "SELECT column_name, column_default FROM information_schema.columns \
             WHERE table_schema = 'public' AND table_name = $1 AND column_name = 'game'",
        )
        .bind(table)
        .fetch_all(&pool)
        .await
        .expect("查 game 列");
        assert_eq!(cols.len(), 1, "{table}.game 应当存在");
        assert_eq!(cols[0].1, None, "{table}.game 不应当有默认值");
    }
    let ledger_cols: Vec<String> = sqlx::query_scalar(
        "SELECT column_name FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'ledger'",
    )
    .fetch_all(&pool)
    .await
    .expect("列出 ledger 列");
    assert!(ledger_cols.iter().any(|c| c == "run_id"), "ledger.run_id 应当存在");
    assert!(!ledger_cols.iter().any(|c| c == "night_id"), "ledger.night_id 应当已改名");

    let columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'players'",
    )
    .fetch_all(&pool)
    .await
    .expect("列出列");
    for gone in ["driver_id", "account_source", "accepting_orders", "busy_ts", "revoked_before_iat"] {
        assert!(!columns.iter().any(|c| c == gone), "players.{gone} 应当已删除");
    }
    assert!(columns.iter().any(|c| c == "recovery_hash"));

    // 重复启动（再次跑迁移）不报错，也不会重复应用。
    server::base::db::migrate(&pool)
        .await
        .expect("第二次迁移应当成功");
    let applied: i64 = sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await
        .expect("统计迁移记录");
    // 应用的条数等于 migrations/ 下的 SQL 文件数，加新迁移时不用改这里。
    let files = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/migrations"))
        .expect("列出迁移目录")
        .filter(|e| {
            e.as_ref()
                .is_ok_and(|e| e.path().extension().is_some_and(|x| x == "sql"))
        })
        .count() as i64;
    assert_eq!(applied, files);
}

#[tokio::test]
async fn second_running_night_for_same_player_is_rejected_concurrently() {
    let (pool, _url) = common::fresh_db().await;

    let player: i64 =
        sqlx::query_scalar("INSERT INTO players (recovery_hash) VALUES (decode(repeat('ab', 32), 'hex')) RETURNING id")
            .fetch_one(&pool)
            .await
            .expect("插入玩家");

    let insert_night = |pool: sqlx::PgPool| async move {
        sqlx::query(
            "INSERT INTO runs (player_id, game, sim_version, seed, start_snapshot) \
             VALUES ($1, 'daijia', 1, 42, '{}'::jsonb)",
        )
        .bind(player)
        .execute(&pool)
        .await
    };

    // 两个连接同时插入同一玩家同一剧本的在跑局：恰好一个成功。
    let (a, b) = tokio::join!(insert_night(pool.clone()), insert_night(pool.clone()));
    let ok = [a.is_ok(), b.is_ok()].iter().filter(|x| **x).count();
    assert_eq!(ok, 1, "并发插入第二条在跑的 runs 应当失败");

    // 唯一性只针对在跑的局：结算后可以再开新的一局。
    sqlx::query("UPDATE runs SET status = 'finished', settled_at = now() WHERE player_id = $1 AND status = 'running'")
        .bind(player)
        .execute(&pool)
        .await
        .expect("结算第一局");
    insert_night(pool.clone())
        .await
        .expect("结算后应当允许开新的一局");

    // 唯一性按剧本分开：另一局 game='test' 的在跑局不受影响。
    sqlx::query(
        "INSERT INTO runs (player_id, game, sim_version, seed, start_snapshot) \
         VALUES ($1, 'test', 1, 42, '{}'::jsonb)",
    )
    .bind(player)
    .execute(&pool)
    .await
    .expect("不同剧本的在跑局不违反唯一索引");
}

#[tokio::test]
async fn upgrade_from_0002_keeps_anonymous_accounts_and_saves() {
    let (pool, _url) = common::empty_db().await;
    // 只应用 0001 和 0002，并像正式启动那样登记到 _sqlx_migrations（否则再次迁移会重跑 0001）。
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let mut old = sqlx::migrate::Migrator::new(dir).await.expect("读迁移目录");
    let first_two: Vec<_> = old.migrations.iter().filter(|m| m.version <= 2).cloned().collect();
    assert_eq!(first_two.len(), 2);
    old.migrations = std::borrow::Cow::Owned(first_two);
    old.run(&pool).await.expect("应用旧迁移");

    let pid: i64 = sqlx::query_scalar(
        "INSERT INTO players (account_source, recovery_hash) \
         VALUES ('anon', decode(repeat('ab', 32), 'hex')) RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("插入匿名账号");
    sqlx::query("INSERT INTO saves (player_id, data) VALUES ($1, '{\"cash\":3000}'::jsonb)")
        .bind(pid)
        .execute(&pool)
        .await
        .expect("插入存档");

    server::base::db::migrate(&pool).await.expect("升级迁移应当成功");

    let hash_len: i32 = sqlx::query_scalar("SELECT octet_length(recovery_hash) FROM players WHERE id = $1")
        .bind(pid)
        .fetch_one(&pool)
        .await
        .expect("匿名账号还在");
    assert_eq!(hash_len, 32);
    let cash: i64 = sqlx::query_scalar("SELECT (data->>'cash')::bigint FROM saves WHERE player_id = $1")
        .bind(pid)
        .fetch_one(&pool)
        .await
        .expect("存档还在");
    assert_eq!(cash, 3000);
}

#[tokio::test]
async fn upgrade_from_phase_b_backfills_players_to_districts() {
    let (pool, _url) = common::empty_db().await;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let mut old = sqlx::migrate::Migrator::new(dir).await.expect("读迁移目录");
    let phase_b: Vec<_> = old.migrations.iter().filter(|m| m.version <= 4).cloned().collect();
    assert_eq!(phase_b.len(), 4);
    old.migrations = std::borrow::Cow::Owned(phase_b);
    old.run(&pool).await.expect("应用阶段 B 迁移");

    // 写入 45 名阶段 B 玩家（超过单片区 40 人上限，触发建 2 个片区）。
    for i in 0..45u8 {
        let mut hash = vec![0x10u8; 32];
        hash[0] = i;
        let pid: i64 = sqlx::query_scalar(
            "INSERT INTO players (city, recovery_hash) VALUES ('jiangcheng', $1) RETURNING id",
        )
        .bind(&hash)
        .fetch_one(&pool)
        .await
        .expect("插入阶段 B 玩家");
        sqlx::query("INSERT INTO saves (player_id, data) VALUES ($1, '{}'::jsonb)")
            .bind(pid)
            .execute(&pool)
            .await
            .expect("插入存档");
    }

    server::base::db::migrate(&pool).await.expect("升级到阶段 D 应当成功");

    let unassigned: i64 = sqlx::query_scalar("SELECT count(*) FROM players WHERE district_id IS NULL")
        .fetch_one(&pool)
        .await
        .expect("统计未分配玩家");
    assert_eq!(unassigned, 0, "所有已有玩家都应当被回填到片区");

    let counts: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT d.id, count(p.id) FROM districts d \
         LEFT JOIN players p ON p.district_id = d.id \
         GROUP BY d.id ORDER BY d.id",
    )
    .fetch_all(&pool)
    .await
    .expect("统计片区人数");
    assert_eq!(counts.len(), 2, "45 名玩家应当分入 2 个片区");
    assert_eq!(counts[0].1, 40);
    assert_eq!(counts[1].1, 5);

    for (did, _) in &counts {
        let turf_count: i64 = sqlx::query_scalar("SELECT count(*) FROM turfs WHERE district_id = $1")
            .bind(did)
            .fetch_one(&pool)
            .await
            .expect("统计片区商圈数");
        assert_eq!(turf_count, 12, "每个片区应当有 12 个商圈");
    }

    // 再次执行 migrate 幂等，不改变片区和人数。
    server::base::db::migrate(&pool).await.expect("重复迁移应当成功");
    let district_total: i64 = sqlx::query_scalar("SELECT count(*) FROM districts")
        .fetch_one(&pool)
        .await
        .expect("统计片区总数");
    assert_eq!(district_total, 2);
}
