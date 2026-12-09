//! 按城市分配片区，以及赛季之间的小片区合并与跨城调区（规格 3.1、DS-48）。

use std::collections::BTreeMap;

use sqlx::PgConnection;

use crate::base::cities;
use crate::games::daijia::district::model::{DISTRICT_SOFT_CAP, MERGE_ACTIVE_MIN, TURF_COUNT};
use crate::base::error::ApiError;
use crate::games::daijia::GAME_ID;

/// 咨询锁命名空间，避免与其它业务锁冲突。
const ASSIGN_LOCK_NS: i32 = 0x4453_3438;

/// 为新玩家（或换城玩家）分配本城未满 40 人的片区；都满了则新建并初始化 12 个商圈。
pub async fn assign_player_to_district(
    conn: &mut PgConnection,
    player_id: i64,
    city: &str,
) -> Result<i64, ApiError> {
    // 按城市加事务级咨询锁，保证并发建号时同一片区不会超过 40 人。
    sqlx::query("SELECT pg_advisory_xact_lock($1, hashtext($2))")
        .bind(ASSIGN_LOCK_NS)
        .bind(city)
        .execute(&mut *conn)
        .await?;

    let existing: Option<(i64,)> = sqlx::query_as(
        "SELECT d.id
         FROM districts d
         LEFT JOIN players p ON p.district_id = d.id
         WHERE d.city = $1 AND NOT d.is_merged
         GROUP BY d.id
         HAVING COUNT(p.id) < $2
         ORDER BY d.id ASC
         LIMIT 1",
    )
    .bind(city)
    .bind(DISTRICT_SOFT_CAP)
    .fetch_optional(&mut *conn)
    .await?;

    let district_id = match existing {
        Some((id,)) => id,
        None => create_district(conn, city, false).await?,
    };

    sqlx::query("UPDATE players SET district_id = $1 WHERE id = $2")
        .bind(district_id)
        .bind(player_id)
        .execute(&mut *conn)
        .await?;

    Ok(district_id)
}

/// 新建片区并初始化 12 个商圈。
pub async fn create_district(
    conn: &mut PgConnection,
    city: &str,
    is_merged: bool,
) -> Result<i64, ApiError> {
    let existing_count: i64 = sqlx::query_scalar("SELECT count(*) FROM districts WHERE city = $1")
        .bind(city)
        .fetch_one(&mut *conn)
        .await?;
    let seq = existing_count + 1;
    let name = if is_merged {
        format!("联合片区·{seq}区")
    } else {
        format!("{}·{seq}区", cities::name_of(city))
    };

    let district_id: i64 = sqlx::query_scalar(
        "INSERT INTO districts (city, name, is_merged) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(city)
    .bind(name)
    .bind(is_merged)
    .fetch_one(&mut *conn)
    .await?;

    for slot in 0..TURF_COUNT as i16 {
        sqlx::query("INSERT INTO turfs (district_id, slot) VALUES ($1, $2)")
            .bind(district_id)
            .bind(slot)
            .execute(&mut *conn)
            .await?;
    }

    Ok(district_id)
}

/// 单个片区的赛季活跃度统计，用于纯函数计算合并方案。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DistrictStat {
    pub id: i64,
    pub city: String,
    pub active_count: i64,
    pub total_count: i64,
}

/// 一次合并操作：将 `from_id` 的玩家并入 `into_id`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergePlan {
    pub from_id: i64,
    pub into_id: i64,
    pub cross_city: bool,
}

/// 规划赛季间小片区合并（纯函数，便于单测）：
/// 1. 活跃玩家 < 10 的片区优先与同城另一个小片区两两合并；
/// 2. 同城无伴的剩余小片区跨城两两合并为「联合片区」。
pub fn plan_merges(stats: &[DistrictStat]) -> Vec<MergePlan> {
    let mut by_city: BTreeMap<String, Vec<DistrictStat>> = BTreeMap::new();
    for s in stats {
        if s.active_count < MERGE_ACTIVE_MIN {
            by_city.entry(s.city.clone()).or_default().push(s.clone());
        }
    }

    let mut plans = Vec::new();
    let mut leftovers: Vec<DistrictStat> = Vec::new();

    for (_city, mut group) in by_city {
        group.sort_by_key(|d| (d.active_count, d.total_count, d.id));
        let mut iter = group.into_iter();
        while let Some(a) = iter.next() {
            if let Some(b) = iter.next() {
                // 保留人数较多或 id 较小的片区，另一个并入其中。
                let (into, from) = if a.total_count >= b.total_count { (a, b) } else { (b, a) };
                plans.push(MergePlan {
                    from_id: from.id,
                    into_id: into.id,
                    cross_city: false,
                });
            } else {
                leftovers.push(a);
            }
        }
    }

    leftovers.sort_by_key(|d| (d.active_count, d.total_count, d.id));
    let mut iter = leftovers.into_iter();
    while let (Some(a), Some(b)) = (iter.next(), iter.next()) {
        let (into, from) = if a.total_count >= b.total_count { (a, b) } else { (b, a) };
        plans.push(MergePlan {
            from_id: from.id,
            into_id: into.id,
            cross_city: true,
        });
    }

    plans
}

/// 赛季之间调整片区（规格 3.1）：
/// 1. 换了城市的玩家在本赛季结束后调整到新城市的片区；
/// 2. 统计本赛季（[starts_at_ms, ends_at_ms)）各片区活跃玩家（至少玩过 1 晚），合并小片区。
pub async fn rebalance_between_seasons(
    conn: &mut PgConnection,
    starts_at_ms: i64,
    ends_at_ms: i64,
) -> Result<Vec<MergePlan>, ApiError> {
    // 1. 换城市的玩家先清空 district_id，再按新城市分配。
    let moved: Vec<(i64, String)> = sqlx::query_as(
        "SELECT p.id, p.city
         FROM players p
         JOIN districts d ON d.id = p.district_id
         WHERE NOT d.is_merged AND p.city <> d.city
         ORDER BY p.id ASC",
    )
    .fetch_all(&mut *conn)
    .await?;

    if !moved.is_empty() {
        let moved_ids: Vec<i64> = moved.iter().map(|(id, _)| *id).collect();
        sqlx::query("UPDATE players SET district_id = NULL WHERE id = ANY($1)")
            .bind(&moved_ids)
            .execute(&mut *conn)
            .await?;
        for (player_id, city) in moved {
            assign_player_to_district(conn, player_id, &city).await?;
        }
    }

    // 2. 统计每个片区在本赛季的活跃玩家数和总玩家数。
    let rows: Vec<(i64, String, i64, i64)> = sqlx::query_as(
        "SELECT d.id,
                d.city,
                COUNT(DISTINCT CASE
                    WHEN n.id IS NOT NULL
                     AND n.started_at >= to_timestamp(($1)::float8 / 1000.0)
                     AND n.started_at <  to_timestamp(($2)::float8 / 1000.0)
                    THEN p.id
                END) AS active_count,
                COUNT(DISTINCT p.id) AS total_count
         FROM districts d
         LEFT JOIN players p ON p.district_id = d.id
         LEFT JOIN runs n ON n.player_id = p.id AND n.game = $3
         GROUP BY d.id, d.city
         ORDER BY d.id ASC",
    )
    .bind(starts_at_ms)
    .bind(ends_at_ms)
    .bind(GAME_ID)
    .fetch_all(&mut *conn)
    .await?;

    let stats: Vec<DistrictStat> = rows
        .into_iter()
        .map(|(id, city, active_count, total_count)| DistrictStat {
            id,
            city,
            active_count,
            total_count,
        })
        .collect();

    let plans = plan_merges(&stats);
    for plan in &plans {
        sqlx::query("UPDATE players SET district_id = $1 WHERE district_id = $2")
            .bind(plan.into_id)
            .bind(plan.from_id)
            .execute(&mut *conn)
            .await?;

        if plan.cross_city {
            sqlx::query(
                "UPDATE districts SET is_merged = TRUE, name = $2 WHERE id = $1",
            )
            .bind(plan.into_id)
            .bind(format!("联合片区·{}区", plan.into_id))
            .execute(&mut *conn)
            .await?;
        }

        sqlx::query("DELETE FROM districts WHERE id = $1")
            .bind(plan.from_id)
            .execute(&mut *conn)
            .await?;
    }

    Ok(plans)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stat(id: i64, city: &str, active: i64, total: i64) -> DistrictStat {
        DistrictStat {
            id,
            city: city.to_string(),
            active_count: active,
            total_count: total,
        }
    }

    #[test]
    fn merges_same_city_small_districts_first() {
        let stats = vec![
            stat(1, "jiangcheng", 5, 12),
            stat(2, "jiangcheng", 8, 15),
            stat(3, "jiangcheng", 12, 30), // 活跃 >= 10 不合并
            stat(4, "other", 4, 9),
        ];
        let plans = plan_merges(&stats);
        assert_eq!(
            plans,
            vec![MergePlan {
                from_id: 1,
                into_id: 2,
                cross_city: false,
            }]
        );
    }

    #[test]
    fn merges_leftover_small_districts_across_cities() {
        let stats = vec![
            stat(1, "city_a", 3, 8),
            stat(2, "city_b", 6, 11),
            stat(3, "city_c", 20, 35),
        ];
        let plans = plan_merges(&stats);
        assert_eq!(
            plans,
            vec![MergePlan {
                from_id: 1,
                into_id: 2,
                cross_city: true,
            }]
        );
    }

    #[test]
    fn single_small_district_is_left_alone() {
        let stats = vec![stat(1, "jiangcheng", 3, 5), stat(2, "jiangcheng", 15, 25)];
        assert!(plan_merges(&stats).is_empty());
    }
}
