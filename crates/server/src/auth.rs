//! 手机号加短信验证码登录。
//!
//! 这里只有规则和数据库读写，HTTP 接口在 [`crate::api`]。
//! 所有时间都由调用方传入（见 [`crate::clock`]），测试不用等真实时间。

use std::fmt;
use std::net::IpAddr;

use engine::Millis;
use serde::Serialize;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;

use crate::config_store::{to_millis, to_time};
use crate::phone::{self, PhoneError};
use crate::sms::SmsSender;

pub const MINUTE: Millis = 60_000;
pub const HOUR: Millis = 60 * MINUTE;
pub const DAY: Millis = 24 * HOUR;

/// 登录相关的设置。全站每天的短信上限和是否开放注册可以用环境变量改，见 [`crate::Config`]。
#[derive(Debug, Clone)]
pub struct AuthSettings {
    /// 验证码多久过期
    pub code_ttl: Millis,
    /// 同一个号码隔多久才能再发
    pub resend_after: Millis,
    /// 一个验证码最多输错几次
    pub max_wrong_codes: i32,
    /// 每个号码 24 小时内最多发几条
    pub per_phone_per_day: i64,
    /// 每个 IP 1 小时内最多发几条
    pub per_ip_per_hour: i64,
    /// 全站 24 小时内最多发几条，防止被人刷短信费
    pub per_day: i64,
    /// 新号码能不能注册
    pub registration_open: bool,
}

impl Default for AuthSettings {
    fn default() -> Self {
        Self {
            code_ttl: 5 * MINUTE,
            resend_after: MINUTE,
            max_wrong_codes: 5,
            per_phone_per_day: 10,
            per_ip_per_hour: 20,
            per_day: 500,
            registration_open: true,
        }
    }
}

/// 登录过程中给玩家看的错误。`code()` 是固定的英文，客户端按它判断；`Display` 是中文提示。
#[derive(Debug)]
pub enum AuthError {
    Phone(PhoneError),
    RegistrationClosed,
    /// 离上次发码还不到重发间隔
    TooSoon {
        retry_after: Millis,
    },
    /// 这个号码 24 小时内收得太多了
    PhoneLimit,
    /// 这个 IP 1 小时内发得太多了
    IpLimit,
    /// 全站到了每天的上限，或者短信服务出错
    SmsUnavailable,
    Internal(anyhow::Error),
}

impl AuthError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Phone(PhoneError::Invalid) => "invalid_phone",
            Self::Phone(PhoneError::NotMobile) => "not_mobile",
            Self::RegistrationClosed => "registration_closed",
            Self::TooSoon { .. } => "code_too_soon",
            Self::PhoneLimit => "phone_limit",
            Self::IpLimit => "ip_limit",
            Self::SmsUnavailable => "sms_unavailable",
            Self::Internal(_) => "internal",
        }
    }
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Phone(e) => e.fmt(f),
            Self::RegistrationClosed => f.write_str("暂时不开放新账号注册"),
            Self::TooSoon { retry_after } => write!(
                f,
                "验证码发得太频繁了，请 {} 秒后再试",
                (retry_after + 999) / 1000
            ),
            Self::PhoneLimit => f.write_str("这个号码收到的验证码太多了，请明天再试"),
            Self::IpLimit => f.write_str("请求太频繁了，请稍后再试"),
            Self::SmsUnavailable => f.write_str("短信暂时发不出去，请稍后再试"),
            Self::Internal(_) => f.write_str("服务器出错了，请稍后再试"),
        }
    }
}

impl From<PhoneError> for AuthError {
    fn from(e: PhoneError) -> Self {
        Self::Phone(e)
    }
}

impl From<sqlx::Error> for AuthError {
    fn from(e: sqlx::Error) -> Self {
        Self::Internal(e.into())
    }
}

impl From<anyhow::Error> for AuthError {
    fn from(e: anyhow::Error) -> Self {
        Self::Internal(e)
    }
}

/// 验证码发出去了
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CodeSent {
    /// 多少毫秒后可以重发
    pub resend_after_ms: Millis,
    /// 验证码多少毫秒后过期
    pub expires_in_ms: Millis,
}

/// 所有发码请求排队处理（事务级的 advisory lock），各种限额都不会被并发请求钻空子。
/// 几十个日活用不着更细的锁。值是 "sms_code" 的 ASCII。
const SEND_LOCK: i64 = 0x736d_735f_636f_6465;

/// 给手机号发验证码。
///
/// 已有账号、或者开放注册时才发。测试账号不发短信，验证码就是它的固定码。
/// 真发短信之前依次检查：重发间隔、号码能不能收短信、号码每天上限、IP 每小时上限、全站每天上限。
pub async fn send_code(
    db: &PgPool,
    sms: &dyn SmsSender,
    settings: &AuthSettings,
    now: Millis,
    phone_input: &str,
    ip: Option<IpAddr>,
) -> Result<CodeSent, AuthError> {
    let phone = phone::normalize(phone_input)?;
    let sent = CodeSent {
        resend_after_ms: settings.resend_after,
        expires_in_ms: settings.code_ttl,
    };

    let mut tx = db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(SEND_LOCK)
        .execute(&mut *tx)
        .await?;

    let account: Option<Option<String>> =
        sqlx::query_scalar("SELECT test_code FROM accounts WHERE phone = $1")
            .bind(&phone)
            .fetch_optional(&mut *tx)
            .await?;
    if account.is_none() && !settings.registration_open {
        return Err(AuthError::RegistrationClosed);
    }

    let last_sent: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT sent_at FROM sms_codes WHERE phone = $1")
            .bind(&phone)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some(at) = last_sent {
        let wait = to_millis(at) + settings.resend_after - now;
        if wait > 0 {
            return Err(AuthError::TooSoon { retry_after: wait });
        }
    }

    if let Some(Some(test_code)) = account {
        save_code(&mut tx, &phone, &test_code, now, settings).await?;
        tx.commit().await?;
        tracing::info!(target: "sms", "测试账号 {phone}：不发短信，用固定验证码登录");
        return Ok(sent);
    }

    if !phone::can_receive_sms(&phone) {
        return Err(PhoneError::NotMobile.into());
    }
    if sent_since(&mut tx, Some(&phone), None, now - DAY).await? >= settings.per_phone_per_day {
        return Err(AuthError::PhoneLimit);
    }
    if let Some(ip) = ip
        && sent_since(&mut tx, None, Some(ip), now - HOUR).await? >= settings.per_ip_per_hour
    {
        return Err(AuthError::IpLimit);
    }
    let today = sent_since(&mut tx, None, None, now - DAY).await?;
    if today >= settings.per_day {
        tracing::error!("全站 24 小时内已经发了 {today} 条短信，到了上限，暂停发送");
        return Err(AuthError::SmsUnavailable);
    }

    let code = random_digits(6)?;
    save_code(&mut tx, &phone, &code, now, settings).await?;
    sqlx::query("INSERT INTO sms_log (phone, ip, sent_at) VALUES ($1, $2::inet, $3)")
        .bind(&phone)
        .bind(ip.map(|ip| ip.to_string()))
        .bind(to_time(now)?)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    let text = format!(
        "【梦幻花园】验证码 {code}，{} 分钟内有效。不要告诉任何人。",
        settings.code_ttl / MINUTE
    );
    if let Err(err) = sms.send(&phone, &text).await {
        tracing::error!("给 {phone} 发短信失败：{err:#}");
        // 没发出去的码作废，玩家可以马上重试；这条仍然算进限额
        sqlx::query("DELETE FROM sms_codes WHERE phone = $1 AND code = $2")
            .bind(&phone)
            .bind(&code)
            .execute(db)
            .await?;
        return Err(AuthError::SmsUnavailable);
    }
    Ok(sent)
}

/// 存验证码，替换掉这个号码之前的码
async fn save_code(
    conn: &mut PgConnection,
    phone: &str,
    code: &str,
    now: Millis,
    settings: &AuthSettings,
) -> Result<(), AuthError> {
    sqlx::query(
        "INSERT INTO sms_codes (phone, code, sent_at, expires_at, attempts)
         VALUES ($1, $2, $3, $4, 0)
         ON CONFLICT (phone) DO UPDATE
         SET code = EXCLUDED.code, sent_at = EXCLUDED.sent_at,
             expires_at = EXCLUDED.expires_at, attempts = 0",
    )
    .bind(phone)
    .bind(code)
    .bind(to_time(now)?)
    .bind(to_time(now + settings.code_ttl)?)
    .execute(conn)
    .await?;
    Ok(())
}

/// `since` 之后发了几条短信，可以按号码或 IP 过滤
async fn sent_since(
    conn: &mut PgConnection,
    phone: Option<&str>,
    ip: Option<IpAddr>,
    since: Millis,
) -> Result<i64, AuthError> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM sms_log
         WHERE sent_at > $1
           AND ($2::text IS NULL OR phone = $2)
           AND ($3::inet IS NULL OR ip = $3::inet)",
    )
    .bind(to_time(since)?)
    .bind(phone)
    .bind(ip.map(|ip| ip.to_string()))
    .fetch_one(conn)
    .await?)
}

/// `n` 位随机数字，用操作系统的随机数
fn random_digits(n: u32) -> Result<String, AuthError> {
    let max = 10u64.pow(n);
    // u64 对 10^n 取模的偏差小于 10^-13，可以不管
    let value = getrandom::u64().map_err(|e| anyhow::anyhow!("random number: {e}"))? % max;
    Ok(format!("{value:0width$}", width = n as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_digits_have_the_right_length() {
        for _ in 0..100 {
            let code = random_digits(6).unwrap();
            assert_eq!(code.len(), 6);
            assert!(code.bytes().all(|b| b.is_ascii_digit()));
        }
    }

    #[test]
    fn too_soon_rounds_seconds_up() {
        let e = AuthError::TooSoon { retry_after: 1_001 };
        assert_eq!(e.to_string(), "验证码发得太频繁了，请 2 秒后再试");
    }
}
