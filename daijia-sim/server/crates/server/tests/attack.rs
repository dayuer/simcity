//! DS-25 安全审查的攻击用例（只留与登录方式无关的部分）：会话 Cookie、Origin、限流、错误响应体。
//! 票据伪造类用例随票据登录一起删除（DS-93）。断言的是安全时应有的行为。

mod common;

use std::sync::atomic::{AtomicU64, Ordering};

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, Response, StatusCode};
use axum::Router;
use base64::Engine;
use serde_json::json;
use server::app::{router, AppState};
use server::base::session::{hash_token, new_token};
use sqlx::PgPool;
use tower::ServiceExt;

const ORIGIN: &str = "https://game.example";
static N: AtomicU64 = AtomicU64::new(0);

fn fresh_ip() -> String {
    let n = N.fetch_add(1, Ordering::SeqCst);
    format!("10.{}.{}.{}", (n >> 16) & 255, (n >> 8) & 255, n & 255)
}

async fn setup() -> (Router, AppState, PgPool) {
    let (pool, url) = common::fresh_db().await;
    let state = AppState::new(pool.clone(), common::config(&url));
    (router(state.clone()), state, pool)
}

async fn send(app: &Router, req: Request<Body>) -> Response<Body> {
    app.clone().oneshot(req).await.expect("响应")
}

async fn body_text(resp: Response<Body>) -> String {
    String::from_utf8_lossy(&to_bytes(resp.into_body(), usize::MAX).await.expect("读体")).to_string()
}

fn anon_req() -> Request<Body> {
    Request::post("/api/auth/anon")
        .header(header::ORIGIN, ORIGIN)
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-real-ip", fresh_ip())
        .body(Body::from(json!({ "city": "jiangcheng" }).to_string()))
        .expect("请求")
}

fn me_req(cookie: &str) -> Request<Body> {
    Request::get("/api/me")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header("x-real-ip", fresh_ip())
        .body(Body::empty())
        .expect("请求")
}

fn logout_req(cookie: &str) -> Request<Body> {
    Request::post("/api/auth/logout")
        .header(header::ORIGIN, ORIGIN)
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header("x-real-ip", fresh_ip())
        .body(Body::empty())
        .expect("请求")
}

fn set_cookie(resp: &Response<Body>) -> Option<String> {
    resp.headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|v| v.starts_with("__Host-sid="))
        .map(str::to_string)
}

/// 直接在库里建一个匿名玩家、会话和存档，返回 Cookie 值和玩家 ID。
async fn db_session(pool: &PgPool, expires_in: &str) -> (String, i64) {
    let pid: i64 = sqlx::query_scalar("INSERT INTO players (recovery_hash) VALUES ($1) RETURNING id")
        .bind(&hash_token(&new_token())[..])
        .fetch_one(pool)
        .await
        .expect("玩家");
    let tok = new_token();
    sqlx::query(&format!(
        "INSERT INTO sessions (token_hash, player_id, expires_at) VALUES ($1, $2, now() + interval '{expires_in}')"
    ))
    .bind(&hash_token(&tok)[..])
    .bind(pid)
    .execute(pool)
    .await
    .expect("会话");
    sqlx::query("INSERT INTO saves (player_id, game, data, charges) VALUES ($1, 'daijia', '{}'::jsonb, 8)")
        .bind(pid)
        .execute(pool)
        .await
        .expect("存档");
    (tok, pid)
}

#[tokio::test]
async fn cookie_attributes_entropy_and_hash_only() {
    let (app, _, pool) = setup().await;
    let resp = send(&app, anon_req()).await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let line = set_cookie(&resp).expect("Set-Cookie");
    let lower = line.to_ascii_lowercase();
    assert!(!lower.contains("domain"), "__Host- 不能带 Domain");
    for a in ["; Path=/;", "; Secure", "; HttpOnly", "; SameSite=Lax", "; Max-Age=604800"] {
        assert!(line.contains(a), "缺少 {a}");
    }
    let tok = line["__Host-sid=".len()..].split(';').next().expect("值").to_string();
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(&tok).expect("base64");
    assert_eq!(raw.len(), 32, "32 字节随机数");
    // 库里只有 32 字节哈希，任何列都不含 cookie 原文或其原始字节。
    let rows: Vec<(Vec<u8>, String)> = sqlx::query_as("SELECT token_hash, row_to_json(s)::text FROM sessions s")
        .fetch_all(&pool)
        .await
        .expect("会话行");
    assert_eq!(rows.len(), 1);
    let hexraw: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(rows[0].0, hash_token(&tok).to_vec());
    assert!(!rows[0].1.contains(&tok) && !rows[0].1.contains(&hexraw));
    // 两次建号的 Cookie 不同。
    let tok2 = common::anon_login(&app, "jiangcheng").await;
    assert_ne!(tok, tok2);
}

#[tokio::test]
async fn deleting_the_session_row_makes_the_old_cookie_401() {
    let (app, _, pool) = setup().await;
    let cookie = common::anon_login(&app, "jiangcheng").await;
    // 登录没有走过 /api/me，缓存里还没有这个会话。
    sqlx::query("DELETE FROM sessions").execute(&pool).await.expect("删会话");
    assert_eq!(send(&app, me_req(&cookie)).await.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn requests_without_cookie_are_401() {
    let (app, _, _) = setup().await;
    let resp = send(&app, Request::get("/api/me").body(Body::empty()).expect("请求")).await;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn banned_player_uncached_is_401() {
    let (app, _, pool) = setup().await;
    let (tok, pid) = db_session(&pool, "7 days").await;
    sqlx::query("UPDATE players SET banned = true WHERE id = $1")
        .bind(pid)
        .execute(&pool)
        .await
        .expect("封号");
    assert_eq!(send(&app, me_req(&tok)).await.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn logout_on_cached_session_is_effective() {
    let (app, _, pool) = setup().await;
    let (tok, _) = db_session(&pool, "7 days").await;
    assert_eq!(send(&app, me_req(&tok)).await.status(), StatusCode::OK);
    assert_eq!(send(&app, logout_req(&tok)).await.status(), StatusCode::NO_CONTENT);
    assert_eq!(send(&app, me_req(&tok)).await.status(), StatusCode::UNAUTHORIZED);
}

/// 竞态：/me 在 SELECT 之后、写缓存之前，登出完成；/me 不能把已删除的会话写回缓存。
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn logout_race_does_not_repopulate_cache() {
    let (app, _, pool) = setup().await;
    let mut revived = 0;
    for _ in 0..200 {
        let (tok, _) = db_session(&pool, "2 days").await; // 需要顺延，拉长 SELECT 到写缓存的窗口
        let a = {
            let app = app.clone();
            let tok = tok.clone();
            tokio::spawn(async move {
                for _ in 0..3 {
                    let _ = app.clone().oneshot(me_req(&tok)).await.expect("响应");
                }
            })
        };
        let l = {
            let app = app.clone();
            let tok = tok.clone();
            tokio::spawn(async move { app.oneshot(logout_req(&tok)).await.expect("响应").status() })
        };
        a.await.expect("任务");
        if l.await.expect("任务") != StatusCode::NO_CONTENT {
            continue;
        }
        let gone: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE token_hash = $1")
            .bind(&hash_token(&tok)[..])
            .fetch_one(&pool)
            .await
            .expect("统计");
        if gone == 0 && send(&app, me_req(&tok)).await.status() == StatusCode::OK {
            revived += 1;
        }
    }
    assert_eq!(revived, 0, "登出后会话被竞态写回缓存");
}

#[tokio::test]
async fn renewal_behaviour() {
    let (app, _, pool) = setup().await;
    let (tok, _) = db_session(&pool, "2 days").await;
    let resp = send(&app, me_req(&tok)).await;
    let sc = set_cookie(&resp).unwrap_or_default();
    assert!(sc.contains("Max-Age=604800"), "{sc}");
    assert!(sc.contains(&tok), "顺延的是同一个值");
    let days: f64 = sqlx::query_scalar(
        "SELECT (extract(epoch FROM expires_at - now()) / 86400)::float8 FROM sessions WHERE token_hash = $1",
    )
    .bind(&hash_token(&tok)[..])
    .fetch_one(&pool)
    .await
    .expect("到期时间");
    assert!(days > 6.99 && days <= 7.0);
    // 缓存命中时不再下发。
    assert!(set_cookie(&send(&app, me_req(&tok)).await).is_none());

    // 剩 6.5 天的不顺延。
    let (tok2, _) = db_session(&pool, "6 days 12 hours").await;
    assert!(set_cookie(&send(&app, me_req(&tok2)).await).is_none());
    // 已过期的会话：401 且不下发 Cookie。
    let (tok3, _) = db_session(&pool, "-1 second").await;
    let r = send(&app, me_req(&tok3)).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    assert!(set_cookie(&r).is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn cookie_slot_does_not_leak_between_concurrent_requests() {
    let (app, _, pool) = setup().await;
    let mut leaks = 0;
    for _ in 0..30 {
        let (tok, _) = db_session(&pool, "2 days").await;
        let mut hs = Vec::new();
        for i in 0..10 {
            let app = app.clone();
            let tok = tok.clone();
            hs.push(tokio::spawn(async move {
                let req = if i == 0 {
                    me_req(&tok)
                } else {
                    Request::get("/api/health")
                        .header("x-real-ip", fresh_ip())
                        .body(Body::empty())
                        .expect("请求")
                };
                (i, set_cookie(&app.oneshot(req).await.expect("响应")))
            }));
        }
        for h in hs {
            let (i, sc) = h.await.expect("任务");
            if i != 0 && sc.is_some() {
                leaks += 1;
            }
        }
    }
    assert_eq!(leaks, 0);
}

#[tokio::test]
async fn logout_on_renewing_session_only_clears() {
    let (app, _, pool) = setup().await;
    let (tok, _) = db_session(&pool, "2 days").await;
    let r = send(&app, logout_req(&tok)).await;
    let all: Vec<String> = r
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().expect("ascii").to_string())
        .collect();
    assert_eq!(all.len(), 1);
    assert!(all[0].contains("Max-Age=0"));
}

#[tokio::test]
async fn unauthenticated_client_cannot_exhaust_player_bucket() {
    let (app, _, pool) = setup().await;
    let (tok, _) = db_session(&pool, "7 days").await;
    for _ in 0..50 {
        let s = send(&app, me_req("garbage-cookie-value")).await.status();
        assert_eq!(s, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(send(&app, me_req(&tok)).await.status(), StatusCode::OK);
}

#[tokio::test]
async fn anon_limiter_counts_invalid_and_unparseable_bodies() {
    let (app, _, _) = setup().await;
    let ip = "192.0.2.77";
    let mk = |body: &'static str| {
        Request::post("/api/auth/anon")
            .header(header::ORIGIN, ORIGIN)
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-real-ip", ip)
            .body(Body::from(body))
            .expect("请求")
    };
    // 坏城市、坏 JSON 都要计数：20 次之内用完配额，之后即使请求合法也是 429。
    for i in 0..20 {
        let s = send(&app, mk(if i % 2 == 0 { r#"{"city":"nowhere"}"# } else { "{" })).await.status();
        assert_ne!(s, StatusCode::TOO_MANY_REQUESTS, "第 {i} 次不应被限流");
    }
    assert_eq!(send(&app, mk(r#"{"city":"jiangcheng"}"#)).await.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn origin_variants_are_403() {
    let (app, _, pool) = setup().await;
    let (tok, _) = db_session(&pool, "7 days").await;
    let bad = [
        "null",
        "",
        "https://game.example.evil.com",
        "https://evil.com",
        "https://game.example:443",
        "https://game.example/",
        "http://game.example",
        "HTTPS://GAME.EXAMPLE",
        "https://game.exampl",
        "https://game.example ",
        "https://xgame.example",
    ];
    for m in ["POST", "PUT", "PATCH", "DELETE"] {
        for o in bad {
            let req = Request::builder()
                .method(m)
                .uri("/api/auth/logout")
                .header(header::ORIGIN, o)
                .header(header::COOKIE, format!("__Host-sid={tok}"))
                .header("x-real-ip", fresh_ip())
                .body(Body::empty())
                .expect("请求");
            let s = send(&app, req).await.status();
            assert_eq!(s, StatusCode::FORBIDDEN, "{m} Origin={o:?} -> {s}");
        }
    }
    // 两个 Origin 头，第一个是错的。
    let req = Request::post("/api/auth/logout")
        .header(header::ORIGIN, "https://evil.com")
        .header(header::ORIGIN, ORIGIN)
        .header(header::COOKIE, format!("__Host-sid={tok}"))
        .header("x-real-ip", fresh_ip())
        .body(Body::empty())
        .expect("请求");
    assert_eq!(send(&app, req).await.status(), StatusCode::FORBIDDEN);
    // 会话仍在。
    assert_eq!(send(&app, me_req(&tok)).await.status(), StatusCode::OK);
}

#[tokio::test]
async fn error_bodies_leak_nothing() {
    let (pool, url) = common::fresh_db().await;
    let mut state = AppState::new(pool.clone(), common::config(&url));
    // 玩家配额换用极慢回填（每小时 10 次，回填间隔 6 分钟），避免因耗尽到发请求查库耗时超过 100ms
    // 导致多出一个配额而偶发返回 200。
    state.limits = std::sync::Arc::new(server::base::guard::Limits {
        player: governor::RateLimiter::keyed(governor::Quota::per_hour(
            std::num::NonZeroU32::new(10).expect("10"),
        )),
        ..server::base::guard::Limits::new()
    });
    let app = router(state.clone());
    let mut report: Vec<(String, u16, String)> = Vec::new();
    let mut check = |name: &str, status: u16, body: String| report.push((name.to_string(), status, body));

    let r = send(&app, me_req("nope")).await;
    let s = r.status().as_u16();
    check("401 me", s, body_text(r).await);

    let r = send(
        &app,
        Request::post("/api/auth/logout").header(header::ORIGIN, "null").body(Body::empty()).expect("请求"),
    )
    .await;
    let s = r.status().as_u16();
    check("403", s, body_text(r).await);

    for (name, ct, body) in [
        ("bad json", Some("application/json"), "{"),
        ("no content-type", None, r#"{"city":"jiangcheng"}"#),
        ("missing field", Some("application/json"), r#"{"cit":1}"#),
        ("bad city", Some("application/json"), r#"{"city":"nowhere"}"#),
    ] {
        let mut b = Request::post("/api/auth/anon").header(header::ORIGIN, ORIGIN).header("x-real-ip", fresh_ip());
        if let Some(ct) = ct {
            b = b.header(header::CONTENT_TYPE, ct);
        }
        let r = send(&app, b.body(Body::from(body)).expect("请求")).await;
        let s = r.status().as_u16();
        check(name, s, body_text(r).await);
    }

    let big = json!({ "city": "a".repeat(300 * 1024) }).to_string();
    let r = send(
        &app,
        Request::post("/api/auth/anon")
            .header(header::ORIGIN, ORIGIN)
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-real-ip", fresh_ip())
            .body(Body::from(big))
            .expect("请求"),
    )
    .await;
    let s = r.status().as_u16();
    check("413", s, body_text(r).await);

    let r = send(&app, Request::get("/api/nope").body(Body::empty()).expect("请求")).await;
    let s = r.status().as_u16();
    check("404", s, body_text(r).await);
    let r = send(
        &app,
        Request::delete("/api/me").header(header::ORIGIN, ORIGIN).body(Body::empty()).expect("请求"),
    )
    .await;
    let s = r.status().as_u16();
    check("405", s, body_text(r).await);

    // 429：用限流器直接耗尽配额，避免依赖机器速度。
    let (tok, pid) = db_session(&pool, "7 days").await;
    for _ in 0..10 {
        assert!(state.limits.player.check_key(&pid).is_ok());
    }
    let r = send(&app, me_req(&tok)).await;
    let s = r.status().as_u16();
    check("429", s, body_text(r).await);

    // 500：关闭连接池。
    let (tok2, _) = db_session(&pool, "7 days").await;
    pool.close().await;
    let r = send(&app, me_req(&tok2)).await;
    let s = r.status().as_u16();
    check("500 pool closed", s, body_text(r).await);

    let leaky: Vec<&(String, u16, String)> = report
        .iter()
        .filter(|(_, _, body)| !(body.is_empty() || body.starts_with("{\"error\":")))
        .collect();
    assert!(leaky.is_empty(), "非统一格式或可能泄露的响应体：{leaky:#?}");
}
