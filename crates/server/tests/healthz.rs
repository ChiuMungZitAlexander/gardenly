use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use server::{AppState, app};
use sqlx::PgPool;
use tower::ServiceExt;

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn healthz_reports_versions(db: PgPool) {
    let res = app(AppState::new(db))
        .oneshot(Request::get("/healthz").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        json,
        serde_json::json!({ "ok": true, "config_version": 0, "min_client_version": "0.0.0" })
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn healthz_is_unavailable_without_database(db: PgPool) {
    db.close().await;
    let res = app(AppState::new(db))
        .oneshot(Request::get("/healthz").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
}
