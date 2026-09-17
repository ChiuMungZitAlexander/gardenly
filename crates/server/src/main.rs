use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::Context;
use server::auth::AuthSettings;
use server::clock::{ShiftedClock, SystemClock};
use server::{AppState, Config, CorsOrigins, MIGRATOR, app, dev, live, phone};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // 本地开发读 .env；正式环境（Railway）直接用环境变量，没有 .env 也没关系
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let config = Config::from_env()?;
    let db = PgPoolOptions::new()
        .max_connections(10)
        .connect(&config.database_url)
        .await
        .context("connect to the database")?;
    MIGRATOR.run(&db).await.context("run database migrations")?;
    phone::warm_up();
    tracing::warn!("短信是模拟的：验证码只打印在这个终端里，不会真的发出去");
    // 开发时快进过的时间接着算，免得重启后时间倒回去
    let offset = dev::clock_offset(&db)
        .await
        .context("read the clock offset")?;
    let clock = Arc::new(ShiftedClock::new(Arc::new(SystemClock), offset));
    if config.dev_tools {
        tracing::warn!("开发工具开着：谁都能让服务端时间快进，正式环境不要开");
    }
    if config.cors_origins != CorsOrigins::None {
        tracing::info!(origins = ?config.cors_origins, "这些网址上的网页可以访问接口");
    }
    if offset > 0 {
        tracing::warn!(offset_ms = offset, "服务端时间比真实时间快（开发时快进过）");
    }
    let state = AppState {
        clock: clock.clone(),
        dev_clock: config.dev_tools.then_some(clock),
        auth: Arc::new(AuthSettings {
            per_day: config.sms_per_day,
            registration_open: config.registration_open,
            ..AuthSettings::default()
        }),
        client_ip: config.client_ip.clone(),
        cors: config.cors_origins.clone(),
        ..AppState::new(db.clone())
    };
    state
        .live
        .reload(&db)
        .await
        .context("load the game config")?;
    match state.live.get().config_version() {
        Some(v) => tracing::info!(config_version = v, "配置已读取"),
        None => tracing::warn!("库里还没有配置，玩家连不上；先运行 garden-admin import"),
    }
    live::spawn_listener(db, state.live.clone());

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", config.port))
        .await
        .with_context(|| format!("listen on port {}", config.port))?;
    tracing::info!(port = config.port, "server listening");
    axum::serve(
        listener,
        app(state).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    Ok(())
}

/// Ctrl+C（本地）或 SIGTERM（Railway 停机、重新部署）时优雅退出。
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutting down");
}
