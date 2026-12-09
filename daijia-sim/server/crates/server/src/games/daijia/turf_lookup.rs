//! 本玩家在本片区拥有的商圈及片区全部商圈归属（规格 4.4：夜晚开始时冻结进快照）。

use sqlx::PgConnection;

use crate::games::daijia::district::model::TURF_COUNT;
use crate::base::error::ApiError;

pub async fn owned_slots(conn: &mut PgConnection, player_id: i64) -> Result<Vec<i64>, ApiError> {
    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT t.slot::bigint \
         FROM turfs t \
         JOIN players p ON p.district_id = t.district_id \
         WHERE p.id = $1 AND t.owner_id = $1 \
         ORDER BY t.slot",
    )
    .bind(player_id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows)
}

/// 查询玩家所在片区全部商圈的当前占领者，按槽位 `0..TURF_COUNT` 排列。
pub async fn district_turf_owners(
    conn: &mut PgConnection,
    player_id: i64,
) -> Result<Vec<Option<i64>>, ApiError> {
    let rows: Vec<(i16, Option<i64>)> = sqlx::query_as(
        "SELECT t.slot, t.owner_id \
         FROM turfs t \
         JOIN players p ON p.district_id = t.district_id \
         WHERE p.id = $1 \
         ORDER BY t.slot",
    )
    .bind(player_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut owners = vec![None; TURF_COUNT];
    for (slot, owner_id) in rows {
        if let Some(cell) = usize::try_from(slot).ok().and_then(|i| owners.get_mut(i)) {
            *cell = owner_id;
        }
    }
    Ok(owners)
}
