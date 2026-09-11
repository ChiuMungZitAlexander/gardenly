//! 用验证码登录：`POST /api/login`、`GET /api/me`、`POST /api/logout`

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;
use sqlx::PgPool;

fn token(login: &serde_json::Value) -> String {
    login["token"].as_str().unwrap().to_owned()
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn the_first_login_creates_an_account(db: PgPool) {
    let s = Server::new(db);
    let login = s.log_in(PHONE).await;
    assert_eq!(login["new_account"], true);
    assert_eq!(login["expires_at"], NOW + 30 * DAY);
    assert_eq!(token(&login).len(), 43);
    let account = &login["account"];
    assert_eq!(account["phone"], PHONE);
    assert_eq!(account["avatar"], json!(null));
    let nickname = account["nickname"].as_str().unwrap();
    assert!(nickname.starts_with("花友"), "{nickname}");

    let (status, me) = s.me(&token(&login)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(&me, account);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn logging_in_again_kicks_out_the_old_login(db: PgPool) {
    let s = Server::new(db);
    let first = s.log_in(PHONE).await;
    s.advance(MINUTE);
    let second = s.log_in("+852 9123 4567").await;
    assert_eq!(second["new_account"], false);
    assert_eq!(second["account"], first["account"]);

    assert_error(
        &s.me(&token(&first)).await,
        StatusCode::UNAUTHORIZED,
        "unauthorized",
    );
    assert_eq!(s.me(&token(&second)).await.0, StatusCode::OK);
    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
        .fetch_one(&s.db)
        .await
        .unwrap();
    assert_eq!(sessions, 1);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_code_works_once(db: PgPool) {
    let s = Server::new(db);
    s.send_code(PHONE).await;
    let code = s.sms.last_code(PHONE).unwrap();
    assert_eq!(s.login(PHONE, &code).await.0, StatusCode::OK);
    assert_error(
        &s.login(PHONE, &code).await,
        StatusCode::BAD_REQUEST,
        "code_expired",
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn logging_in_needs_a_code_first(db: PgPool) {
    let s = Server::new(db);
    assert_error(
        &s.login(PHONE, "123456").await,
        StatusCode::BAD_REQUEST,
        "code_expired",
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn five_wrong_codes_use_up_the_code(db: PgPool) {
    let s = Server::new(db);
    s.send_code(PHONE).await;
    let code = s.sms.last_code(PHONE).unwrap();
    let wrong = if code == "000000" { "111111" } else { "000000" };

    for tries_left in (1..=4).rev() {
        let res = s.login(PHONE, wrong).await;
        assert_error(&res, StatusCode::BAD_REQUEST, "wrong_code");
        assert_eq!(res.1["tries_left"], tries_left);
        assert_eq!(
            res.1["msg"],
            format!("验证码不对，还能再试 {tries_left} 次")
        );
    }
    let last = s.login(PHONE, wrong).await;
    assert_error(&last, StatusCode::BAD_REQUEST, "too_many_wrong_codes");
    // 用完了，对的码也不行
    assert_error(
        &s.login(PHONE, &code).await,
        StatusCode::BAD_REQUEST,
        "too_many_wrong_codes",
    );
    // 重新获取就好了
    s.advance(MINUTE);
    s.log_in(PHONE).await;
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn codes_last_5_minutes(db: PgPool) {
    let s = Server::new(db);
    s.send_code(PHONE).await;
    s.send_code(&phone(1)).await;
    s.advance(5 * MINUTE - SECOND);
    let code = s.sms.last_code(PHONE).unwrap();
    assert_eq!(s.login(PHONE, &code).await.0, StatusCode::OK);

    s.advance(SECOND);
    let code = s.sms.last_code(&phone(1)).unwrap();
    assert_error(
        &s.login(&phone(1), &code).await,
        StatusCode::BAD_REQUEST,
        "code_expired",
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_new_code_replaces_the_old_one(db: PgPool) {
    let s = Server::new(db);
    s.send_code(PHONE).await;
    let old = s.sms.last_code(PHONE).unwrap();
    s.advance(MINUTE);
    s.send_code(PHONE).await;
    let new = s.sms.last_code(PHONE).unwrap();
    if old != new {
        assert_error(
            &s.login(PHONE, &old).await,
            StatusCode::BAD_REQUEST,
            "wrong_code",
        );
    }
    assert_eq!(s.login(PHONE, &new).await.0, StatusCode::OK);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn test_accounts_log_in_with_their_fixed_code(db: PgPool) {
    let s = Server::new(db);
    s.add_test_account("+15550100100", "246810").await;
    s.send_code("+15550100100").await;
    let (status, login) = s.login("+1 555 010 0100", "246810").await;
    assert_eq!(status, StatusCode::OK, "{login}");
    assert_eq!(login["new_account"], false);
    assert_eq!(login["account"]["nickname"], "测试");
    assert_eq!(s.sms.count(), 0);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn making_a_test_account_voids_codes_already_sent(db: PgPool) {
    let s = Server::new(db);
    let first = s.log_in(PHONE).await;
    s.advance(MINUTE);
    s.send_code(PHONE).await;
    let sent = s.sms.last_code(PHONE).unwrap();

    s.add_test_account(PHONE, "246810").await;
    if sent != "246810" {
        assert_error(
            &s.login(PHONE, &sent).await,
            StatusCode::BAD_REQUEST,
            "code_expired",
        );
    }
    s.advance(MINUTE);
    s.send_code(PHONE).await;
    let (status, login) = s.login(PHONE, "246810").await;
    assert_eq!(status, StatusCode::OK, "{login}");
    assert_eq!(login["account"]["id"], first["account"]["id"]);
    assert_eq!(login["account"]["nickname"], "测试");
    assert_eq!(s.sms.count(), 2);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn tokens_last_30_days(db: PgPool) {
    let s = Server::new(db);
    let login = s.log_in(PHONE).await;
    s.advance(30 * DAY - SECOND);
    assert_eq!(s.me(&token(&login)).await.0, StatusCode::OK);
    s.advance(SECOND);
    assert_error(
        &s.me(&token(&login)).await,
        StatusCode::UNAUTHORIZED,
        "unauthorized",
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn logging_out_ends_the_token(db: PgPool) {
    let s = Server::new(db);
    let token = token(&s.log_in(PHONE).await);
    let logout = |token: String| {
        let s = &s;
        async move {
            s.request("POST", "/api/logout", None, IP, Some(&token))
                .await
        }
    };
    assert_eq!(logout(token.clone()).await.0, StatusCode::NO_CONTENT);
    assert_error(
        &s.me(&token).await,
        StatusCode::UNAUTHORIZED,
        "unauthorized",
    );
    assert_eq!(logout(token).await.0, StatusCode::NO_CONTENT);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn me_needs_a_valid_bearer_token(db: PgPool) {
    let s = Server::new(db);
    assert_error(
        &s.request("GET", "/api/me", None, IP, None).await,
        StatusCode::UNAUTHORIZED,
        "unauthorized",
    );
    assert_error(
        &s.me("not-a-token").await,
        StatusCode::UNAUTHORIZED,
        "unauthorized",
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn one_code_used_twice_at_once_logs_in_once(db: PgPool) {
    let s = Server::new(db);
    s.send_code(PHONE).await;
    let code = s.sms.last_code(PHONE).unwrap();
    let (a, b) = tokio::join!(s.login(PHONE, &code), s.login(PHONE, &code));
    let mut statuses = [a.0, b.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::BAD_REQUEST]);
    let accounts: i64 = sqlx::query_scalar("SELECT count(*) FROM accounts")
        .fetch_one(&s.db)
        .await
        .unwrap();
    assert_eq!(accounts, 1);
}
