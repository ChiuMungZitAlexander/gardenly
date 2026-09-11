//! 梦幻花园游戏服务端：HTTP + WebSocket，数据在 PostgreSQL。
//!
//! 现在有：读环境配置、连数据库、跑迁移、`GET /healthz`，
//! 以及花和全局数值在数据库里的读写（[`config_store`]，garden-admin 也用它）。

pub mod config_store;
pub mod phone;

use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use serde::Serialize;
use sqlx::PgPool;

/// 数据库迁移，文件在仓库根目录的 `migrations/`。
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

/// 从环境变量读的配置（本地开发可以写在 `.env` 里）。
#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub port: u16,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let database_url = std::env::var("DATABASE_URL")
            .map_err(|_| anyhow::anyhow!("DATABASE_URL is not set (see .env.example)"))?;
        let port = match std::env::var("PORT") {
            Ok(p) => p
                .parse()
                .map_err(|_| anyhow::anyhow!("PORT must be a number, got {p:?}"))?,
            Err(_) => 8080,
        };
        Ok(Self { database_url, port })
    }
}

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
}

pub fn app(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .with_state(state)
}

#[derive(Debug, Serialize)]
struct Health {
    ok: bool,
    config_version: i64,
    min_client_version: String,
}

/// 服务和数据库都正常时返回 200，以及当前的配置版本和最低客户端版本。
async fn healthz(State(state): State<AppState>) -> Result<Json<Health>, StatusCode> {
    let (config_version, min_client_version): (i64, String) =
        sqlx::query_as("SELECT config_version, min_client_version FROM server_meta")
            .fetch_one(&state.db)
            .await
            .map_err(|err| {
                tracing::warn!(%err, "healthz: database query failed");
                StatusCode::SERVICE_UNAVAILABLE
            })?;
    Ok(Json(Health {
        ok: true,
        config_version,
        min_client_version,
    }))
}
