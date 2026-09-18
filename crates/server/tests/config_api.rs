//! 配置下载 `GET /api/config`，以及导入新配置、改最低客户端版本后服务端自动重新读。

mod common;

use std::time::Duration;

use axum::http::StatusCode;
use common::*;
use server::config_store::{self, ImportOptions};
use server::live::{self, ClientVersion};
use sqlx::PgPool;

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn config_is_unavailable_before_the_first_import(db: PgPool) {
    let s = Server::new(db);
    assert_error(
        &s.request("GET", "/api/config", None, IP, None).await,
        StatusCode::SERVICE_UNAVAILABLE,
        "not_ready",
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn config_lists_everything_the_client_needs(db: PgPool) {
    let s = Server::new(db);
    s.import_content().await;
    let (status, body) = s.request("GET", "/api/config", None, IP, None).await;
    assert_eq!(status, StatusCode::OK);
    let config = s.live.get().config.clone().unwrap();
    assert_eq!(body["version"], 1);
    assert_eq!(
        body["flowers"].as_array().unwrap().len(),
        config.config.flowers().len()
    );
    let daisy = &body["flowers"][0];
    assert_eq!(daisy["id"], "daisy_white");
    assert_eq!(daisy["grade"], "ding");
    assert!(daisy["value"].as_i64().unwrap() > 0);
    let vases = body["vases"].as_array().unwrap();
    assert_eq!(vases.len(), config.config.vases().len());
    assert_eq!(vases[0]["id"], "clay");
    assert_eq!(vases[0]["slots"][0][0], "daisy_white");
    assert_eq!(
        body["rules"]["market_slot_costs"].as_array().unwrap().len(),
        4
    );
    assert_eq!(body["rules"]["water_max"], config.config.rules().water_max);
    assert_eq!(
        body["level_xp"].as_array().unwrap().len(),
        config.config.level_xp().len()
    );
    assert_eq!(body["plot_costs"]["5"], config.config.plot_cost(5).unwrap());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_unchanged_config_is_not_sent_again(db: PgPool) {
    let s = Server::new(db);
    s.import_content().await;
    let res = s
        .request_with_headers("GET", "/api/config", &[("if-none-match", "\"1\"")])
        .await;
    assert_eq!(res.0, StatusCode::NOT_MODIFIED);
    assert_eq!(res.1.get("etag").unwrap(), "\"1\"");
    let res = s
        .request_with_headers("GET", "/api/config", &[("if-none-match", "\"0\"")])
        .await;
    assert_eq!(res.0, StatusCode::OK);
}

/// 等 live 里的快照满足条件，最多等 5 秒
async fn wait_for(live: &live::Live, done: impl Fn(&live::Snapshot) -> bool) {
    let mut rx = live.subscribe();
    tokio::time::timeout(Duration::from_secs(5), rx.wait_for(|s| done(s)))
        .await
        .expect("timed out")
        .unwrap();
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn the_server_picks_up_imports_and_version_changes(db: PgPool) {
    let s = Server::new(db.clone());
    let listener = live::spawn_listener(db.clone(), s.live.clone());

    // 只靠导入发出的通知，服务端就换上新配置
    let config =
        content::load_dir(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content"))
            .unwrap();
    let options = ImportOptions {
        dry_run: false,
        allow_change: false,
    };
    config_store::import(&db, &config, options).await.unwrap();
    wait_for(&s.live, |snap| snap.config_version() == Some(1)).await;

    let old = live::set_min_client_version(&db, ClientVersion(1, 2, 0))
        .await
        .unwrap();
    assert_eq!(old, ClientVersion(0, 0, 0));
    wait_for(&s.live, |snap| {
        snap.min_client_version == ClientVersion(1, 2, 0)
    })
    .await;
    listener.abort();
}
