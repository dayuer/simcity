//! 数据库连接池与运行时迁移器（迁移 SQL 经 `include_str!` 编进二进制）。

use std::borrow::Cow;

use sqlx::migrate::{Migration, MigrationType, Migrator};
use sqlx::postgres::{PgPool, PgPoolOptions};

/// 编进可执行文件的迁移列表，按版本号顺序排列。
pub fn migrator() -> Migrator {
    let migrations = vec![
        Migration::new(
            1,
            Cow::Borrowed("admins"),
            MigrationType::Simple,
            Cow::Borrowed(include_str!("../migrations/0001_admins.sql")),
            false,
        ),
        Migration::new(
            2,
            Cow::Borrowed("audit"),
            MigrationType::Simple,
            Cow::Borrowed(include_str!("../migrations/0002_audit.sql")),
            false,
        ),
        Migration::new(
            3,
            Cow::Borrowed("artifacts"),
            MigrationType::Simple,
            Cow::Borrowed(include_str!("../migrations/0003_artifacts.sql")),
            false,
        ),
        Migration::new(
            4,
            Cow::Borrowed("replay_jobs"),
            MigrationType::Simple,
            Cow::Borrowed(include_str!("../migrations/0004_replay_jobs.sql")),
            false,
        ),
        Migration::new(
            5,
            Cow::Borrowed("investigations"),
            MigrationType::Simple,
            Cow::Borrowed(include_str!("../migrations/0005_investigations.sql")),
            false,
        ),
        Migration::new(
            6,
            Cow::Borrowed("moderation"),
            MigrationType::Simple,
            Cow::Borrowed(include_str!("../migrations/0006_moderation.sql")),
            false,
        ),
        Migration::new(
            7,
            Cow::Borrowed("config_proposals"),
            MigrationType::Simple,
            Cow::Borrowed(include_str!("../migrations/0007_config_proposals.sql")),
            false,
        ),
        Migration::new(
            8,
            Cow::Borrowed("alert_events"),
            MigrationType::Simple,
            Cow::Borrowed(include_str!("../migrations/0008_alert_events.sql")),
            false,
        ),
        Migration::new(
            9,
            Cow::Borrowed("game_events"),
            MigrationType::Simple,
            Cow::Borrowed(include_str!("../migrations/0009_game_events.sql")),
            false,
        ),
    ];
    Migrator {
        migrations: Cow::Owned(migrations),
        ..Migrator::DEFAULT
    }
}

/// 建立 PostgreSQL 连接池。
pub async fn connect(database_url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(10)
        .connect(database_url)
        .await
}

/// 执行所有尚未运行的数据库迁移。
pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    migrator().run(pool).await
}
