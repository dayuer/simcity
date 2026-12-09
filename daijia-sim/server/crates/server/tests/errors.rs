//! 错误格式测试：每种错误码断言状态码（对照 roadmap §2.3 表）和响应体。

use axum::body::to_bytes;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde_json::{json, Value};

use server::base::error::{ApiError, Code};

async fn render(err: ApiError) -> (StatusCode, Value) {
    let resp = err.into_response();
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("读响应体");
    (
        status,
        serde_json::from_slice(&bytes).expect("响应体是 JSON"),
    )
}

/// roadmap §2.3 的状态码表，逐条写死，防止实现和文档漂移。
/// no_auto 已随自动派单改版删除（批量跑不再要 up.auto，2026-11-20 §11）。
/// unknown_game 随 /api/{game} 路径引入（规格 §5.3）。
const EXPECTED: [(Code, u16, &str); 23] = [
    (Code::BadName, 400, "bad_name"),
    (Code::TooManyInputs, 400, "too_many_inputs"),
    (Code::Bankrupt, 400, "bankrupt"),
    (Code::BadBody, 400, "bad_body"),
    (Code::CmdRejected, 400, "cmd_rejected"),
    (Code::Unauthorized, 401, "unauthorized"),
    (Code::BadOrigin, 403, "bad_origin"),
    (Code::NotFound, 404, "not_found"),
    (Code::UnknownGame, 404, "unknown_game"),
    (Code::VersionConflict, 409, "version_conflict"),
    (Code::NightRunning, 409, "night_running"),
    (Code::NoCharges, 409, "no_charges"),
    (Code::NoTokens, 409, "no_tokens"),
    (Code::Shielded, 409, "shielded"),
    (Code::Cooldown, 409, "cooldown"),
    (Code::MaxTurfs, 409, "max_turfs"),
    (Code::Offseason, 409, "offseason"),
    (Code::Reload, 426, "reload"),
    (Code::TooMany, 429, "too_many"),
    (Code::Internal, 500, "internal"),
    (Code::WxLoginFailed, 401, "wx_login_failed"),
    (Code::WxUnavailable, 503, "wx_unavailable"),
    (Code::Maintenance, 503, "maintenance"),
];

#[tokio::test]
async fn every_error_code_has_the_documented_status_and_body() {
    assert_eq!(EXPECTED.len(), Code::ALL.len(), "表里要覆盖全部错误码");
    for (code, status, name) in EXPECTED {
        let (got_status, body) = render(ApiError::new(code)).await;
        assert_eq!(got_status.as_u16(), status, "{name} 的状态码");
        assert_eq!(body, json!({ "error": name }), "{name} 的响应体");
    }
}

#[tokio::test]
async fn extra_fields_are_merged_and_cannot_override_the_code() {
    let err = ApiError::new(Code::CmdRejected)
        .with("reason", "not_enough_cash")
        .with("error", "hacked");
    let (status, body) = render(err).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        body,
        json!({ "error": "cmd_rejected", "reason": "not_enough_cash" })
    );

    let (status, body) =
        render(ApiError::new(Code::NoCharges).with("nextChargeAt", 1_700_000_000_000_i64)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        body,
        json!({ "error": "no_charges", "nextChargeAt": 1_700_000_000_000_i64 })
    );
}

#[tokio::test]
async fn internal_error_does_not_leak_details() {
    let (status, body) = render(ApiError::internal("relation \"saves\" does not exist")).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body, json!({ "error": "internal" }));
}
