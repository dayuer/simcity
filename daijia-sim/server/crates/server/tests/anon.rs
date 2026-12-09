//! 匿名设备账号和恢复码（DS-79）的集成测试。

mod common;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, Response, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use server::app::{router, AppState};
use server::base::config::Config;
use sqlx::PgPool;
use tower::ServiceExt;

async fn setup() -> (Router, AppState, PgPool) {
    let (pool, url) = common::fresh_db().await;
    let config = Config::from_lookup(|k| match k {
        "DATABASE_URL" => Some(url.clone()),
        "ORIGIN" => Some("https://game.example".to_string()),
        "RECOVERY_PEPPER" => Some("cd".repeat(32)),
        _ => None,
    })
    .expect("测试配置");
    let state = AppState::new(pool.clone(), config);
    (router(state.clone()), state, pool)
}

async fn send(app: &Router, req: Request<Body>) -> Response<Body> {
    app.clone().oneshot(req).await.expect("请求")
}

async fn body_json(resp: Response<Body>) -> Value {
    let bytes = to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("读响应体");
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

fn cookie_from(resp: &Response<Body>) -> String {
    let line = resp
        .headers()
        .get(header::SET_COOKIE)
        .expect("Set-Cookie")
        .to_str()
        .expect("ascii")
        .to_string();
    line["__Host-sid=".len()..]
        .split(';')
        .next()
        .expect("值")
        .to_string()
}

fn post(path: &str, body: Value, cookie: Option<&str>) -> Request<Body> {
    let mut b = Request::post(path)
        .header(header::ORIGIN, "https://game.example")
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(c) = cookie {
        b = b.header(header::COOKIE, format!("__Host-sid={c}"));
    }
    b.body(Body::from(body.to_string())).expect("请求")
}

/// 建号，返回 (Cookie, 恢复码)。
async fn anon(app: &Router, city: &str) -> (String, String) {
    let resp = send(app, post("/api/auth/anon", json!({ "city": city }), None)).await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let cookie = cookie_from(&resp);
    let code = body_json(resp).await["recoveryCode"]
        .as_str()
        .expect("恢复码")
        .to_string();
    (cookie, code)
}

async fn me(app: &Router, cookie: &str) -> (StatusCode, Value) {
    let resp = send(
        app,
        Request::get("/api/me")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .body(Body::empty())
            .expect("请求"),
    )
    .await;
    let status = resp.status();
    (status, body_json(resp).await)
}

#[tokio::test]
async fn anon_account_works_and_logout_invalidates_the_cookie() {
    let (app, _, _) = setup().await;
    let (cookie, code) = anon(&app, "jiangcheng").await;
    assert_eq!(code.len(), 19, "XXXX-XXXX-XXXX-XXXX 共 19 个字符");

    let (status, body) = me(&app, &cookie).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["cityCode"], json!("jiangcheng"));
    assert_eq!(body["cityName"], json!("江城"), "显示名由服务器给出");

    let resp = send(
        &app,
        Request::post("/api/auth/logout")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .body(Body::empty())
            .expect("请求"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    assert_eq!(me(&app, &cookie).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn recovery_code_logs_in_on_another_device_with_the_same_save() {
    let (app, _, pool) = setup().await;
    let (phone, code) = anon(&app, "jiangcheng").await;

    // 手机上的存档被改过（这里直接写库模拟）。
    sqlx::query("UPDATE saves SET data = '{\"cash\": 4242}'::jsonb WHERE player_id = (SELECT id FROM players WHERE recovery_hash IS NOT NULL LIMIT 1)")
        .execute(&pool)
        .await
        .expect("改存档");

    // 平板用恢复码登录（输入时大小写、连字符、空格都可以）。
    let resp = send(
        &app,
        post(
            "/api/auth/recover",
            json!({ "code": code.to_lowercase().replace('-', " ") }),
            None,
        ),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    let tablet = cookie_from(&resp);

    let (_, phone_me) = me(&app, &phone).await;
    let (status, tablet_me) = me(&app, &tablet).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(tablet_me["playerId"], phone_me["playerId"]);
    assert_eq!(
        tablet_me["state"]["cash"],
        json!(4242),
        "两台设备看到同一份存档"
    );
}

#[tokio::test]
async fn reset_makes_the_old_code_fail_and_the_new_one_work() {
    let (app, _, _) = setup().await;
    let (phone, old_code) = anon(&app, "jiangcheng").await;

    let resp = send(
        &app,
        Request::post("/api/auth/reset-code")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={phone}"))
            .body(Body::empty())
            .expect("请求"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let new_code = body_json(resp).await["recoveryCode"]
        .as_str()
        .expect("新码")
        .to_string();
    assert_ne!(new_code, old_code);

    let resp = send(
        &app,
        post("/api/auth/recover", json!({ "code": old_code }), None),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "旧码立即失效");
    let resp = send(
        &app,
        post("/api/auth/recover", json!({ "code": new_code }), None),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT, "新码可用");
}

#[tokio::test]
async fn recovery_code_is_stored_only_as_a_hash() {
    let (app, _, pool) = setup().await;
    let (_, code) = anon(&app, "jiangcheng").await;
    let stored: Vec<u8> =
        sqlx::query_scalar("SELECT recovery_hash FROM players WHERE recovery_hash IS NOT NULL")
            .fetch_one(&pool)
            .await
            .expect("哈希");
    assert_eq!(stored.len(), 32, "只存 32 字节的 SHA-256");
    assert!(
        !stored
            .windows(4)
            .any(|w| code.as_bytes().windows(4).any(|c| c == w)),
        "库里不能有明文片段"
    );
    let plain: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM players WHERE recovery_hash = convert_to($1, 'UTF8')",
    )
    .bind(&code)
    .fetch_one(&pool)
    .await
    .expect("查明文");
    assert_eq!(plain, 0, "恢复码明文不能出现在库里");
}

#[tokio::test]
async fn eleventh_wrong_recovery_attempt_in_a_minute_is_429() {
    let (app, state, _) = setup().await;
    // 直接耗尽配额，避免依赖机器速度（每分钟 10 次）。
    for _ in 0..10 {
        assert!(state
            .limits
            .recover
            .check_key(&"198.51.100.20".to_string())
            .is_ok());
    }
    let resp = send(
        &app,
        Request::post("/api/auth/recover")
            .header(header::ORIGIN, "https://game.example")
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-real-ip", "198.51.100.20")
            .body(Body::from(
                json!({ "code": "ABCD-EFGH-JKLM-NPQR" }).to_string(),
            ))
            .expect("请求"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body_json(resp).await, json!({ "error": "too_many" }));
}

#[tokio::test]
async fn wrong_code_is_401_and_bad_city_is_400() {
    let (app, _, _) = setup().await;
    let resp = send(
        &app,
        post(
            "/api/auth/recover",
            json!({ "code": "ABCD-EFGH-JKLM-NPQR" }),
            None,
        ),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    let resp = send(&app, post("/api/auth/anon", json!({ "city": "   " }), None)).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn reset_kicks_out_the_session_that_used_the_old_code() {
    // DS-80 审查：泄露的码登录拿到的会话，重置后必须失效。
    let (app, _, _) = setup().await;
    let (phone, code) = anon(&app, "jiangcheng").await;
    let thief = cookie_from(
        &send(
            &app,
            post("/api/auth/recover", json!({ "code": code }), None),
        )
        .await,
    );

    let resp = send(
        &app,
        Request::post("/api/auth/reset-code")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={phone}"))
            .body(Body::empty())
            .expect("请求"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        me(&app, &thief).await.0,
        StatusCode::UNAUTHORIZED,
        "小偷的会话被踢掉"
    );
    assert_eq!(
        me(&app, &phone).await.0,
        StatusCode::OK,
        "重置的人自己的会话仍有效"
    );
}

#[tokio::test]
async fn responses_carrying_the_code_are_not_cacheable() {
    let (app, _, _) = setup().await;
    let resp = send(
        &app,
        post("/api/auth/anon", json!({ "city": "jiangcheng" }), None),
    )
    .await;
    assert_eq!(
        resp.headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
}

#[tokio::test]
async fn city_must_be_a_code_from_the_list() {
    // DS-92：列表外、空串、显示名代替编码、大小写或空格不同，都返回 400 bad_body。
    let (app, _, _) = setup().await;
    for bad in ["c1", "", "   ", "江城", "Jiangcheng", "jiangcheng ", "beijing"] {
        let resp = send(&app, post("/api/auth/anon", json!({ "city": bad }), None)).await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "城市 {bad:?} 应被拒绝");
        assert_eq!(body_json(resp).await, json!({ "error": "bad_body" }), "城市 {bad:?}");
    }
}

#[tokio::test]
async fn city_from_the_list_creates_an_account_and_me_reports_code_and_name() {
    let (app, _, _) = setup().await;
    let (cookie, _) = anon(&app, "jiangcheng").await;
    let (status, body) = me(&app, &cookie).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["cityCode"], json!("jiangcheng"));
    assert_eq!(body["cityName"], json!("江城"));
}

#[tokio::test]
async fn cities_endpoint_lists_codes_and_names_without_login() {
    let (app, _, _) = setup().await;
    let resp = send(&app, Request::get("/api/cities").body(Body::empty()).expect("请求")).await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(body_json(resp).await, json!([{ "code": "jiangcheng", "name": "江城" }]));
}
