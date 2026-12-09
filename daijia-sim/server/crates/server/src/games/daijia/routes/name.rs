//! `/api/name`：改公司名。

use axum::extract::State;
use axum::http::StatusCode;
use serde::Deserialize;

use crate::app::AppState;
use crate::base::error::{json_rejection, ApiError, Code};
use crate::base::name_log::{record_name_change, NameSource, NameVerdict};
use crate::base::names::{validate, NameError};
use crate::base::session::Session;
use crate::base::wx::{TextVerdict, WxError};

#[derive(Deserialize)]
pub struct NameBody {
    pub name: String,
}

pub async fn set_name(
    State(state): State<AppState>,
    session: Session,
    body: Result<axum::Json<NameBody>, axum::extract::rejection::JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let axum::Json(body) = body.map_err(json_rejection)?;
    let blocked = state.ops.blocked_words();
    let name = validate(&body.name, &blocked).map_err(|e| match e {
        NameError::Length | NameError::Charset | NameError::Blocked => ApiError::new(Code::BadName),
    })?;
    // 微信玩家：公司名属于用户生成内容，要过微信内容安全接口（M5）。H5 匿名玩家没有 openid，只走上面的本地校验。
    let openid: Option<String> = sqlx::query_scalar("SELECT wx_openid FROM players WHERE id = $1")
        .bind(session.player_id)
        .fetch_one(&state.pool)
        .await?;
    let verdict = if let Some(openid) = openid {
        match state.wx.msg_sec_check(&openid, &name).await {
            Ok(TextVerdict::Pass) => NameVerdict::Pass,
            Ok(TextVerdict::Risky) => NameVerdict::Risky,
            // 服务器没配 AppSecret（开发环境）：没法查，放行；配了却连不上微信：宁可让玩家稍后再试，也不放过未审核的内容
            Err(WxError::Unconfigured) => {
                tracing::warn!("没配 AppSecret，公司名没有过内容安全检查");
                NameVerdict::Unchecked
            }
            Err(e) => {
                tracing::warn!("内容安全检查失败：{e:?}");
                return Err(ApiError::new(Code::WxUnavailable));
            }
        }
    } else {
        NameVerdict::Unchecked
    };

    let mut tx = state.pool.begin().await?;
    let old_name: Option<String> =
        sqlx::query_scalar("SELECT company_name FROM players WHERE id = $1 FOR UPDATE")
            .bind(session.player_id)
            .fetch_one(&mut *tx)
            .await?;

    if verdict == NameVerdict::Risky {
        record_name_change(
            &mut tx,
            session.player_id,
            old_name.as_deref(),
            &name,
            NameSource::Player,
            NameVerdict::Risky,
            None,
        )
        .await?;
        tx.commit().await?;
        return Err(ApiError::new(Code::BadName));
    }

    sqlx::query("UPDATE players SET company_name = $2 WHERE id = $1")
        .bind(session.player_id)
        .bind(&name)
        .execute(&mut *tx)
        .await?;
    record_name_change(
        &mut tx,
        session.player_id,
        old_name.as_deref(),
        &name,
        NameSource::Player,
        verdict,
        None,
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
