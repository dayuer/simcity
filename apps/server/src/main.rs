//! 守护进程入口：读配置、开日志和指标、连库迁移、监听，收到 SIGTERM 后优雅退出。

use server::app::{self, AppState};
use server::base::config::Config;
use server::base::metrics;
use server::games::daijia::gameplay;
use server::{base, migrations};
use std::process::ExitCode;
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    // 配置错误在日志初始化之前输出到 stderr，并以退出码 2 结束。
    let config = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };

    // 游戏配置必须在第一次用 sim 之前装好；装不上就直接退出，不静默回落。
    let gameplay = match gameplay::init(config.game_config_dir.as_deref()) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("玩法配置错误：{e}");
            return ExitCode::from(2);
        }
    };

    tracing_subscriber::fmt()
        .json()
        .with_env_filter(
            EnvFilter::try_new(&config.rust_log).unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    tracing::info!(source = %gameplay.0, hash = %gameplay.1, "玩法配置已加载");

    match run(config).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!(error = %e, "启动或运行失败");
            ExitCode::FAILURE
        }
    }
}

async fn run(config: Config) -> Result<(), Box<dyn std::error::Error>> {
    metrics::install(config.metrics_listen)?;
    tracing::info!(addr = %config.metrics_listen, "指标监听");

    let pool = base::db::connect(&config.database_url).await?;
    migrations::migrator().run(&pool).await?;

    let listen = config.listen;
    let gm_listen = config.gm_listen;
    let state = AppState::new(pool.clone(), config);
    state.ops.reload(&pool).await?;
    // 周期任务（过期结算、榜单推送、赛季推进、剪枝）由剧本启动。
    server::games::daijia::jobs::spawn(state.clone());
    let listener = TcpListener::bind(listen).await?;
    tracing::info!(addr = %listen, "开始监听");

    let gm_listener = match gm_listen {
        Some(addr) => {
            let l = TcpListener::bind(addr).await?;
            tracing::info!(addr = %addr, "GM 监听");
            Some(l)
        }
        None => None,
    };

    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        shutdown_signal().await;
        let _ = shutdown_tx.send(true);
    });

    let wait_shutdown = |mut rx: tokio::sync::watch::Receiver<bool>| async move {
        let _ = rx.wait_for(|v| *v).await;
    };

    let main_fut = axum::serve(listener, app::router(state.clone()))
        .with_graceful_shutdown(wait_shutdown(shutdown_rx.clone()));

    if let Some(gm_listener) = gm_listener {
        let gm_router = base::gm::router_with(
            state.clone(),
            server::games::daijia::gm::routes(),
        );
        let gm_fut = axum::serve(gm_listener, gm_router)
            .with_graceful_shutdown(wait_shutdown(shutdown_rx));
        tokio::try_join!(main_fut, gm_fut)?;
    } else {
        main_fut.await?;
    }

    pool.close().await;
    tracing::info!("已优雅退出");
    Ok(())
}

async fn shutdown_signal() {
    use tokio::signal::unix::{signal, SignalKind};
    let mut term = signal(SignalKind::terminate()).expect("注册 SIGTERM 失败");
    tokio::select! {
        _ = term.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
    tracing::info!("收到停止信号，停止接受新连接");
}
