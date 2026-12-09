//! DS-58 压测工具：5,000 WebSocket 连接分布在 100 片区，持续挑战并统计 turf.changed 推送延迟分位与进程内存曲线。

use std::collections::HashMap;
use std::env;
use std::process::Command;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use sha2::{Digest, Sha256};
use simcore::Game;
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Notify;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

struct Config {
    database_url: String,
    host_port: String,
    origin: String,
    connections: usize,
    districts: usize,
    duration_sec: u64,
    challenge_interval_ms: u64,
    server_pid: Option<u32>,
}

fn parse_args() -> Result<Config, String> {
    let mut database_url = env::var("DATABASE_URL").ok();
    let mut host_port = "127.0.0.1:8080".to_string();
    let mut origin = "http://127.0.0.1:8080".to_string();
    let mut connections = 5000usize;
    let mut districts = 100usize;
    let mut duration_sec = 60u64;
    let mut challenge_interval_ms = 100u64;
    let mut server_pid = None;

    let args: Vec<String> = env::args().collect();
    let mut i = 1;
    while i < args.len() {
        let k = args[i].as_str();
        let next = |idx: usize| -> Result<String, String> {
            args.get(idx + 1)
                .cloned()
                .ok_or_else(|| format!("参数 {k} 缺少值"))
        };
        match k {
            "--database-url" => {
                database_url = Some(next(i)?);
                i += 2;
            }
            "--host" => {
                host_port = next(i)?;
                origin = format!("http://{host_port}");
                i += 2;
            }
            "--origin" => {
                origin = next(i)?;
                i += 2;
            }
            "--connections" => {
                connections = next(i)?.parse().map_err(|e| format!("connections: {e}"))?;
                i += 2;
            }
            "--districts" => {
                districts = next(i)?.parse().map_err(|e| format!("districts: {e}"))?;
                i += 2;
            }
            "--duration-sec" => {
                duration_sec = next(i)?.parse().map_err(|e| format!("duration-sec: {e}"))?;
                i += 2;
            }
            "--challenge-interval-ms" => {
                challenge_interval_ms = next(i)?
                    .parse()
                    .map_err(|e| format!("challenge-interval-ms: {e}"))?;
                i += 2;
            }
            "--server-pid" => {
                server_pid = Some(next(i)?.parse().map_err(|e| format!("server-pid: {e}"))?);
                i += 2;
            }
            other => return Err(format!("未知参数: {other}")),
        }
    }

    let database_url = database_url.ok_or_else(|| "缺少 DATABASE_URL 或 --database-url".to_string())?;
    Ok(Config {
        database_url,
        host_port,
        origin,
        connections,
        districts,
        duration_sec,
        challenge_interval_ms,
        server_pid,
    })
}

struct SeededClient {
    idx: usize,
    district_id: i64,
    token: String,
}

fn client_ip(idx: usize) -> String {
    format!("10.{}.{}.{}", (idx >> 16) & 255, (idx >> 8) & 255, (idx & 254) | 1)
}

async fn seed_loadtest_data(
    pool: &PgPool,
    districts: usize,
    connections: usize,
) -> Result<Vec<SeededClient>, sqlx::Error> {
    // 清理旧的压测数据
    sqlx::query("DELETE FROM players WHERE company_name LIKE '压测车队%'")
        .execute(pool)
        .await?;
    sqlx::query("DELETE FROM districts WHERE name LIKE '压测片区-%'")
        .execute(pool)
        .await?;

    let d_names: Vec<String> = (0..districts).map(|i| format!("压测片区-{i}")).collect();
    let d_cities: Vec<String> = vec!["jiangcheng".to_string(); districts];
    let district_ids: Vec<i64> = sqlx::query_scalar(
        "INSERT INTO districts (city, name)
         SELECT c, n FROM UNNEST($1::text[], $2::text[]) AS t(c, n)
         RETURNING id",
    )
    .bind(&d_cities)
    .bind(&d_names)
    .fetch_all(pool)
    .await?;

    // 为每个片区建 12 个商圈
    let mut t_dids = Vec::with_capacity(districts * 12);
    let mut t_slots = Vec::with_capacity(districts * 12);
    for &did in &district_ids {
        for slot in 0..12i16 {
            t_dids.push(did);
            t_slots.push(slot);
        }
    }
    sqlx::query(
        "INSERT INTO turfs (district_id, slot)
         SELECT d, s FROM UNNEST($1::bigint[], $2::smallint[]) AS t(d, s)
         ON CONFLICT DO NOTHING",
    )
    .bind(&t_dids)
    .bind(&t_slots)
    .execute(pool)
    .await?;

    let mut company_names = Vec::with_capacity(connections);
    let mut p_dids = Vec::with_capacity(connections);
    let mut tokens = Vec::with_capacity(connections);
    let mut hashes = Vec::with_capacity(connections);

    for i in 0..connections {
        let did = district_ids[i % district_ids.len()];
        let token = format!("loadtest-token-{i:06}");
        let hash: [u8; 32] = Sha256::digest(token.as_bytes()).into();
        company_names.push(format!("压测车队{i}"));
        p_dids.push(did);
        tokens.push(token);
        hashes.push(hash.to_vec());
    }

    let player_ids: Vec<i64> = sqlx::query_scalar(
        "INSERT INTO players (company_name, city, district_id)
         SELECT c, 'jiangcheng', did
         FROM UNNEST($1::text[], $2::bigint[]) AS t(c, did)
         RETURNING id",
    )
    .bind(&company_names)
    .bind(&p_dids)
    .fetch_all(pool)
    .await?;

    let state_json = serde_json::to_value(daijia::new_state()).expect("serialize daijia::State");
    let saves_json = vec![state_json; connections];
    sqlx::query(
        "INSERT INTO saves (player_id, game, data, charges, tokens)
         SELECT pid, $3, data, 8, 5
         FROM UNNEST($1::bigint[], $2::jsonb[]) AS t(pid, data)",
    )
    .bind(&player_ids)
    .bind(&saves_json)
    .bind(::daijia::Daijia::ID)
    .execute(pool)
    .await?;

    sqlx::query(
        "INSERT INTO sessions (token_hash, player_id, expires_at)
         SELECT h, pid, now() + interval '1 day'
         FROM UNNEST($1::bytea[], $2::bigint[]) AS t(h, pid)",
    )
    .bind(&hashes)
    .bind(&player_ids)
    .execute(pool)
    .await?;

    let out = (0..connections)
        .map(|i| SeededClient {
            idx: i,
            district_id: p_dids[i],
            token: tokens[i].clone(),
        })
        .collect();
    Ok(out)
}

async fn post_challenge(
    host_port: &str,
    origin: &str,
    token: &str,
    ip: &str,
    slot: i16,
) -> Result<u16, String> {
    let mut stream = TcpStream::connect(host_port)
        .await
        .map_err(|e| format!("connect: {e}"))?;
    let body = format!(r#"{{"slot":{slot}}}"#);
    let req = format!(
        "POST /api/turf/challenge HTTP/1.1\r\n\
         Host: {host_port}\r\n\
         Origin: {origin}\r\n\
         X-Real-IP: {ip}\r\n\
         Cookie: __Host-sid={token}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n\
         {body}",
        body.len()
    );
    stream
        .write_all(req.as_bytes())
        .await
        .map_err(|e| format!("write: {e}"))?;
    let mut buf = [0u8; 512];
    let n = stream
        .read(&mut buf)
        .await
        .map_err(|e| format!("read: {e}"))?;
    let head = String::from_utf8_lossy(&buf[..n]);
    let code = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    Ok(code)
}

fn sample_rss_kb(pid: u32) -> Option<u64> {
    let out = Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout).trim().parse::<u64>().ok()
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() as f64) * p).ceil() as usize;
    sorted[idx.saturating_sub(1).min(sorted.len() - 1)]
}

#[tokio::main]
async fn main() {
    let cfg = match parse_args() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("参数错误: {e}");
            std::process::exit(2);
        }
    };

    let pool = PgPoolOptions::new()
        .max_connections(16)
        .connect(&cfg.database_url)
        .await
        .expect("连接数据库失败");

    let t0 = Instant::now();
    let clients = seed_loadtest_data(&pool, cfg.districts, cfg.connections)
        .await
        .expect("写入压测数据失败");
    println!(
        "已写入 {} 个片区、{} 名玩家与会话（耗时 {:.2}s）",
        cfg.districts,
        clients.len(),
        t0.elapsed().as_secs_f64()
    );

    let ws_url = format!("ws://{}/ws", cfg.host_port);
    let connected = Arc::new(AtomicUsize::new(0));
    let failed = Arc::new(AtomicUsize::new(0));
    let msg_count = Arc::new(AtomicU64::new(0));
    let pending: Arc<Mutex<HashMap<(i64, i16), Instant>>> = Arc::new(Mutex::new(HashMap::new()));
    let latencies_ms: Arc<Mutex<Vec<f64>>> = Arc::new(Mutex::new(Vec::with_capacity(64_000)));
    let stop = Arc::new(Notify::new());

    // 分批建连，避免单瞬握手风暴
    let batch_size = 200;
    for chunk in clients.chunks(batch_size) {
        for c in chunk {
            let url = ws_url.clone();
            let origin = cfg.origin.clone();
            let token = c.token.clone();
            let did = c.district_id;
            let ip = client_ip(c.idx);
            let connected = Arc::clone(&connected);
            let failed = Arc::clone(&failed);
            let msg_count = Arc::clone(&msg_count);
            let pending = Arc::clone(&pending);
            let latencies_ms = Arc::clone(&latencies_ms);
            let stop = Arc::clone(&stop);

            tokio::spawn(async move {
                let mut req = match url.into_client_request() {
                    Ok(r) => r,
                    Err(_) => {
                        failed.fetch_add(1, Ordering::Relaxed);
                        return;
                    }
                };
                req.headers_mut()
                    .insert("Origin", origin.parse().unwrap());
                req.headers_mut()
                    .insert("X-Real-IP", ip.parse().unwrap());
                req.headers_mut()
                    .insert("Cookie", format!("__Host-sid={token}").parse().unwrap());

                let (ws_stream, _) = match tokio_tungstenite::connect_async(req).await {
                    Ok(res) => res,
                    Err(_) => {
                        failed.fetch_add(1, Ordering::Relaxed);
                        return;
                    }
                };
                connected.fetch_add(1, Ordering::Relaxed);
                let (mut write, mut read) = ws_stream.split();
                let mut ping_iv = tokio::time::interval(Duration::from_secs(15));
                ping_iv.tick().await;

                loop {
                    tokio::select! {
                        _ = stop.notified() => {
                            let _ = write.close().await;
                            break;
                        }
                        _ = ping_iv.tick() => {
                            if write.send(Message::Text(r#"{"t":"ping"}"#.into())).await.is_err() {
                                break;
                            }
                        }
                        incoming = read.next() => {
                            match incoming {
                                Some(Ok(Message::Text(txt))) => {
                                    if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                                        if v.get("t").and_then(|x| x.as_str()) == Some("turf.changed") {
                                            msg_count.fetch_add(1, Ordering::Relaxed);
                                            if let Some(slot) = v.get("slot").and_then(|x| x.as_i64()) {
                                                let map = pending.lock().unwrap();
                                                if let Some(sent_at) = map.get(&(did, slot as i16)) {
                                                    let ms = sent_at.elapsed().as_secs_f64() * 1000.0;
                                                    drop(map);
                                                    latencies_ms.lock().unwrap().push(ms);
                                                }
                                            }
                                        }
                                    }
                                }
                                Some(Ok(_)) => {}
                                _ => break,
                            }
                        }
                    }
                }
            });
        }
        tokio::time::sleep(Duration::from_millis(40)).await;
    }

    // 等待全部握手完成
    for _ in 0..50 {
        if connected.load(Ordering::Relaxed) + failed.load(Ordering::Relaxed) >= clients.len() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    println!(
        "WS 连接完成：成功 {} / 失败 {}",
        connected.load(Ordering::Relaxed),
        failed.load(Ordering::Relaxed)
    );

    // 定期重置压测玩家出车令与保护期，确保持续挑战能产生 turf.changed
    let pool_refill = pool.clone();
    let stop_refill = Arc::clone(&stop);
    tokio::spawn(async move {
        let mut iv = tokio::time::interval(Duration::from_secs(15));
        loop {
            tokio::select! {
                _ = stop_refill.notified() => break,
                _ = iv.tick() => {
                    let _ = sqlx::query(
                        "UPDATE turfs SET shield_until = NULL
                         WHERE district_id IN (SELECT id FROM districts WHERE name LIKE '压测片区-%')"
                    ).execute(&pool_refill).await;
                    let _ = sqlx::query(
                        "UPDATE saves SET tokens = 5
                         WHERE game = $1
                           AND player_id IN (SELECT id FROM players WHERE company_name LIKE '压测车队%')"
                    ).bind(::daijia::Daijia::ID).execute(&pool_refill).await;
                }
            }
        }
    });

    // 内存采样
    let rss_samples: Arc<Mutex<Vec<(u64, u64)>>> = Arc::new(Mutex::new(Vec::new()));
    if let Some(pid) = cfg.server_pid {
        let rss_samples = Arc::clone(&rss_samples);
        let stop_mem = Arc::clone(&stop);
        tokio::spawn(async move {
            let start = Instant::now();
            let mut iv = tokio::time::interval(Duration::from_secs(5));
            loop {
                tokio::select! {
                    _ = stop_mem.notified() => break,
                    _ = iv.tick() => {
                        if let Some(kb) = sample_rss_kb(pid) {
                            let sec = start.elapsed().as_secs();
                            println!("[mem] t={sec}s rss={kb} KB ({:.1} MB)", kb as f64 / 1024.0);
                            rss_samples.lock().unwrap().push((sec, kb));
                        }
                    }
                }
            }
        });
    }

    // 持续挑战循环
    let run_start = Instant::now();
    let mut seq = 0usize;
    let mut challenge_ok = 0u64;
    let mut challenge_err = 0u64;
    while run_start.elapsed() < Duration::from_secs(cfg.duration_sec) {
        let c = &clients[seq % clients.len()];
        let slot = ((seq / clients.len()) % 12) as i16;
        seq += 1;
        {
            pending.lock().unwrap().insert((c.district_id, slot), Instant::now());
        }
        match post_challenge(&cfg.host_port, &cfg.origin, &c.token, &client_ip(c.idx), slot).await {
            Ok(200) => challenge_ok += 1,
            _ => challenge_err += 1,
        }
        tokio::time::sleep(Duration::from_millis(cfg.challenge_interval_ms)).await;
    }

    tokio::time::sleep(Duration::from_millis(500)).await;
    stop.notify_waiters();

    let mut lats = latencies_ms.lock().unwrap().clone();
    lats.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let p50 = percentile(&lats, 0.50);
    let p95 = percentile(&lats, 0.95);
    let p99 = percentile(&lats, 0.99);
    let max = lats.last().copied().unwrap_or(0.0);

    println!("=== 压测结果 ===");
    println!("持续时间: {}s | WS 连接: {} | 挑战成功/非200: {}/{}", cfg.duration_sec, connected.load(Ordering::Relaxed), challenge_ok, challenge_err);
    println!("turf.changed 接收总数: {} | 样本数: {}", msg_count.load(Ordering::Relaxed), lats.len());
    println!("turf.changed 延迟 (ms): P50={p50:.1} P95={p95:.1} P99={p99:.1} Max={max:.1}");

    {
        let mems = rss_samples.lock().unwrap();
        if let (Some(first), Some(last)) = (mems.first(), mems.last()) {
            let min_kb = mems.iter().map(|x| x.1).min().unwrap_or(0);
            let max_kb = mems.iter().map(|x| x.1).max().unwrap_or(0);
            println!(
                "进程 RSS (KB): start={} min={} max={} end={} delta={}",
                first.1,
                min_kb,
                max_kb,
                last.1,
                last.1 as i64 - first.1 as i64
            );
        }
    }

    // 清理压测数据
    let _ = sqlx::query("DELETE FROM players WHERE company_name LIKE '压测车队%'")
        .execute(&pool)
        .await;
    let _ = sqlx::query("DELETE FROM districts WHERE name LIKE '压测片区-%'")
        .execute(&pool)
        .await;
}
