//! GM 玩家与夜晚只读接口（DS-340 实现）。

use std::collections::BTreeMap;

use axum::extract::{Path, Query, State};
use axum::Json;
use ops_protocol::{
    CommandEntry, LedgerEntry, NightBrief, NightRecord, PlayerBrief, PlayerDetail,
};
use serde::Deserialize;
use serde_json::Value;
use sqlx::Row;

use crate::app::AppState;

use crate::games::daijia::GAME_ID;

use crate::base::gm::GmErrorResp;

#[derive(Debug, Deserialize)]
pub struct SearchPlayersQuery {
    #[serde(default)]
    pub q: String,
}

#[derive(Debug, Deserialize)]
pub struct BeforeLimitQuery {
    pub before: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct AfterLimitQuery {
    pub after: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NightsQuery {
    pub hash_mismatch: Option<bool>,
    pub after: Option<i64>,
    pub limit: Option<i64>,
}

fn clamp_limit(limit: Option<i64>) -> i64 {
    limit.unwrap_or(50).clamp(1, 200)
}

fn escape_like(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' | '%' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

pub async fn list(
    State(state): State<AppState>,
    Query(query): Query<SearchPlayersQuery>,
) -> Result<Json<Vec<PlayerBrief>>, GmErrorResp> {
    let q = query.q.trim();
    let rows = if q.is_empty() {
        sqlx::query(
            "SELECT id, company_name, banned, (EXTRACT(EPOCH FROM created_at) * 1000)::BIGINT AS created_at \
             FROM players ORDER BY id DESC LIMIT 50",
        )
        .fetch_all(&state.pool)
        .await?
    } else if q.bytes().all(|b| b.is_ascii_digit()) {
        let Ok(id) = q.parse::<i64>() else {
            return Ok(Json(vec![]));
        };
        sqlx::query(
            "SELECT id, company_name, banned, (EXTRACT(EPOCH FROM created_at) * 1000)::BIGINT AS created_at \
             FROM players WHERE id = $1 LIMIT 50",
        )
        .bind(id)
        .fetch_all(&state.pool)
        .await?
    } else {
        let pattern = format!("%{}%", escape_like(q));
        sqlx::query(
            "SELECT id, company_name, banned, (EXTRACT(EPOCH FROM created_at) * 1000)::BIGINT AS created_at \
             FROM players WHERE wx_openid = $1 OR company_name ILIKE $2 ESCAPE '\\' \
             ORDER BY id DESC LIMIT 50",
        )
        .bind(q)
        .bind(pattern)
        .fetch_all(&state.pool)
        .await?
    };

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(PlayerBrief {
            id: row.try_get("id")?,
            company_name: row.try_get("company_name")?,
            banned: row.try_get("banned")?,
            created_at: row.try_get("created_at")?,
        });
    }
    Ok(Json(out))
}

fn map_ledger_row(row: &sqlx::postgres::PgRow) -> Result<LedgerEntry, sqlx::Error> {
    Ok(LedgerEntry {
        id: row.try_get("id")?,
        amount: row.try_get("amount")?,
        kind: row.try_get("kind")?,
        night_id: row.try_get("night_id")?,
        dedup_key: row.try_get("dedup_key")?,
        created_at: row.try_get("created_at")?,
        applied_at: row.try_get("applied_at")?,
        voided_by_restore: row.try_get("voided_by_restore")?,
    })
}

pub async fn detail(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<PlayerDetail>, GmErrorResp> {
    let row = sqlx::query(
        "SELECT p.id, p.company_name, p.banned, \
                (EXTRACT(EPOCH FROM p.created_at) * 1000)::BIGINT AS created_at, \
                d.name AS district_name, \
                s.data AS save_data, s.version AS save_version, s.charges, s.tokens \
         FROM players p \
         LEFT JOIN saves s ON s.player_id = p.id AND s.game = $2 \
         LEFT JOIN districts d ON d.id = p.district_id \
         WHERE p.id = $1",
    )
    .bind(id)
    .bind(GAME_ID)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| GmErrorResp::not_found("player not found"))?;

    let company_name: Option<String> = row.try_get("company_name")?;
    let district: Option<String> = row.try_get("district_name")?;
    let save_data: Option<Value> = row.try_get("save_data")?;
    let save_val = save_data.unwrap_or(Value::Null);

    let mut summary = BTreeMap::new();
    summary.insert(
        "companyName".to_string(),
        company_name.map(Value::String).unwrap_or(Value::Null),
    );
    summary.insert(
        "day".to_string(),
        save_val.get("day").cloned().unwrap_or(Value::Null),
    );
    summary.insert(
        "chapter".to_string(),
        super::chapter_no(&save_val),
    );
    summary.insert(
        "cash".to_string(),
        save_val.get("cash").cloned().unwrap_or(Value::Null),
    );
    summary.insert(
        "district".to_string(),
        district.clone().map(Value::String).unwrap_or(Value::Null),
    );

    let pending_rows = sqlx::query(
        "SELECT id, amount, kind, run_id AS night_id, dedup_key, voided_by_restore, \
                (EXTRACT(EPOCH FROM created_at) * 1000)::BIGINT AS created_at, \
                (EXTRACT(EPOCH FROM applied_at) * 1000)::BIGINT AS applied_at \
         FROM ledger WHERE player_id = $1 AND game = $2 AND applied_at IS NULL ORDER BY id ASC",
    )
    .bind(id)
    .bind(GAME_ID)
    .fetch_all(&state.pool)
    .await?;

    let recent_rows = sqlx::query(
        "SELECT id, amount, kind, run_id AS night_id, dedup_key, voided_by_restore, \
                (EXTRACT(EPOCH FROM created_at) * 1000)::BIGINT AS created_at, \
                (EXTRACT(EPOCH FROM applied_at) * 1000)::BIGINT AS applied_at \
         FROM ledger WHERE player_id = $1 AND game = $2 ORDER BY id DESC LIMIT 50",
    )
    .bind(id)
    .bind(GAME_ID)
    .fetch_all(&state.pool)
    .await?;

    let pending_ledger = pending_rows
        .iter()
        .map(map_ledger_row)
        .collect::<Result<Vec<_>, _>>()?;
    let recent_ledger = recent_rows
        .iter()
        .map(map_ledger_row)
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Json(PlayerDetail {
        id: row.try_get("id")?,
        summary,
        banned: row.try_get("banned")?,
        created_at: row.try_get("created_at")?,
        district,
        charges: row.try_get::<Option<i32>, _>("charges")?.unwrap_or(0),
        tokens: row.try_get::<Option<i32>, _>("tokens")?.unwrap_or(0),
        save_version: row.try_get::<Option<i64>, _>("save_version")?.unwrap_or(0),
        save: save_val,
        pending_ledger,
        recent_ledger,
    }))
}

async fn ensure_player_exists(state: &AppState, id: i64) -> Result<(), GmErrorResp> {
    let exists: Option<i32> = sqlx::query_scalar("SELECT 1 FROM players WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?;
    if exists.is_none() {
        return Err(GmErrorResp::not_found("player not found"));
    }
    Ok(())
}

fn map_night_brief(row: &sqlx::postgres::PgRow) -> Result<NightBrief, sqlx::Error> {
    let sim_version: i32 = row.try_get("sim_version")?;
    let config_hash: Option<String> = row.try_get("config_hash")?;
    let result: Option<Value> = row.try_get("result")?;
    let net = result.as_ref().and_then(|r| r.get("net")).and_then(Value::as_i64);
    Ok(NightBrief {
        id: row.try_get("id")?,
        status: row.try_get("status")?,
        started_at: row.try_get("started_at")?,
        settled_at: row.try_get("settled_at")?,
        sim_version: sim_version.max(0) as u32,
        config_hash: config_hash.unwrap_or_default(),
        hash_match: row.try_get("hash_match")?,
        net,
    })
}

pub async fn player_nights(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<BeforeLimitQuery>,
) -> Result<Json<Vec<NightBrief>>, GmErrorResp> {
    ensure_player_exists(&state, id).await?;
    let limit = clamp_limit(query.limit);
    let rows = sqlx::query(
        "SELECT id, status, \
                (EXTRACT(EPOCH FROM started_at) * 1000)::BIGINT AS started_at, \
                (EXTRACT(EPOCH FROM settled_at) * 1000)::BIGINT AS settled_at, \
                sim_version, config_hash, hash_match, result \
         FROM runs \
         WHERE player_id = $1 AND game = $2 AND ($3::BIGINT IS NULL OR id < $3) \
         ORDER BY id DESC LIMIT $4",
    )
    .bind(id)
    .bind(GAME_ID)
    .bind(query.before)
    .bind(limit)
    .fetch_all(&state.pool)
    .await?;

    let out = rows
        .iter()
        .map(map_night_brief)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(out))
}

pub async fn commands(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<AfterLimitQuery>,
) -> Result<Json<Vec<CommandEntry>>, GmErrorResp> {
    ensure_player_exists(&state, id).await?;
    let limit = clamp_limit(query.limit);
    let rows = sqlx::query(
        "SELECT cmd_id, cmd, base_version, response, \
                (EXTRACT(EPOCH FROM created_at) * 1000)::BIGINT AS created_at \
         FROM cmd_log \
         WHERE player_id = $1 AND game = $2 \
           AND ($3::BIGINT IS NULL OR (EXTRACT(EPOCH FROM created_at) * 1000)::BIGINT > $3) \
         ORDER BY created_at ASC, cmd_id ASC LIMIT $4",
    )
    .bind(id)
    .bind(GAME_ID)
    .bind(query.after)
    .bind(limit)
    .fetch_all(&state.pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(CommandEntry {
            cmd_id: row.try_get("cmd_id")?,
            cmd: row.try_get::<Option<Value>, _>("cmd")?.unwrap_or(Value::Null),
            base_version: row.try_get::<Option<i64>, _>("base_version")?.unwrap_or(0),
            response: row.try_get("response")?,
            created_at: row.try_get("created_at")?,
        });
    }
    Ok(Json(out))
}

pub async fn night_detail(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<NightRecord>, GmErrorResp> {
    let row = sqlx::query(
        "SELECT id, player_id, status, sim_version, config_hash, seed, start_snapshot, \
                input_log, client_checkpoints, server_checkpoints, checkpoint_ticks, \
                client_hash, server_hash, hash_match, result, \
                (EXTRACT(EPOCH FROM started_at) * 1000)::BIGINT AS started_at, \
                (EXTRACT(EPOCH FROM settled_at) * 1000)::BIGINT AS settled_at \
         FROM runs WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| GmErrorResp::not_found("night not found"))?;

    let parse_checkpoints = |col: &str| -> Result<Option<Vec<String>>, GmErrorResp> {
        let val: Option<Value> = row.try_get(col)?;
        match val {
            None => Ok(None),
            Some(v) => serde_json::from_value(v)
                .map(Some)
                .map_err(GmErrorResp::internal),
        }
    };

    let sim_version: i32 = row.try_get("sim_version")?;
    let config_hash: Option<String> = row.try_get("config_hash")?;
    let interval: Option<i32> = row.try_get("checkpoint_ticks")?;
    let client_checkpoints = parse_checkpoints("client_checkpoints")?;
    let server_checkpoints = parse_checkpoints("server_checkpoints")?;
    let checkpoint_ticks = interval.map(|step| {
        let step = step.max(0) as u32;
        let len = server_checkpoints
            .as_ref()
            .or(client_checkpoints.as_ref())
            .map_or(0, Vec::len);
        if len == 0 {
            vec![step]
        } else {
            (1..=len).map(|i| i as u32 * step).collect()
        }
    });

    Ok(Json(NightRecord {
        id: row.try_get("id")?,
        player_id: row.try_get("player_id")?,
        status: row.try_get("status")?,
        sim_version: sim_version.max(0) as u32,
        config_hash: config_hash.unwrap_or_default(),
        seed: row.try_get("seed")?,
        start_snapshot: row.try_get("start_snapshot")?,
        input_log: row.try_get("input_log")?,
        client_checkpoints,
        server_checkpoints,
        checkpoint_ticks,
        client_hash: row.try_get("client_hash")?,
        server_hash: row.try_get("server_hash")?,
        hash_match: row.try_get("hash_match")?,
        result: row.try_get("result")?,
        started_at: row.try_get("started_at")?,
        settled_at: row.try_get("settled_at")?,
    }))
}

pub async fn nights(
    State(state): State<AppState>,
    Query(query): Query<NightsQuery>,
) -> Result<Json<Vec<NightBrief>>, GmErrorResp> {
    let limit = clamp_limit(query.limit);
    let after = query.after.unwrap_or(0);
    let rows = if query.hash_mismatch == Some(true) {
        sqlx::query(
            "SELECT id, status, \
                    (EXTRACT(EPOCH FROM started_at) * 1000)::BIGINT AS started_at, \
                    (EXTRACT(EPOCH FROM settled_at) * 1000)::BIGINT AS settled_at, \
                    sim_version, config_hash, hash_match, result \
             FROM runs \
             WHERE game = $3 AND hash_match = false AND id > $1 \
             ORDER BY id ASC LIMIT $2",
        )
        .bind(after)
        .bind(limit)
        .bind(GAME_ID)
        .fetch_all(&state.pool)
        .await?
    } else {
        sqlx::query(
            "SELECT id, status, \
                    (EXTRACT(EPOCH FROM started_at) * 1000)::BIGINT AS started_at, \
                    (EXTRACT(EPOCH FROM settled_at) * 1000)::BIGINT AS settled_at, \
                    sim_version, config_hash, hash_match, result \
             FROM runs \
             WHERE game = $3 AND id > $1 \
             ORDER BY id ASC LIMIT $2",
        )
        .bind(after)
        .bind(limit)
        .bind(GAME_ID)
        .fetch_all(&state.pool)
        .await?
    };

    let out = rows
        .iter()
        .map(map_night_brief)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(out))
}
