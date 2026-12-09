//! DS-344：GM 玩法数值配置校验与 Schema 测试。

mod common;

use std::sync::Arc;

use axum::body::to_bytes;
use axum::http::StatusCode;
use ops_protocol::{Manifest, ValidateGameplayConfigResponse};
use serde_json::json;
use tower::ServiceExt;

#[tokio::test]
async fn validate_repo_config_and_reject_unknown_or_out_of_range() {
    let (pool, url) = common::fresh_db().await;
    let now_ms = 1_700_000_000_000_i64;
    let state = server::app::AppState::new(pool, common::gm_config(&url))
        .with_clock(Arc::new(move || now_ms));
    let gm_app = server::base::gm::router_with(state.clone(), server::games::daijia::gm::routes());

    // 1. manifest.gameplayConfig.schema 非空且为合法 JSON Schema
    let resp = gm_app
        .clone()
        .oneshot(common::signed_gm_request(
            "GET",
            "/gm/v1/manifest",
            vec![],
            "550e8400-e29b-41d4-a716-446655440501",
            now_ms,
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let manifest: Manifest =
        serde_json::from_slice(&to_bytes(resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    let gp = manifest.gameplay_config.expect("gameplayConfig");
    assert_eq!(gp.repo, "dayuer/sim-daijia");
    assert_eq!(gp.path, "config/games/daijia.jsonc");
    assert!(gp.schema["properties"]["economy"].is_object());

    // 2. 校验仓库自带的 config/games/daijia.jsonc -> ok=true 且 hash 等于 config_hash()
    let repo_jsonc = include_str!("../../../games/daijia/config/daijia.jsonc");
    let resp = gm_app
        .clone()
        .oneshot(common::signed_gm_request(
            "POST",
            "/gm/v1/gameplay-config/validate",
            serde_json::to_vec(&json!({ "text": repo_jsonc })).unwrap(),
            "550e8400-e29b-41d4-a716-446655440502",
            now_ms,
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let res: ValidateGameplayConfigResponse =
        serde_json::from_slice(&to_bytes(resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert!(res.ok, "errors: {:?}", res.errors);
    assert_eq!(res.hash.as_deref(), Some(daijia::config::config_hash()));
    assert!(res.errors.is_empty());

    // 3. 拼错字段名 -> ok=false 且指出字段
    let resp = gm_app
        .clone()
        .oneshot(common::signed_gm_request(
            "POST",
            "/gm/v1/gameplay-config/validate",
            serde_json::to_vec(&json!({ "text": r#"{ "alliance": { "alliance_fe": 1 } }"# }))
                .unwrap(),
            "550e8400-e29b-41d4-a716-446655440503",
            now_ms,
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let bad_field: ValidateGameplayConfigResponse =
        serde_json::from_slice(&to_bytes(resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert!(!bad_field.ok);
    assert!(bad_field.hash.is_none());
    assert!(bad_field.errors.iter().any(|e| e.contains("alliance_fe")));

    // 4. 概率超 1 -> ok=false 且指出字段
    let resp = gm_app
        .clone()
        .oneshot(common::signed_gm_request(
            "POST",
            "/gm/v1/gameplay-config/validate",
            serde_json::to_vec(&json!({ "text": r#"{ "accident": { "trip_base_p": 1.5 } }"# }))
                .unwrap(),
            "550e8400-e29b-41d4-a716-446655440504",
            now_ms,
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let bad_range: ValidateGameplayConfigResponse =
        serde_json::from_slice(&to_bytes(resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert!(!bad_range.ok);
    assert!(bad_range
        .errors
        .iter()
        .any(|e| e.contains("accident.trip_base_p")));
}
