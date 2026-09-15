//! 接口测试用的工具：可以拨的时钟、记下短信的假短信服务，以及发请求的小函数。

// 每个测试文件只用到其中一部分
#![allow(dead_code, unused_imports)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum_client_ip::ClientIpSource;
use engine::Millis;
use http_body_util::BodyExt;
use serde_json::Value;
use server::auth::AuthSettings;
use server::clock::{Clock, ManualClock};
use server::config_store::{self, ImportOptions};
use server::live::Live;
use server::sms::{SendFuture, SmsSender};
use server::{AppState, app};
use sqlx::PgPool;
use tower::ServiceExt;

/// 2026-12-08 00:00 +08:00
pub const NOW: Millis = 1_796_616_000_000;
pub const SECOND: Millis = 1_000;
pub use server::auth::{DAY, HOUR, MINUTE};

/// 一个能收短信的香港手机号
pub const PHONE: &str = "+85291234567";
/// 默认的客户端 IP（文档专用的地址段）
pub const IP: &str = "203.0.113.1";

/// 第 `i` 个不同的香港手机号
pub fn phone(i: u32) -> String {
    format!("+8529123{i:04}")
}

/// 不真发，记下每条短信；`fail` 打开时模拟短信服务出错
#[derive(Default)]
pub struct TestSms {
    sent: Mutex<Vec<(String, String)>>,
    pub fail: AtomicBool,
}

impl TestSms {
    pub fn count(&self) -> usize {
        self.sent.lock().unwrap().len()
    }

    /// 最后一条发给 `phone` 的短信里的验证码
    pub fn last_code(&self, phone: &str) -> Option<String> {
        let sent = self.sent.lock().unwrap();
        let (_, text) = sent.iter().rev().find(|(to, _)| to == phone)?;
        let digits = text.split("验证码 ").nth(1)?;
        Some(digits.chars().take_while(char::is_ascii_digit).collect())
    }

    pub fn last_text(&self) -> Option<String> {
        self.sent
            .lock()
            .unwrap()
            .last()
            .map(|(_, text)| text.clone())
    }
}

impl SmsSender for TestSms {
    fn send<'a>(&'a self, phone: &'a str, text: &'a str) -> SendFuture<'a> {
        Box::pin(async move {
            if self.fail.load(Ordering::SeqCst) {
                anyhow::bail!("短信服务挂了");
            }
            self.sent
                .lock()
                .unwrap()
                .push((phone.to_owned(), text.to_owned()));
            Ok(())
        })
    }
}

/// 测试用的服务端：IP 从 `X-Real-IP` 拿，方便模拟不同的客户端
pub struct Server {
    pub db: PgPool,
    pub sms: Arc<TestSms>,
    pub clock: Arc<ManualClock>,
    pub live: Live,
    app: Router,
}

impl Server {
    pub fn new(db: PgPool) -> Self {
        Self::with(db, AuthSettings::default())
    }

    pub fn with(db: PgPool, settings: AuthSettings) -> Self {
        let sms = Arc::new(TestSms::default());
        let clock = Arc::new(ManualClock::new(NOW));
        let live = Live::default();
        let state = AppState {
            live: live.clone(),
            sms: sms.clone(),
            clock: clock.clone(),
            auth: Arc::new(settings),
            client_ip: ClientIpSource::XRealIp,
            ..AppState::new(db.clone())
        };
        Self {
            db,
            sms,
            clock,
            live,
            app: app(state),
        }
    }

    pub fn advance(&self, ms: Millis) {
        self.clock.advance(ms);
    }

    pub async fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        ip: &str,
        token: Option<&str>,
    ) -> (StatusCode, Value) {
        let mut req = Request::builder()
            .method(method)
            .uri(path)
            .header("x-real-ip", ip);
        if let Some(token) = token {
            req = req.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let req = match body {
            Some(body) => req
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| panic!("not json: {}", String::from_utf8_lossy(&bytes)))
        };
        (status, json)
    }

    /// 发一个不带请求体的请求，带上额外的请求头；返回状态码和响应头
    pub async fn request_with_headers(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
    ) -> (StatusCode, axum::http::HeaderMap) {
        let mut req = Request::builder()
            .method(method)
            .uri(path)
            .header("x-real-ip", IP);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let res = self
            .app
            .clone()
            .oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap();
        (res.status(), res.headers().clone())
    }

    /// 从默认 IP 发验证码
    pub async fn send_code(&self, phone: &str) -> (StatusCode, Value) {
        self.send_code_from(phone, IP).await
    }

    pub async fn send_code_from(&self, phone: &str, ip: &str) -> (StatusCode, Value) {
        let body = serde_json::json!({ "phone": phone });
        self.request("POST", "/api/sms/code", Some(body), ip, None)
            .await
    }

    pub async fn login(&self, phone: &str, code: &str) -> (StatusCode, Value) {
        let body = serde_json::json!({ "phone": phone, "code": code });
        self.request("POST", "/api/login", Some(body), IP, None)
            .await
    }

    /// 发码再用收到的码登录，返回整个登录结果
    pub async fn log_in(&self, phone: &str) -> Value {
        let (status, body) = self.send_code(phone).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let normalized = server::phone::normalize(phone).unwrap();
        let code = self.sms.last_code(&normalized).unwrap();
        let (status, body) = self.login(phone, &code).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    pub async fn me(&self, token: &str) -> (StatusCode, Value) {
        self.request("GET", "/api/me", None, IP, Some(token)).await
    }

    /// 导入仓库里真正的花和数值，并让服务端读到
    pub async fn import_content(&self) {
        let config = content::load_dir(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content"),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let options = ImportOptions {
            dry_run: false,
            allow_change: false,
        };
        config_store::import(&self.db, &config, options)
            .await
            .unwrap();
        self.live.reload(&self.db).await.unwrap();
    }

    /// 加一个测试账号，昵称是「测试」
    pub async fn add_test_account(&self, phone: &str, code: &str) {
        server::auth::set_test_account(&self.db, self.clock.now(), phone, code, Some("测试"))
            .await
            .unwrap();
    }
}

/// 断言是某个错误，返回整个错误体
#[track_caller]
pub fn assert_error(res: &(StatusCode, Value), status: StatusCode, code: &str) {
    assert_eq!(res.0, status, "{}", res.1);
    assert_eq!(res.1["code"], code, "{}", res.1);
    assert!(res.1["msg"].as_str().is_some_and(|m| !m.is_empty()));
}
