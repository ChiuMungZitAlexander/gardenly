//! 梦幻花园游戏服务端：HTTP + WebSocket，数据在 PostgreSQL。
//!
//! 现在有：读环境配置、连数据库、跑迁移、`GET /healthz`，
//! 花和全局数值在数据库里的读写（[`config_store`]，garden-admin 也用它），
//! 手机号加短信验证码登录（[`auth`]，接口在 [`api`]），
//! 正在用的配置和它的热更新（[`live`]），
//! 以及玩家连上来玩的 WebSocket 会话（[`ws`]，每个操作见 [`game`]，开发用的快进见 [`dev`]）。

pub mod api;
pub mod auth;
pub mod clock;
pub mod config_store;
pub mod dev;
pub mod game;
pub mod live;
pub mod phone;
pub mod player_store;
pub mod sessions;
pub mod sms;
pub mod ws;

use std::sync::Arc;

use anyhow::anyhow;
use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use axum_client_ip::ClientIpSource;
use serde::Serialize;
use sqlx::PgPool;

use crate::auth::AuthSettings;
use crate::clock::{Clock, ShiftedClock, SystemClock};
use crate::live::Live;
use crate::sessions::Sessions;
use crate::sms::{ConsoleSms, SmsSender};

/// 数据库迁移，文件在仓库根目录的 `migrations/`。
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

/// 从环境变量读的配置（本地开发可以写在 `.env` 里，说明见 `.env.example`）。
#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub port: u16,
    /// 客户端 IP 从哪里拿：本地直连用 `ConnectInfo`，在代理后面用代理写的请求头
    pub client_ip: ClientIpSource,
    /// 全站 24 小时内最多发几条短信
    pub sms_per_day: i64,
    /// 新号码能不能注册
    pub registration_open: bool,
    /// 开发工具（时间快进）；正式环境不要开
    pub dev_tools: bool,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let database_url = std::env::var("DATABASE_URL")
            .map_err(|_| anyhow!("DATABASE_URL is not set (see .env.example)"))?;
        let defaults = AuthSettings::default();
        Ok(Self {
            database_url,
            port: env_or("PORT", 8080)?,
            client_ip: env_or("CLIENT_IP_SOURCE", ClientIpSource::ConnectInfo)?,
            sms_per_day: env_or("SMS_PER_DAY", defaults.per_day)?,
            registration_open: env_or("REGISTRATION_OPEN", defaults.registration_open)?,
            dev_tools: env_or("DEV_TOOLS", false)?,
        })
    }
}

/// 读一个环境变量，没设就用默认值
fn env_or<T>(name: &str, default: T) -> anyhow::Result<T>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    match std::env::var(name) {
        Ok(v) => v
            .parse()
            .map_err(|e| anyhow!("{name}={v:?} is not valid: {e}")),
        Err(_) => Ok(default),
    }
}

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub clock: Arc<dyn Clock>,
    pub sms: Arc<dyn SmsSender>,
    pub auth: Arc<AuthSettings>,
    pub client_ip: ClientIpSource,
    /// 正在用的配置和最低客户端版本
    pub live: Live,
    /// 在线的连接，每个账号最多一个
    pub sessions: Sessions,
    /// 打开开发工具时是 `clock` 本身，用来快进；没打开时为 None
    pub dev_clock: Option<Arc<ShiftedClock>>,
}

impl AppState {
    /// 系统时钟、模拟短信、默认设置、直连拿 IP；配置是空的，要先 `live.reload`
    pub fn new(db: PgPool) -> Self {
        Self {
            live: Live::default(),
            sessions: Sessions::default(),
            db,
            clock: Arc::new(SystemClock),
            sms: Arc::new(ConsoleSms),
            auth: Arc::new(AuthSettings::default()),
            client_ip: ClientIpSource::ConnectInfo,
            dev_clock: None,
        }
    }
}

pub fn app(state: AppState) -> Router {
    let client_ip = state.client_ip.clone();
    Router::new()
        .route("/healthz", get(healthz))
        .route("/ws", get(ws::handler))
        .merge(api::routes())
        .layer(client_ip.into_extension())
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
