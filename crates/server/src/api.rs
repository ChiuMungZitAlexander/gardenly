//! 登录前后用的 HTTP 接口。出错时统一返回 `{"code": "英文代码", "msg": "中文提示"}`，
//! 有的错误多带一个字段（比如 `retry_after_ms`、`tries_left`）。
//!
//! ```text
//! POST /api/sms/code  {"phone": "+852 9123 4567"}                 发验证码
//! POST /api/login     {"phone": "+852 9123 4567", "code": "123456"} 登录，没有账号就注册
//! GET  /api/me        Authorization: Bearer <token>                 我的账号
//! POST /api/logout    Authorization: Bearer <token>                 退出登录
//! GET  /api/config                                                  花、花瓶、全局数值、每级经验、地价
//! ```

use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRequest, FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use axum_client_ip::ClientIp;
use std::collections::BTreeMap;

use engine::{Flower, Rules, Vase};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::AppState;
use crate::auth::{self, Account, AuthError, CodeSent, LoggedIn};
use crate::phone::PhoneError;
use crate::sessions::Kick;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/sms/code", post(send_code))
        .route("/api/login", post(login))
        .route("/api/me", get(me))
        .route("/api/logout", post(logout))
        .route("/api/config", get(config))
}

#[derive(Serialize)]
struct ConfigView<'a> {
    /// 配置版本，导入一次加一
    version: i64,
    rules: &'a Rules,
    /// 第 n 项是从 n+1 级升到 n+2 级要多少经验
    level_xp: &'a [i64],
    /// 第几块地（从 1 数）要多少金币；开局送的地不在这里
    plot_costs: &'a BTreeMap<usize, i64>,
    /// 全部的花，包括还没上线和已经下架的，客户端按时间自己判断
    flowers: &'a [Flower],
    /// 全部的花瓶
    vases: &'a [Vase],
}

/// `GET /api/config`：整套配置。带 ETag，配置没变时客户端可以用缓存（304）
async fn config(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let snapshot = state.live.get();
    let Some(stored) = &snapshot.config else {
        let body = json!({ "code": "not_ready", "msg": "服务器还没准备好，请稍后再试" });
        return (StatusCode::SERVICE_UNAVAILABLE, Json(body)).into_response();
    };
    let etag = format!("\"{}\"", stored.version);
    let cached = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|t| t.trim() == etag));
    if cached {
        return (StatusCode::NOT_MODIFIED, [(header::ETAG, etag)]).into_response();
    }
    let c = &stored.config;
    let view = ConfigView {
        version: stored.version,
        rules: c.rules(),
        level_xp: c.level_xp(),
        plot_costs: c.plot_costs(),
        flowers: c.flowers(),
        vases: c.vases(),
    };
    ([(header::ETAG, etag)], Json(view)).into_response()
}

#[derive(Debug, Deserialize)]
struct SendCode {
    phone: String,
}

/// `POST /api/sms/code {"phone": "+852 9123 4567"}`：发登录验证码
async fn send_code(
    State(state): State<AppState>,
    ip: Result<ClientIp, axum_client_ip::Rejection>,
    Body(req): Body<SendCode>,
) -> Result<Json<CodeSent>, ApiError> {
    let ip = match ip {
        Ok(ClientIp(ip)) => Some(ip),
        Err(err) => {
            tracing::warn!("拿不到客户端 IP，这次不检查 IP 限额：{err:?}");
            None
        }
    };
    let sent = auth::send_code(
        &state.db,
        state.sms.as_ref(),
        &state.auth,
        state.clock.now(),
        &req.phone,
        ip,
    )
    .await?;
    Ok(Json(sent))
}

#[derive(Debug, Deserialize)]
struct Login {
    phone: String,
    code: String,
}

/// `POST /api/login {"phone": "+852 9123 4567", "code": "123456"}`
async fn login(
    State(state): State<AppState>,
    Body(req): Body<Login>,
) -> Result<Json<LoggedIn>, ApiError> {
    let logged_in = auth::login(
        &state.db,
        &state.auth,
        state.clock.now(),
        &req.phone,
        &req.code,
    )
    .await?;
    // 旧令牌已经失效，用它连着的游戏会话也踢掉
    state
        .sessions
        .kick(logged_in.account.id, Kick::LoggedInElsewhere);
    Ok(Json(logged_in))
}

/// `GET /api/me`：令牌对应的账号
async fn me(
    State(state): State<AppState>,
    Bearer(token): Bearer,
) -> Result<Json<Account>, ApiError> {
    Ok(Json(
        auth::authenticate(&state.db, state.clock.now(), &token).await?,
    ))
}

/// `POST /api/logout`：令牌作废
async fn logout(
    State(state): State<AppState>,
    Bearer(token): Bearer,
) -> Result<StatusCode, ApiError> {
    if let Some(account_id) = auth::logout(&state.db, &token).await? {
        state.sessions.kick(account_id, Kick::LoggedOut);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `Authorization: Bearer <token>` 里的令牌
pub struct Bearer(pub String);

impl<S: Send + Sync> FromRequestParts<S> for Bearer {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(|token| Self(token.trim().to_owned()))
            .ok_or(ApiError::Auth(AuthError::Unauthorized))
    }
}

/// JSON 请求体；格式不对时也按统一的错误格式返回
pub struct Body<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for Body<T> {
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        Json::<T>::from_request(req, state)
            .await
            .map(|Json(body)| Self(body))
            .map_err(ApiError::BadRequest)
    }
}

#[derive(Debug)]
pub enum ApiError {
    BadRequest(JsonRejection),
    Auth(AuthError),
}

impl From<AuthError> for ApiError {
    fn from(e: AuthError) -> Self {
        Self::Auth(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let e = match self {
            Self::BadRequest(rejection) => {
                let body = json!({ "code": "bad_request", "msg": "请求格式不对", "detail": rejection.body_text() });
                return (StatusCode::BAD_REQUEST, Json(body)).into_response();
            }
            Self::Auth(e) => e,
        };
        let status = match &e {
            AuthError::Phone(PhoneError::Invalid | PhoneError::NotMobile) => {
                StatusCode::BAD_REQUEST
            }
            AuthError::RegistrationClosed => StatusCode::FORBIDDEN,
            AuthError::TooSoon { .. } | AuthError::PhoneLimit | AuthError::IpLimit => {
                StatusCode::TOO_MANY_REQUESTS
            }
            AuthError::SmsUnavailable => StatusCode::SERVICE_UNAVAILABLE,
            AuthError::NoCode | AuthError::TooManyWrongCodes | AuthError::WrongCode { .. } => {
                StatusCode::BAD_REQUEST
            }
            AuthError::Unauthorized => StatusCode::UNAUTHORIZED,
            AuthError::Internal(err) => {
                tracing::error!("{err:#}");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        let mut body = json!({ "code": e.code(), "msg": e.to_string() });
        match e {
            AuthError::TooSoon { retry_after } => body["retry_after_ms"] = json!(retry_after),
            AuthError::WrongCode { tries_left } => body["tries_left"] = json!(tries_left),
            _ => {}
        }
        (status, Json(body)).into_response()
    }
}
