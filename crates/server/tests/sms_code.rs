//! 发登录验证码：`POST /api/sms/code`

mod common;

use std::sync::atomic::Ordering;

use axum::http::StatusCode;
use common::*;
use serde_json::json;
use server::auth::AuthSettings;
use sqlx::PgPool;

async fn count(db: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn sends_a_six_digit_code(db: PgPool) {
    let s = Server::new(db);
    let (status, body) = s.send_code(PHONE).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({ "resend_after_ms": 60_000, "expires_in_ms": 300_000 })
    );

    let code = s.sms.last_code(PHONE).unwrap();
    assert_eq!(code.len(), 6);
    assert_eq!(
        s.sms.last_text().unwrap(),
        format!("【梦幻花园】验证码 {code}，5 分钟内有效。不要告诉任何人。")
    );
    let stored: String = sqlx::query_scalar("SELECT code FROM sms_codes WHERE phone = $1")
        .bind(PHONE)
        .fetch_one(&s.db)
        .await
        .unwrap();
    assert_eq!(stored, code);
    let (phone, ip): (String, String) = sqlx::query_as("SELECT phone, host(ip) FROM sms_log")
        .fetch_one(&s.db)
        .await
        .unwrap();
    assert_eq!((phone.as_str(), ip.as_str()), (PHONE, IP));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn phone_numbers_are_normalized(db: PgPool) {
    let s = Server::new(db);
    assert_eq!(s.send_code("+852 9123-4567").await.0, StatusCode::OK);
    assert!(s.sms.last_code(PHONE).is_some());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn rejects_numbers_that_cannot_get_sms(db: PgPool) {
    let s = Server::new(db);
    assert_error(
        &s.send_code("91234567").await,
        StatusCode::BAD_REQUEST,
        "invalid_phone",
    );
    assert_error(
        &s.send_code("+852 2123 4567").await,
        StatusCode::BAD_REQUEST,
        "not_mobile",
    );
    assert_error(
        &s.send_code("+44 909 879 0879").await,
        StatusCode::BAD_REQUEST,
        "not_mobile",
    );
    assert_eq!(s.sms.count(), 0);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_new_code_needs_a_minute(db: PgPool) {
    let s = Server::new(db);
    s.send_code(PHONE).await;
    s.advance(20 * SECOND);
    let res = s.send_code(PHONE).await;
    assert_error(&res, StatusCode::TOO_MANY_REQUESTS, "code_too_soon");
    assert_eq!(res.1["retry_after_ms"], 40_000);
    assert_eq!(res.1["msg"], "验证码发得太频繁了，请 40 秒后再试");

    s.advance(40 * SECOND);
    assert_eq!(s.send_code(PHONE).await.0, StatusCode::OK);
    assert_eq!(s.sms.count(), 2);
    // 新码替换旧码
    let stored: String = sqlx::query_scalar("SELECT code FROM sms_codes WHERE phone = $1")
        .bind(PHONE)
        .fetch_one(&s.db)
        .await
        .unwrap();
    assert_eq!(Some(stored), s.sms.last_code(PHONE));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn each_number_gets_10_codes_a_day(db: PgPool) {
    let s = Server::new(db);
    for _ in 0..10 {
        assert_eq!(s.send_code(PHONE).await.0, StatusCode::OK);
        s.advance(MINUTE);
    }
    assert_error(
        &s.send_code(PHONE).await,
        StatusCode::TOO_MANY_REQUESTS,
        "phone_limit",
    );
    // 别的号码不受影响
    assert_eq!(s.send_code(&phone(1)).await.0, StatusCode::OK);
    // 第一条发出 24 小时后，又能发一条
    s.advance(DAY - 10 * MINUTE + SECOND);
    assert_eq!(s.send_code(PHONE).await.0, StatusCode::OK);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn each_ip_gets_20_codes_an_hour(db: PgPool) {
    let s = Server::new(db);
    for i in 0..20 {
        assert_eq!(s.send_code(&phone(i)).await.0, StatusCode::OK);
    }
    assert_error(
        &s.send_code(&phone(20)).await,
        StatusCode::TOO_MANY_REQUESTS,
        "ip_limit",
    );
    assert_eq!(
        s.send_code_from(&phone(20), "198.51.100.7").await.0,
        StatusCode::OK
    );
    s.advance(HOUR + SECOND);
    assert_eq!(s.send_code(&phone(21)).await.0, StatusCode::OK);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn the_whole_site_has_a_daily_limit(db: PgPool) {
    let s = Server::with(
        db,
        AuthSettings {
            per_day: 3,
            ..AuthSettings::default()
        },
    );
    for i in 0..3 {
        let ip = format!("198.51.100.{i}");
        assert_eq!(s.send_code_from(&phone(i), &ip).await.0, StatusCode::OK);
    }
    assert_error(
        &s.send_code_from(&phone(3), "198.51.100.3").await,
        StatusCode::SERVICE_UNAVAILABLE,
        "sms_unavailable",
    );
    assert_eq!(s.sms.count(), 3);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn closed_registration_only_lets_existing_accounts_in(db: PgPool) {
    let s = Server::with(
        db,
        AuthSettings {
            registration_open: false,
            ..AuthSettings::default()
        },
    );
    assert_error(
        &s.send_code(PHONE).await,
        StatusCode::FORBIDDEN,
        "registration_closed",
    );
    sqlx::query("INSERT INTO accounts (phone, nickname) VALUES ($1, '老玩家')")
        .bind(PHONE)
        .execute(&s.db)
        .await
        .unwrap();
    assert_eq!(s.send_code(PHONE).await.0, StatusCode::OK);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn test_accounts_get_no_sms_and_no_limits(db: PgPool) {
    let s = Server::new(db);
    // 虚构号码也可以当测试账号
    s.add_test_account("+15550100100", "246810").await;
    for i in 0..15 {
        if i > 0 {
            s.advance(MINUTE);
        }
        assert_eq!(s.send_code("+1 555 010 0100").await.0, StatusCode::OK);
    }
    assert_eq!(s.sms.count(), 0);
    assert_eq!(count(&s.db, "SELECT count(*) FROM sms_log").await, 0);
    let stored: String = sqlx::query_scalar("SELECT code FROM sms_codes")
        .fetch_one(&s.db)
        .await
        .unwrap();
    assert_eq!(stored, "246810");
    // 重发间隔照样有
    assert_error(
        &s.send_code("+15550100100").await,
        StatusCode::TOO_MANY_REQUESTS,
        "code_too_soon",
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_failed_sms_can_be_retried_at_once(db: PgPool) {
    let s = Server::new(db);
    s.sms.fail.store(true, Ordering::SeqCst);
    assert_error(
        &s.send_code(PHONE).await,
        StatusCode::SERVICE_UNAVAILABLE,
        "sms_unavailable",
    );
    assert_eq!(count(&s.db, "SELECT count(*) FROM sms_codes").await, 0);

    s.sms.fail.store(false, Ordering::SeqCst);
    assert_eq!(s.send_code(PHONE).await.0, StatusCode::OK);
    // 失败的那条也算进限额
    assert_eq!(count(&s.db, "SELECT count(*) FROM sms_log").await, 2);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn two_requests_at_once_send_one_code(db: PgPool) {
    let s = Server::new(db);
    let (a, b) = tokio::join!(s.send_code(PHONE), s.send_code(PHONE));
    let mut statuses = [a.0, b.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::TOO_MANY_REQUESTS]);
    assert_eq!(s.sms.count(), 1);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_malformed_request_gets_a_json_error(db: PgPool) {
    let s = Server::new(db);
    let res = s
        .request(
            "POST",
            "/api/sms/code",
            Some(json!({ "tel": PHONE })),
            IP,
            None,
        )
        .await;
    assert_error(&res, StatusCode::BAD_REQUEST, "bad_request");
}
