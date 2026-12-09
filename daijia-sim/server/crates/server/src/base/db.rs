//! 数据库连接和启动时迁移。
//!
//! 迁移 SQL 用 `include_str!` 编进可执行文件，由 sqlx 的运行时迁移器执行（不用编译期宏）。
//! 迁移清单在 [`crate::migrations`]（crate 根，因为清单里有剧本专有的表名）。

use sqlx::postgres::{PgPool, PgPoolOptions};

/// 连接数据库（连接池）。
pub async fn connect(database_url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(10)
        .connect(database_url)
        .await
}

/// 执行所有未应用的迁移。可重复调用：已应用的版本会被跳过。
pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    crate::migrations::migrator().run(pool).await
}
