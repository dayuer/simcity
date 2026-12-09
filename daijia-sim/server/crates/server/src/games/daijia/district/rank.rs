//! 片区排行榜缓存、节流推送（`rank.changed` 最多 5 秒一次、`presence` 最多 10 秒一次）与片区页数据查询（规格 3.5、DS-54）。

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};
use sqlx::PgPool;

use crate::base::cities;
use crate::games::daijia::GAME_ID;
use crate::games::daijia::district::challenge::is_offseason_beijing;
use crate::games::daijia::district::model::turf_def;
use crate::base::error::{ApiError, Code};
use crate::base::clock::now_ms;
use crate::base::ws::WsHub;

pub const RANK_THROTTLE: Duration = Duration::from_secs(5);
pub const PRESENCE_THROTTLE: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DistrictInfo {
    pub id: i64,
    pub name: String,
    pub city: String,
    pub city_name: String,
    pub is_merged: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurfView {
    pub slot: i16,
    pub category: &'static str,
    pub name: &'static str,
    pub owner_id: Option<i64>,
    pub owner_name: Option<String>,
    pub claimed_at: Option<i64>,
    pub shield_until: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RankEntry {
    pub rank: usize,
    pub player_id: i64,
    pub company_name: String,
    pub score: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Leaderboards {
    pub earned: Vec<RankEntry>,
    pub season: Vec<RankEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlinePlayer {
    pub player_id: i64,
    pub company_name: String,
    pub level: i64,
    pub slots: Vec<i16>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DistrictResp {
    pub district: DistrictInfo,
    pub turfs: Vec<TurfView>,
    pub earned_rank: Vec<RankEntry>,
    pub season_rank: Vec<RankEntry>,
    pub online: Vec<OnlinePlayer>,
    pub offseason: bool,
}

#[derive(Default)]
struct DistrictRankState {
    cached: Option<Leaderboards>,
    last_push: Option<Instant>,
    pending: bool,
}

#[derive(Default)]
struct PresenceState {
    last_push: Option<Instant>,
    pending: bool,
}

/// 按片区缓存排行榜，并控制 `rank.changed` / `presence` 的推送节流。
pub struct RankCache {
    rank_window: Duration,
    presence_window: Duration,
    ranks: Mutex<HashMap<i64, DistrictRankState>>,
    presence: Mutex<HashMap<i64, PresenceState>>,
}

impl Default for RankCache {
    fn default() -> Self {
        Self::new(RANK_THROTTLE, PRESENCE_THROTTLE)
    }
}

impl RankCache {
    pub fn new(rank_window: Duration, presence_window: Duration) -> Self {
        Self {
            rank_window,
            presence_window,
            ranks: Mutex::new(HashMap::new()),
            presence: Mutex::new(HashMap::new()),
        }
    }

    /// 读取片区缓存的榜单；未命中时查库并缓存。
    pub async fn get_or_load(
        &self,
        pool: &PgPool,
        district_id: i64,
    ) -> Result<Leaderboards, ApiError> {
        {
            let guard = self.ranks.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = guard.get(&district_id) {
                if let Some(ref boards) = st.cached {
                    return Ok(boards.clone());
                }
            }
        }
        let boards = query_leaderboards(pool, district_id).await?;
        let mut guard = self.ranks.lock().unwrap_or_else(|e| e.into_inner());
        guard.entry(district_id).or_default().cached = Some(boards.clone());
        Ok(boards)
    }

    /// 失效缓存并按节流窗口推送 `rank.changed`（窗口内多次变化合并为一次尾部推送）。
    pub fn notify_rank_changed(
        self: &Arc<Self>,
        pool: PgPool,
        ws: Arc<WsHub>,
        district_id: i64,
    ) {
        enum Action {
            PushNow,
            ScheduleAfter(Duration),
            AlreadyScheduled,
        }

        let action = {
            let mut guard = self.ranks.lock().unwrap_or_else(|e| e.into_inner());
            let st = guard.entry(district_id).or_default();
            st.cached = None;
            match st.last_push {
                None => {
                    st.last_push = Some(Instant::now());
                    Action::PushNow
                }
                Some(last) => {
                    let elapsed = last.elapsed();
                    if elapsed >= self.rank_window {
                        st.last_push = Some(Instant::now());
                        Action::PushNow
                    } else if st.pending {
                        Action::AlreadyScheduled
                    } else {
                        st.pending = true;
                        Action::ScheduleAfter(self.rank_window - elapsed)
                    }
                }
            }
        };

        let cache = Arc::clone(self);
        match action {
            Action::PushNow => {
                tokio::spawn(async move {
                    if let Ok(boards) = cache.get_or_load(&pool, district_id).await {
                        ws.broadcast_group(
                            district_id,
                            &json!({
                                "t": "rank.changed",
                                "earned": boards.earned,
                                "season": boards.season,
                            }),
                        );
                    }
                });
            }
            Action::ScheduleAfter(wait) => {
                tokio::spawn(async move {
                    tokio::time::sleep(wait).await;
                    {
                        let mut guard = cache.ranks.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(st) = guard.get_mut(&district_id) {
                            st.pending = false;
                            st.last_push = Some(Instant::now());
                        }
                    }
                    if let Ok(boards) = cache.get_or_load(&pool, district_id).await {
                        ws.broadcast_group(
                            district_id,
                            &json!({
                                "t": "rank.changed",
                                "earned": boards.earned,
                                "season": boards.season,
                            }),
                        );
                    }
                });
            }
            Action::AlreadyScheduled => {}
        }
    }

    /// 玩家上下线时推送 `presence`（最多每 10 秒一次）。
    pub fn notify_presence_changed(
        self: &Arc<Self>,
        pool: PgPool,
        ws: Arc<WsHub>,
        district_id: i64,
    ) {
        enum Action {
            PushNow,
            ScheduleAfter(Duration),
            AlreadyScheduled,
        }

        let action = {
            let mut guard = self.presence.lock().unwrap_or_else(|e| e.into_inner());
            let st = guard.entry(district_id).or_default();
            match st.last_push {
                None => {
                    st.last_push = Some(Instant::now());
                    Action::PushNow
                }
                Some(last) => {
                    let elapsed = last.elapsed();
                    if elapsed >= self.presence_window {
                        st.last_push = Some(Instant::now());
                        Action::PushNow
                    } else if st.pending {
                        Action::AlreadyScheduled
                    } else {
                        st.pending = true;
                        Action::ScheduleAfter(self.presence_window - elapsed)
                    }
                }
            }
        };

        let cache = Arc::clone(self);
        match action {
            Action::PushNow => {
                tokio::spawn(async move {
                    if let Ok(online) = query_online_players(&pool, &ws, district_id).await {
                        ws.broadcast_group(
                            district_id,
                            &json!({ "t": "presence", "online": online }),
                        );
                    }
                });
            }
            Action::ScheduleAfter(wait) => {
                tokio::spawn(async move {
                    tokio::time::sleep(wait).await;
                    {
                        let mut guard = cache.presence.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(st) = guard.get_mut(&district_id) {
                            st.pending = false;
                            st.last_push = Some(Instant::now());
                        }
                    }
                    if let Ok(online) = query_online_players(&pool, &ws, district_id).await {
                        ws.broadcast_group(
                            district_id,
                            &json!({ "t": "presence", "online": online }),
                        );
                    }
                });
            }
            Action::AlreadyScheduled => {}
        }
    }
}

/// 查询玩家所属片区并触发一次节流的 `rank.changed` 通知；未分配片区时跳过。
pub async fn notify_player_rank_changed(
    pool: &PgPool,
    ws: &Arc<WsHub>,
    ranks: &Arc<RankCache>,
    player_id: i64,
) {
    if let Ok(Some(Some(did))) = sqlx::query_scalar::<_, Option<i64>>(
        "SELECT district_id FROM players WHERE id = $1",
    )
    .bind(player_id)
    .fetch_optional(pool)
    .await
    {
        ranks.notify_rank_changed(pool.clone(), ws.clone(), did);
    }
}

/// 从玩家存档状态中提取结局状态文本（历史线后只剩破产；收购与夺冠结局已删除）。
pub fn outcome_from_state(data: &Value) -> Option<String> {
    if data.get("bankrupt").and_then(Value::as_bool).unwrap_or(false) {
        return Some("破产".to_string());
    }
    None
}

/// 从 PostgreSQL 查询本片区的两个榜单。
pub async fn query_leaderboards(
    pool: &PgPool,
    district_id: i64,
) -> Result<Leaderboards, ApiError> {
    let earned_rows: Vec<(i64, Option<String>, i64, Value)> = sqlx::query_as(
        "SELECT p.id, p.company_name, s.cumulative_earned, s.data
         FROM players p
         JOIN saves s ON s.player_id = p.id AND s.game = $2
         WHERE p.district_id = $1
         ORDER BY s.cumulative_earned DESC, p.id ASC",
    )
    .bind(district_id)
    .bind(GAME_ID)
    .fetch_all(pool)
    .await?;

    let earned = earned_rows
        .into_iter()
        .enumerate()
        .map(|(i, (player_id, name, score, data))| RankEntry {
            rank: i + 1,
            player_id,
            company_name: name.unwrap_or_else(|| "无名车队".to_string()),
            score,
            outcome: outcome_from_state(&data),
        })
        .collect();

    let season_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM seasons WHERE status IN ('active', 'offseason') ORDER BY id DESC LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    let season = if let Some(sid) = season_id {
        let rows: Vec<(i64, Option<String>, i64, Value)> = sqlx::query_as(
            "SELECT p.id, p.company_name, COALESCE(sc.minutes, 0) AS mins, s.data
             FROM players p
             JOIN saves s ON s.player_id = p.id AND s.game = $3
             LEFT JOIN season_scores sc ON sc.player_id = p.id AND sc.season_id = $2
             WHERE p.district_id = $1
             ORDER BY mins DESC, p.id ASC",
        )
        .bind(district_id)
        .bind(sid)
        .bind(GAME_ID)
        .fetch_all(pool)
        .await?;
        rows.into_iter()
            .enumerate()
            .map(|(i, (player_id, name, score, data))| RankEntry {
                rank: i + 1,
                player_id,
                company_name: name.unwrap_or_else(|| "无名车队".to_string()),
                score,
                outcome: outcome_from_state(&data),
            })
            .collect()
    } else {
        Vec::new()
    };

    Ok(Leaderboards { earned, season })
}

/// 查询片区内当前在线玩家列表（附带公司名、章节等级与所占商圈）。
pub async fn query_online_players(
    pool: &PgPool,
    ws: &WsHub,
    district_id: i64,
) -> Result<Vec<OnlinePlayer>, ApiError> {
    let ids = ws.online_player_ids(district_id);
    if ids.is_empty() {
        return Ok(Vec::new());
    }

    let player_rows: Vec<(i64, Option<String>, Value)> = sqlx::query_as(
        "SELECT p.id, p.company_name, s.data
         FROM players p
         JOIN saves s ON s.player_id = p.id AND s.game = $2
         WHERE p.id = ANY($1)
         ORDER BY p.id ASC",
    )
    .bind(&ids)
    .bind(GAME_ID)
    .fetch_all(pool)
    .await?;

    let slot_rows: Vec<(i64, i16)> = sqlx::query_as(
        "SELECT owner_id, slot
         FROM turfs
         WHERE district_id = $1 AND owner_id = ANY($2)
         ORDER BY slot ASC",
    )
    .bind(district_id)
    .bind(&ids)
    .fetch_all(pool)
    .await?;

    let mut slots_by_player: BTreeMap<i64, Vec<i16>> = BTreeMap::new();
    for (owner_id, slot) in slot_rows {
        slots_by_player.entry(owner_id).or_default().push(slot);
    }

    Ok(player_rows
        .into_iter()
        .map(|(player_id, company_name, data)| {
            let level = data.get("ch").and_then(|v| v.as_i64()).unwrap_or(1);
            OnlinePlayer {
                player_id,
                company_name: company_name.unwrap_or_else(|| "无名车队".to_string()),
                level,
                slots: slots_by_player.remove(&player_id).unwrap_or_default(),
            }
        })
        .collect())
}

/// 组装 `/api/district` 完整响应。
pub async fn load_district_page(
    pool: &PgPool,
    ws: &WsHub,
    ranks: &RankCache,
    player_id: i64,
) -> Result<DistrictResp, ApiError> {
    let district_id: Option<i64> =
        sqlx::query_scalar("SELECT district_id FROM players WHERE id = $1")
            .bind(player_id)
            .fetch_optional(pool)
            .await?
            .flatten();
    let district_id = district_id.ok_or_else(|| ApiError::new(Code::NotFound))?;

    let (name, city, is_merged): (String, String, bool) =
        sqlx::query_as("SELECT name, city, is_merged FROM districts WHERE id = $1")
            .bind(district_id)
            .fetch_one(pool)
            .await?;

    type TurfRow = (i16, Option<i64>, Option<String>, Option<i64>, Option<i64>);
    let turf_rows: Vec<TurfRow> =
        sqlx::query_as(
            "SELECT t.slot,
                    t.owner_id,
                    p.company_name,
                    (extract(epoch from t.claimed_at) * 1000)::bigint,
                    (extract(epoch from t.shield_until) * 1000)::bigint
             FROM turfs t
             LEFT JOIN players p ON p.id = t.owner_id
             WHERE t.district_id = $1
             ORDER BY t.slot ASC",
        )
        .bind(district_id)
        .fetch_all(pool)
        .await?;

    let turfs = turf_rows
        .into_iter()
        .filter_map(|(slot, owner_id, owner_name, claimed_at, shield_until)| {
            turf_def(slot).map(|def| TurfView {
                slot,
                category: def.category,
                name: def.name,
                owner_id,
                owner_name,
                claimed_at,
                shield_until,
            })
        })
        .collect();

    let boards = ranks.get_or_load(pool, district_id).await?;
    let online = query_online_players(pool, ws, district_id).await?;

    Ok(DistrictResp {
        district: DistrictInfo {
            id: district_id,
            name,
            city_name: cities::name_of(&city).to_string(),
            city,
            is_merged,
        },
        turfs,
        earned_rank: boards.earned,
        season_rank: boards.season,
        online,
        offseason: is_offseason_beijing(now_ms()),
    })
}
