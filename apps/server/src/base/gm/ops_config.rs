//! GM 运营动态配置读写接口（DS-340 实现）。

use std::sync::{Arc, Mutex};

use axum::extract::{Path, State};
use axum::{Extension, Json};
use ops_protocol::{OpsConfigEntry, OpsConfigMap, PutOpsConfigRequest, PutOpsConfigResponse};
use sqlx::Row;

use crate::app::AppState;
use crate::base::ops_config::{OpsConfigCache, SetOpsConfigError, ValidatedOpsConfig};

use super::{with_idempotency, GmAuth, GmErrorResp};

pub async fn get_all(State(state): State<AppState>) -> Result<Json<OpsConfigMap>, GmErrorResp> {
    let rows = sqlx::query(
        "SELECT key, value, version, \
                (EXTRACT(EPOCH FROM updated_at) * 1000)::BIGINT AS updated_at \
         FROM ops_config ORDER BY key ASC",
    )
    .fetch_all(&state.pool)
    .await?;

    let mut map = OpsConfigMap::new();
    for row in rows {
        let key: String = row.try_get("key")?;
        map.insert(
            key,
            OpsConfigEntry {
                value: row.try_get("value")?,
                version: row.try_get("version")?,
                updated_at: row.try_get("updated_at")?,
            },
        );
    }
    Ok(Json(map))
}

pub async fn put(
    State(state): State<AppState>,
    Extension(auth): Extension<GmAuth>,
    Path(key): Path<String>,
    Json(req): Json<PutOpsConfigRequest>,
) -> Result<Json<PutOpsConfigResponse>, GmErrorResp> {
    let target = format!("ops_config:{key}");
    let pending: Arc<Mutex<Option<ValidatedOpsConfig>>> = Arc::new(Mutex::new(None));
    let pending_clone = pending.clone();
    let key_clone = key.clone();

    let resp = with_idempotency(
        &state.pool,
        auth.request_id,
        &auth.operator,
        "opsConfig.set",
        &target,
        move |conn| {
            Box::pin(async move {
                let validated = OpsConfigCache::validate_and_update(
                    conn,
                    &key_clone,
                    req.value,
                    req.expect_version,
                )
                .await
                .map_err(|e| match e {
                    SetOpsConfigError::UnknownKey(k) => {
                        GmErrorResp::not_found(format!("unknown ops_config key: {k}"))
                    }
                    SetOpsConfigError::InvalidValue(msg) => {
                        GmErrorResp::bad_request("INVALID_VALUE", msg)
                    }
                    SetOpsConfigError::VersionConflict => GmErrorResp::conflict(
                        "VERSION_CONFLICT",
                        "ops_config version conflict",
                    ),
                    SetOpsConfigError::Db(err) => GmErrorResp::from(err),
                })?;
                let version = validated.version();
                *pending_clone.lock().expect("pending lock") = Some(validated);
                Ok(PutOpsConfigResponse { version })
            })
        },
    )
    .await?;

    if let Some(validated) = pending.lock().expect("pending lock").take() {
        state.ops.apply_parsed(validated);
    }

    Ok(Json(resp))
}
