//! GM 玩法数值配置校验接口（DS-344 实现）。

use axum::Json;
use ops_protocol::{ValidateGameplayConfigRequest, ValidateGameplayConfigResponse};

use crate::base::gm::GmErrorResp;

pub async fn validate(
    Json(req): Json<ValidateGameplayConfigRequest>,
) -> Result<Json<ValidateGameplayConfigResponse>, GmErrorResp> {
    match daijia::config::validate_jsonc(&req.text) {
        Ok(hash) => Ok(Json(ValidateGameplayConfigResponse {
            ok: true,
            hash: Some(hash),
            errors: vec![],
        })),
        Err(errors) => Ok(Json(ValidateGameplayConfigResponse {
            ok: false,
            hash: None,
            errors,
        })),
    }
}
