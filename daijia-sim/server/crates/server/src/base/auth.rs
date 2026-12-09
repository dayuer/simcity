//! 登录和登出：匿名设备账号和恢复码（`/api/auth/anon`、`/api/auth/recover`、`/api/auth/reset-code`），
//! 开发构建另有 `/api/auth/dev`（直接建匿名账号）。首发不接宿主 App 的票据登录。

use axum::extract::rejection::JsonRejection;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use ts_rs::TS;

use crate::app::AppState;
use crate::base::error::{json_rejection, ApiError, Code};
use crate::base::guard::check_ip;
use crate::base::recovery;
use crate::base::session::{hash_token, new_token, set_cookie, Session};
use crate::base::wx::WxError;

/// 建立存档（如果还没有）和一个新会话。返回 Cookie 的值。
pub async fn create_session(
    conn: &mut PgConnection,
    player_id: i64,
    srv: &dyn crate::base::game_server::GameServer,
) -> Result<String, ApiError> {
    // 初始存档和剧本自己的分配都在钩子里做。
    let new_player = srv
        .on_new_player(conn, player_id, crate::base::engine::new_player_seed())
        .await?;
    if new_player.created {
        let (day, ch) = crate::base::events::state_day_ch(&new_player.state);
        crate::base::events::record(
            conn,
            player_id,
            &crate::base::events::GameEvent::RunStarted { day, ch },
        )
        .await?;
    }

    let token = new_token();
    sqlx::query(
        "INSERT INTO sessions (token_hash, player_id, expires_at) \
         VALUES ($1, $2, now() + make_interval(days => 7))",
    )
    .bind(&hash_token(&token)[..])
    .bind(player_id)
    .execute(&mut *conn)
    .await?;
    Ok(token)
}

fn session_response(token: &str) -> Response {
    (
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, set_cookie(token))],
    )
        .into_response()
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct AnonResp {
    pub recovery_code: String,
}

#[derive(Deserialize)]
pub struct AnonBody {
    pub city: String,
}

/// 匿名建号：返回一次性展示的恢复码，并直接登录。建号每 IP 每分钟 20 次。
pub async fn anon(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Result<Json<AnonBody>, JsonRejection>,
) -> Result<Response, ApiError> {
    check_ip(&state.limits.anon, &headers)?;
    let Json(body) = body.map_err(json_rejection)?;
    // 城市只接受固定列表里的编码（规格 5.1）：空串、显示名、列表外的一律 400。
    let city = crate::base::cities::lookup(&body.city).ok_or_else(|| ApiError::new(Code::BadBody))?.code;

    let code = recovery::new_code();
    let normalized = recovery::normalize(&code).expect("新生成的恢复码格式正确");
    let mut tx = state.pool.begin().await?;
    let (player_id,): (i64,) = sqlx::query_as(
        "INSERT INTO players (city, recovery_hash) VALUES ($1, $2) RETURNING id",
    )
    .bind(city)
    .bind(&recovery::hash(&state.config.recovery_pepper, &normalized)[..])
    .fetch_one(&mut *tx)
    .await?;
    let token = create_session(&mut tx, player_id, state.default_game()?.as_ref()).await?;
    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        [
            (header::SET_COOKIE, set_cookie(&token)),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        Json(json!({ "recoveryCode": code })),
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct RecoverBody {
    pub code: String,
}

/// 用恢复码在新设备登录。每 IP 每分钟 10 次（输错也计入）。
pub async fn recover(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Result<Json<RecoverBody>, JsonRejection>,
) -> Result<Response, ApiError> {
    check_ip(&state.limits.recover, &headers)?;
    let Json(body) = body.map_err(json_rejection)?;
    let unauthorized = || ApiError::new(Code::Unauthorized);
    let normalized = recovery::normalize(&body.code).ok_or_else(unauthorized)?;

    let row: Option<(i64, bool)> =
        sqlx::query_as("SELECT id, banned FROM players WHERE recovery_hash = $1")
            .bind(&recovery::hash(&state.config.recovery_pepper, &normalized)[..])
            .fetch_optional(&state.pool)
            .await?;
    let (player_id, banned) = row.ok_or_else(unauthorized)?;
    if banned {
        return Err(unauthorized());
    }

    let mut tx = state.pool.begin().await?;
    let token = create_session(&mut tx, player_id, state.default_game()?.as_ref()).await?;
    tx.commit().await?;
    Ok(session_response(&token))
}

/// 重置恢复码（需要已登录，且账号是匿名账号）。旧码立即失效；用旧码登录拿到的其他会话也一并踢掉。
pub async fn reset_code(
    State(state): State<AppState>,
    session: Session,
) -> Result<Response, ApiError> {
    let code = recovery::new_code();
    let normalized = recovery::normalize(&code).expect("新生成的恢复码格式正确");
    let mut tx = state.pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE players SET recovery_hash = $2 WHERE id = $1",
    )
    .bind(session.player_id)
    .bind(&recovery::hash(&state.config.recovery_pepper, &normalized)[..])
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if updated == 0 {
        return Err(ApiError::new(Code::NotFound));
    }
    sqlx::query("DELETE FROM sessions WHERE player_id = $1 AND token_hash <> $2")
        .bind(session.player_id)
        .bind(&session.token_hash[..])
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    state.sessions.remove_player(session.player_id);
    state
        .ws
        .close_other_sessions(session.player_id, &session.token_hash);
    Ok((
        StatusCode::OK,
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({ "recoveryCode": code })),
    )
        .into_response())
}

/// 登出：删掉会话行、清缓存，并清掉 Cookie。
pub async fn logout(
    State(state): State<AppState>,
    session: Session,
) -> Result<StatusCode, ApiError> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
        .bind(&session.token_hash[..])
        .execute(&state.pool)
        .await?;
    state.sessions.remove(&session.token_hash);
    state.ws.close_session(&session.token_hash);
    session.clear_cookie();
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(feature = "dev-login")]
#[derive(Deserialize)]
pub struct DevBody {
    pub city: String,
}

/// 开发构建专用：直接建一个匿名账号并登录（不返回恢复码）。
#[cfg(feature = "dev-login")]
pub async fn dev_login(
    State(state): State<AppState>,
    body: Result<Json<DevBody>, JsonRejection>,
) -> Result<Response, ApiError> {
    let Json(body) = body.map_err(json_rejection)?;
    let city = crate::base::cities::lookup(&body.city).ok_or_else(|| ApiError::new(Code::BadBody))?.code;
    let code = recovery::new_code();
    let normalized = recovery::normalize(&code).expect("新生成的恢复码格式正确");
    let mut tx = state.pool.begin().await?;
    let (player_id,): (i64,) = sqlx::query_as(
        "INSERT INTO players (city, recovery_hash) VALUES ($1, $2) RETURNING id",
    )
    .bind(city)
    .bind(&recovery::hash(&state.config.recovery_pepper, &normalized)[..])
    .fetch_one(&mut *tx)
    .await?;
    let token = create_session(&mut tx, player_id, state.default_game()?.as_ref()).await?;
    tx.commit().await?;
    Ok(session_response(&token))
}

/// 小游戏 `wx.login` 的 code 长度上限（字节）。正常的 code 只有几十个字符。
const WX_CODE_MAX_BYTES: usize = 128;

#[derive(Deserialize)]
pub struct WxBody {
    pub code: String,
}

fn wx_error(err: WxError) -> ApiError {
    match err {
        WxError::InvalidCode => ApiError::new(Code::WxLoginFailed),
        WxError::Unconfigured => {
            tracing::error!("微信登录未配置：缺少环境变量 WX_APP_SECRET");
            ApiError::new(Code::WxUnavailable)
        }
        WxError::Upstream(detail) => {
            tracing::error!(error = %detail, "微信 jscode2session 调用失败");
            ApiError::new(Code::WxUnavailable)
        }
    }
}

/// 小游戏登录（M3）：用 `wx.login` 的 code 换 openid，找到或新建绑定该 openid 的玩家，返回会话 token。
/// token 用 `Authorization: Bearer` 带回来；这里不设 Cookie。新建的小游戏玩家没有恢复码。
/// 每 IP 每分钟的额度与匿名建号共用。
pub async fn wx_login(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Result<Json<WxBody>, JsonRejection>,
) -> Result<Response, ApiError> {
    check_ip(&state.limits.anon, &headers)?;
    let Json(body) = body.map_err(json_rejection)?;
    let code = body.code.trim();
    if code.is_empty() || code.len() > WX_CODE_MAX_BYTES {
        return Err(ApiError::new(Code::BadBody));
    }

    let identity = state.wx.jscode2session(code).await.map_err(wx_error)?;

    let mut tx = state.pool.begin().await?;
    // 同一个 openid 并发首次登录时，ON CONFLICT 让后到的一方不插入，改为读取已有的玩家。
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO players (city, wx_openid) VALUES ($1, $2) \
         ON CONFLICT (wx_openid) DO NOTHING RETURNING id",
    )
    .bind(crate::base::cities::DEFAULT_CODE)
    .bind(&identity.openid)
    .fetch_optional(&mut *tx)
    .await?;
    let player_id = match inserted {
        Some((id,)) => id,
        None => {
            let (id, banned): (i64, bool) =
                sqlx::query_as("SELECT id, banned FROM players WHERE wx_openid = $1")
                    .bind(&identity.openid)
                    .fetch_one(&mut *tx)
                    .await?;
            if banned {
                return Err(ApiError::new(Code::Unauthorized));
            }
            id
        }
    };
    let token = create_session(&mut tx, player_id, state.default_game()?.as_ref()).await?;
    tx.commit().await?;

    Ok((
        StatusCode::OK,
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({ "token": token })),
    )
        .into_response())
}
