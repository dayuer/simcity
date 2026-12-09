//! 存档的读取（行锁）和带版本号的写回。底座只管 `data` 和 `version`；
//! 剧本专有的列由剧本自己读写（见各剧本的 save 模块）。
//! 存档按剧本分开（规格 §5.3）：主键是 (player_id, game)，调用方传剧本 id。

use serde_json::Value;
use sqlx::PgConnection;

use crate::base::error::ApiError;

#[derive(Debug, Clone)]
pub struct SaveRow {
    pub player_id: i64,
    pub game: String,
    pub data: Value,
    pub version: i64,
}

/// 读取并锁住玩家在这个剧本里的存档行（SELECT ... FOR UPDATE）。调用方必须在事务里。
/// 剧本专有的列由剧本在同一事务里自己读（行锁对整个行生效）。
pub async fn lock_save(conn: &mut PgConnection, player_id: i64, game: &str) -> Result<SaveRow, ApiError> {
    let row: (Value, i64) = sqlx::query_as(
        "SELECT data, version FROM saves WHERE player_id = $1 AND game = $2 FOR UPDATE",
    )
    .bind(player_id)
    .bind(game)
    .fetch_one(&mut *conn)
    .await?;
    Ok(SaveRow {
        player_id,
        game: game.to_string(),
        data: row.0,
        version: row.1,
    })
}

/// 写回存档。`data_changed` 为真时版本号加一（存档内容变了，客户端要据此刷新）。
/// 调用方必须持有行锁，并在同一个事务里。
pub async fn save_back(
    conn: &mut PgConnection,
    row: &SaveRow,
    data_changed: bool,
) -> Result<i64, ApiError> {
    let new_version = if data_changed {
        row.version + 1
    } else {
        row.version
    };
    let affected = sqlx::query(
        "UPDATE saves SET data = $2, version = $3, updated_at = now() \
         WHERE player_id = $1 AND game = $4 AND version = $5",
    )
    .bind(row.player_id)
    .bind(&row.data)
    .bind(new_version)
    .bind(&row.game)
    .bind(row.version)
    .execute(&mut *conn)
    .await?
    .rows_affected();
    if affected != 1 {
        // 行锁下不应发生；发生就是内部错误，不向客户端暴露细节。
        crate::base::metrics::record_save_conflict();
        return Err(ApiError::internal("存档版本在行锁下不一致"));
    }
    Ok(new_version)
}
