//! `ops-hub` 命令行与服务入口。

use std::io::{self, BufRead, IsTerminal};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, Subcommand};
use qrcode::render::unicode;
use qrcode::QrCode;
use tracing_subscriber::EnvFilter;

use ops_hub::{app, artifacts, auth, config, db, games, sync};

#[derive(Parser)]
#[command(name = "ops-hub", version, about = "模拟城市运营中台服务端")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// 启动 HTTP 服务（默认）
    Serve,
    /// 管理员账号管理
    Admin {
        #[command(subcommand)]
        cmd: AdminCommand,
    },
    /// 归档管理
    Artifacts {
        #[command(subcommand)]
        cmd: ArtifactsCommand,
    },
}

#[derive(Subcommand)]
enum AdminCommand {
    /// 创建唯一管理员账号并打印 TOTP 绑定二维码
    Create {
        /// 管理员用户名
        #[arg(long)]
        username: String,
        /// 可选：将 TOTP 二维码另存为 PNG 文件
        #[arg(long)]
        qr_out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum ArtifactsCommand {
    /// 立即扫描 incoming 目录并登记已完成上传的归档
    Rescan {
        /// 可选：覆盖归档根目录（默认读取 ARTIFACTS_DIR 或 /data/artifacts）
        #[arg(long)]
        dir: Option<PathBuf>,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command.unwrap_or(Command::Serve) {
        Command::Serve => run_serve().await,
        Command::Admin { cmd } => match cmd {
            AdminCommand::Create { username, qr_out } => run_admin_create(&username, qr_out).await,
        },
        Command::Artifacts { cmd } => match cmd {
            ArtifactsCommand::Rescan { dir } => run_artifacts_rescan(dir).await,
        },
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("错误：{msg}");
            ExitCode::FAILURE
        }
    }
}

async fn run_serve() -> Result<(), String> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(filter)
        .init();

    let cfg = config::Config::from_env().map_err(|e| e.to_string())?;
    let pool = db::connect(&cfg.database_url)
        .await
        .map_err(|e| format!("连接数据库失败: {e}"))?;
    db::migrate(&pool)
        .await
        .map_err(|e| format!("执行数据库迁移失败: {e}"))?;
    games::sync_games(&pool, &cfg.games)
        .await
        .map_err(|e| format!("同步游戏注册表失败: {e}"))?;

    let addr = cfg.listen;
    let state = app::AppState::new(pool, cfg);

    // 每分钟扫描一次 incoming 归档目录（启动后立即扫一次）
    let scan_pool = state.pool.clone();
    let scan_dir = state.artifacts_dir.clone();
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(60));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            match artifacts::scan_incoming(&scan_pool, &scan_dir).await {
                Ok(rep) => {
                    if rep.registered > 0 || rep.failed > 0 || rep.duplicates > 0 {
                        tracing::info!(
                            registered = rep.registered,
                            duplicates = rep.duplicates,
                            failed = rep.failed,
                            skipped_not_ready = rep.skipped_not_ready,
                            "incoming 归档扫描完成"
                        );
                    }
                }
                Err(err) => {
                    tracing::error!(error = %err, "incoming 归档扫描失败");
                }
            }
        }
    });

    // 每分钟同步一次哈希不一致夜晚并自动建 locate 任务
    let sync_pool = state.pool.clone();
    let sync_gm = state.gm.clone();
    let sync_cache = state.manifest_cache.clone();
    let sync_games = state.config.games.clone();
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(60));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            sync::sync_all_games(&sync_pool, &sync_gm, &sync_cache, &sync_games).await;
        }
    });

    // 每 30 秒拉取一次 Prometheus 告警并记录开始与恢复时间
    let alert_pool = state.pool.clone();
    let alert_monitor = state.alerts.clone();
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(30));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            match alert_monitor.poll_once(&alert_pool).await {
                Ok(stats) => {
                    if stats.resolved > 0 || stats.pruned > 0 {
                        tracing::info!(
                            firing = stats.firing,
                            resolved = stats.resolved,
                            pruned = stats.pruned,
                            "Prometheus 告警轮询完成"
                        );
                    }
                }
                Err(err) => {
                    tracing::warn!(error = %err, "拉取 Prometheus 告警失败");
                }
            }
        }
    });

    let router = app::build_router(state);

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("绑定监听地址 {addr} 失败: {e}"))?;
    tracing::info!(%addr, "ops-hub 服务已启动");

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .map_err(|e| format!("HTTP 服务异常退出: {e}"))?;

    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}

fn read_password_twice() -> Result<String, String> {
    let stdin = io::stdin();
    if stdin.is_terminal() {
        let p1 = rpassword::prompt_password("请输入管理员密码：")
            .map_err(|e| format!("读取密码失败: {e}"))?;
        let p2 = rpassword::prompt_password("请再次输入管理员密码：")
            .map_err(|e| format!("读取确认密码失败: {e}"))?;
        if p1.is_empty() {
            return Err("密码不能为空".into());
        }
        if p1 != p2 {
            return Err("两次输入的密码不一致".into());
        }
        Ok(p1)
    } else {
        let mut lines = stdin.lock().lines();
        let p1 = lines
            .next()
            .transpose()
            .map_err(|e| format!("读取密码失败: {e}"))?
            .unwrap_or_default();
        let p2 = lines
            .next()
            .transpose()
            .map_err(|e| format!("读取确认密码失败: {e}"))?
            .unwrap_or_default();
        if p1.is_empty() {
            return Err("密码不能为空".into());
        }
        if p1 != p2 {
            return Err("两次输入的密码不一致".into());
        }
        Ok(p1)
    }
}

async fn run_admin_create(username: &str, qr_out: Option<PathBuf>) -> Result<(), String> {
    let database_url = config::database_url_from_env().map_err(|e| e.to_string())?;
    let pool = db::connect(&database_url)
        .await
        .map_err(|e| format!("连接数据库失败: {e}"))?;
    db::migrate(&pool)
        .await
        .map_err(|e| format!("执行数据库迁移失败: {e}"))?;

    if auth::admin_exists(&pool)
        .await
        .map_err(|e| format!("检查已有管理员失败: {e}"))?
    {
        return Err("已存在管理员账号（第一期只允许一个管理员）".into());
    }

    let password = read_password_twice()?;
    let created = auth::create_admin(&pool, username, &password)
        .await
        .map_err(|e| e.to_string())?;

    println!("管理员账号已创建：{}", created.username);
    println!("TOTP 密钥（Base32）：{}", created.totp_secret_base32);
    println!("otpauth URI：{}", created.otpauth_uri);

    if let Ok(code) = QrCode::new(created.otpauth_uri.as_bytes()) {
        let ascii = code
            .render::<unicode::Dense1x2>()
            .dark_color(unicode::Dense1x2::Light)
            .light_color(unicode::Dense1x2::Dark)
            .build();
        println!("\n请使用验证器 App 扫描下方二维码：\n{ascii}");
    }

    if let Some(path) = qr_out {
        std::fs::write(&path, &created.qr_png)
            .map_err(|e| format!("写入二维码 PNG 文件 {} 失败: {e}", path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        println!("二维码 PNG 已保存到：{}", path.display());
    }

    Ok(())
}

async fn run_artifacts_rescan(dir: Option<PathBuf>) -> Result<(), String> {
    let database_url = config::database_url_from_env().map_err(|e| e.to_string())?;
    let pool = db::connect(&database_url)
        .await
        .map_err(|e| format!("连接数据库失败: {e}"))?;
    db::migrate(&pool)
        .await
        .map_err(|e| format!("执行数据库迁移失败: {e}"))?;

    let artifacts_root = dir.unwrap_or_else(config::artifacts_dir_from_env);
    let rep = artifacts::scan_incoming(&pool, &artifacts_root).await?;
    println!(
        "归档扫描完成（{}）：新登记 {} 个，重复跳过 {} 个，失败标记 {} 个，未就绪跳过 {} 个",
        artifacts_root.display(),
        rep.registered,
        rep.duplicates,
        rep.failed,
        rep.skipped_not_ready
    );
    Ok(())
}
