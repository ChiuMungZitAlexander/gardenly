//! 网页版客户端的跨域访问：只有写进 `CORS_ORIGINS` 的网址能访问 `/api`。

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use server::{AppState, CorsOrigins, app};
use sqlx::PgPool;
use tower::ServiceExt;

const EDITOR: &str = "http://localhost:7456";

/// 浏览器在真正发请求之前先问的那一下（预检）
async fn preflight(cors: CorsOrigins, origin: &str, path: &str) -> (StatusCode, HeaderMap) {
    let state = AppState {
        cors,
        ..AppState::new(lazy_db())
    };
    let req = Request::builder()
        .method("OPTIONS")
        .uri(path)
        .header("origin", origin)
        .header("access-control-request-method", "POST")
        .header("access-control-request-headers", "content-type")
        .body(Body::empty())
        .unwrap();
    let res = app(state).oneshot(req).await.unwrap();
    (res.status(), res.headers().clone())
}

/// 预检用不到数据库：给一个不会真去连的
fn lazy_db() -> PgPool {
    sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://nobody@localhost:1/none")
        .unwrap()
}

fn allow_origin(headers: &HeaderMap) -> Option<&str> {
    headers
        .get("access-control-allow-origin")
        .map(|v| v.to_str().unwrap())
}

#[tokio::test]
async fn nobody_is_allowed_by_default() {
    let (_, headers) = preflight(CorsOrigins::None, EDITOR, "/api/login").await;
    assert_eq!(allow_origin(&headers), None);
}

#[tokio::test]
async fn a_listed_origin_may_call_the_api() {
    let cors: CorsOrigins = "http://localhost:7456, https://play.example.com"
        .parse()
        .unwrap();
    for origin in [EDITOR, "https://play.example.com"] {
        let (status, headers) = preflight(cors.clone(), origin, "/api/login").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(allow_origin(&headers), Some(origin));
        let methods = headers["access-control-allow-methods"].to_str().unwrap();
        assert!(methods.contains("POST"), "{methods}");
        let allowed = headers["access-control-allow-headers"].to_str().unwrap();
        assert!(allowed.contains("content-type"), "{allowed}");
        assert!(allowed.contains("authorization"), "{allowed}");
    }
}

#[tokio::test]
async fn an_unlisted_origin_is_not_allowed() {
    let cors: CorsOrigins = EDITOR.parse().unwrap();
    let (_, headers) = preflight(cors, "https://evil.example.com", "/api/sms/code").await;
    assert_eq!(allow_origin(&headers), None);
}

#[tokio::test]
async fn a_star_allows_every_origin() {
    let cors: CorsOrigins = "*".parse().unwrap();
    let (_, headers) = preflight(cors, "https://anything.example.com", "/api/login").await;
    assert_eq!(allow_origin(&headers), Some("*"));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn real_responses_carry_the_header_too(db: PgPool) {
    let state = AppState {
        cors: EDITOR.parse().unwrap(),
        ..AppState::new(db)
    };
    let req = Request::get("/api/config")
        .header("origin", EDITOR)
        .body(Body::empty())
        .unwrap();
    let res = app(state).oneshot(req).await.unwrap();
    // 还没导入配置，所以是 503，但浏览器要能读到这个回复
    assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(allow_origin(res.headers()), Some(EDITOR));
    assert_eq!(
        res.headers()["access-control-expose-headers"]
            .to_str()
            .unwrap()
            .to_ascii_lowercase(),
        "etag"
    );
}

#[test]
fn origins_are_parsed_from_the_environment_value() {
    assert_eq!("".parse::<CorsOrigins>(), Ok(CorsOrigins::None));
    assert_eq!("  ".parse::<CorsOrigins>(), Ok(CorsOrigins::None));
    assert_eq!("*".parse::<CorsOrigins>(), Ok(CorsOrigins::Any));
    assert!(matches!(
        "http://localhost:7456".parse::<CorsOrigins>(),
        Ok(CorsOrigins::List(list)) if list.len() == 1
    ));
    // 多了斜杠或路径，浏览器发来的 Origin 永远对不上，直接报错比悄悄不生效好
    assert!("http://localhost:7456/".parse::<CorsOrigins>().is_err());
    assert!("localhost:7456".parse::<CorsOrigins>().is_err());
    assert!("https://a.example.com/play".parse::<CorsOrigins>().is_err());
}
