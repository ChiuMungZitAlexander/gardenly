//! 登录前后用的 HTTP 接口。出错时统一返回 `{"code": "英文代码", "msg": "中文提示"}`，
//! 有的错误多带一个字段（比如 `retry_after_ms`）。

use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRequest, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use axum_client_ip::ClientIp;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;

use crate::AppState;
use crate::auth::{self, AuthError, CodeSent};
use crate::phone::PhoneError;

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/sms/code", post(send_code))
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
            AuthError::Internal(err) => {
                tracing::error!("{err:#}");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        let mut body = json!({ "code": e.code(), "msg": e.to_string() });
        if let AuthError::TooSoon { retry_after } = e {
            body["retry_after_ms"] = json!(retry_after);
        }
        (status, Json(body)).into_response()
    }
}
