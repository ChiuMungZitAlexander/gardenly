//! 手机号加短信验证码登录。第一次登录成功就自动建号；
//! 新登录会换一个新令牌、旧令牌立刻失效，同一时间只能一处登录。
//!
//! 这里只有规则和数据库读写，HTTP 接口在 [`crate::api`]。
//! 所有时间都由调用方传入（见 [`crate::clock`]），测试不用等真实时间。

use std::fmt;
use std::net::IpAddr;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use engine::Millis;
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgConnection, PgPool};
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
    /// 登录令牌多久过期
    pub session_ttl: Millis,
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
            session_ttl: 30 * DAY,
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
    /// 没有能用的验证码：没发过、过期了，或者已经用过
    NoCode,
    /// 这个验证码输错太多次，作废了
    TooManyWrongCodes,
    WrongCode {
        tries_left: i32,
    },
    /// 令牌不对、过期了，或者已经在别处登录
    Unauthorized,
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
            Self::NoCode => "code_expired",
            Self::TooManyWrongCodes => "too_many_wrong_codes",
            Self::WrongCode { .. } => "wrong_code",
            Self::Unauthorized => "unauthorized",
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
            Self::NoCode => f.write_str("验证码无效或已过期，请重新获取"),
            Self::TooManyWrongCodes => f.write_str("验证码输错太多次了，请重新获取"),
            Self::WrongCode { tries_left } => write!(f, "验证码不对，还能再试 {tries_left} 次"),
            Self::Unauthorized => f.write_str("登录已失效，请重新登录"),
            Self::Internal(_) => f.write_str("服务器出错了，请稍后再试"),
        }
    }
}

impl std::error::Error for AuthError {}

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

/// 账号里给客户端看的部分
#[derive(Debug, Clone, PartialEq, Eq, Serialize, FromRow)]
pub struct Account {
    pub id: i64,
    pub phone: String,
    pub nickname: String,
    pub avatar: Option<String>,
}

/// 登录成功
#[derive(Debug, Clone, Serialize)]
pub struct LoggedIn {
    /// 之后的请求放在 `Authorization: Bearer <token>` 里
    pub token: String,
    /// 令牌什么时候过期（Unix 毫秒）
    pub expires_at: Millis,
    /// 这次是不是新注册的
    pub new_account: bool,
    pub account: Account,
}

/// 用验证码登录。号码还没有账号就自动建一个，昵称随机，比如「花友4821」。
///
/// 验证码只能用一次；输错会记次数，到上限就作废。登录成功会换掉这个账号原来的令牌。
pub async fn login(
    db: &PgPool,
    settings: &AuthSettings,
    now: Millis,
    phone_input: &str,
    code_input: &str,
) -> Result<LoggedIn, AuthError> {
    let phone = phone::normalize(phone_input)?;
    let mut tx = db.begin().await?;

    // 锁住这一行：同一个码同时登录两次，只有一次能成
    let row: Option<(String, OffsetDateTime, i32)> = sqlx::query_as(
        "SELECT code, expires_at, attempts FROM sms_codes WHERE phone = $1 FOR UPDATE",
    )
    .bind(&phone)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((code, _, attempts)) = row.filter(|(_, expires_at, _)| to_millis(*expires_at) > now)
    else {
        return Err(AuthError::NoCode);
    };
    if attempts >= settings.max_wrong_codes {
        return Err(AuthError::TooManyWrongCodes);
    }
    if code_input.trim() != code {
        let attempts = attempts + 1;
        sqlx::query("UPDATE sms_codes SET attempts = $2 WHERE phone = $1")
            .bind(&phone)
            .bind(attempts)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        let tries_left = settings.max_wrong_codes - attempts;
        return Err(if tries_left > 0 {
            AuthError::WrongCode { tries_left }
        } else {
            AuthError::TooManyWrongCodes
        });
    }
    sqlx::query("DELETE FROM sms_codes WHERE phone = $1")
        .bind(&phone)
        .execute(&mut *tx)
        .await?;

    let now_time = to_time(now)?;
    let existing: Option<Account> = sqlx::query_as(
        "UPDATE accounts SET last_login_at = $2 WHERE phone = $1
         RETURNING id, phone, nickname, avatar",
    )
    .bind(&phone)
    .bind(now_time)
    .fetch_optional(&mut *tx)
    .await?;
    let (account, new_account) = match existing {
        Some(account) => (account, false),
        None if !settings.registration_open => return Err(AuthError::RegistrationClosed),
        None => {
            let account = sqlx::query_as(
                "INSERT INTO accounts (phone, nickname, created_at, last_login_at)
                 VALUES ($1, $2, $3, $3)
                 RETURNING id, phone, nickname, avatar",
            )
            .bind(&phone)
            .bind(random_nickname()?)
            .bind(now_time)
            .fetch_one(&mut *tx)
            .await?;
            (account, true)
        }
    };

    let token = new_token()?;
    let expires_at = now + settings.session_ttl;
    // 每个账号只有一行：新令牌直接替换旧的
    sqlx::query(
        "INSERT INTO sessions (token_hash, account_id, created_at, expires_at)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (account_id) DO UPDATE
         SET token_hash = EXCLUDED.token_hash, created_at = EXCLUDED.created_at,
             expires_at = EXCLUDED.expires_at",
    )
    .bind(token_hash(&token))
    .bind(account.id)
    .bind(now_time)
    .bind(to_time(expires_at)?)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(LoggedIn {
        token,
        expires_at,
        new_account,
        account,
    })
}

/// 令牌对应的账号。令牌不对、过期、或者这个账号已经在别处重新登录，都是 [`AuthError::Unauthorized`]。
pub async fn authenticate(db: &PgPool, now: Millis, token: &str) -> Result<Account, AuthError> {
    sqlx::query_as(
        "SELECT a.id, a.phone, a.nickname, a.avatar
         FROM sessions s JOIN accounts a ON a.id = s.account_id
         WHERE s.token_hash = $1 AND s.expires_at > $2",
    )
    .bind(token_hash(token))
    .bind(to_time(now)?)
    .fetch_optional(db)
    .await?
    .ok_or(AuthError::Unauthorized)
}

/// 退出登录：令牌作废，返回它属于哪个账号。令牌本来就无效也算成功（返回 None）。
pub async fn logout(db: &PgPool, token: &str) -> Result<Option<i64>, AuthError> {
    Ok(
        sqlx::query_scalar("DELETE FROM sessions WHERE token_hash = $1 RETURNING account_id")
            .bind(token_hash(token))
            .fetch_optional(db)
            .await?,
    )
}

/// 建一个测试账号，或者把已有账号改成测试账号：不发短信，用固定的 `code` 登录。
/// 给自己手测、给机器人和应用商店审核用。号码只检查格式，可以用虚构号码。
///
/// `nickname` 为空时，新账号随机起名，已有账号不改名。返回账号和是不是新建的。
pub async fn set_test_account(
    db: &PgPool,
    now: Millis,
    phone_input: &str,
    code: &str,
    nickname: Option<&str>,
) -> anyhow::Result<(Account, bool)> {
    let phone = phone::normalize(phone_input).map_err(|e| anyhow::anyhow!("{e}"))?;
    anyhow::ensure!(
        code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()),
        "验证码要是 6 位数字"
    );
    if let Some(name) = nickname {
        anyhow::ensure!(
            (1..=20).contains(&name.chars().count()),
            "昵称要 1 到 20 个字"
        );
    }
    let mut tx = db.begin().await?;
    let (id, phone, nickname, avatar, created): (i64, String, String, Option<String>, bool) =
        sqlx::query_as(
            "INSERT INTO accounts (phone, nickname, test_code, created_at)
             VALUES ($1, COALESCE($2, $3), $4, $5)
             ON CONFLICT (phone) DO UPDATE
             SET test_code = EXCLUDED.test_code, nickname = COALESCE($2, accounts.nickname)
             RETURNING id, phone, nickname, avatar, (xmax = 0)",
        )
        .bind(&phone)
        .bind(nickname)
        .bind(random_nickname()?)
        .bind(code)
        .bind(to_time(now)?)
        .fetch_one(&mut *tx)
        .await?;
    // 之前发过的随机码作废，之后只认固定码
    sqlx::query("DELETE FROM sms_codes WHERE phone = $1")
        .bind(&phone)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    let account = Account {
        id,
        phone,
        nickname,
        avatar,
    };
    Ok((account, created))
}

/// 32 字节随机数，URL 安全的 base64，43 个字符
fn new_token() -> Result<String, AuthError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("random token: {e}"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// 库里只存令牌的 SHA-256，库泄露了也拿不到能用的令牌
fn token_hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

fn random_nickname() -> Result<String, AuthError> {
    Ok(format!("花友{}", random_digits(4)?))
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
    fn tokens_are_random_and_only_their_hash_is_stored() {
        let a = new_token().unwrap();
        let b = new_token().unwrap();
        assert_eq!(a.len(), 43);
        assert_ne!(a, b);
        assert_eq!(token_hash(&a).len(), 32);
        assert_ne!(token_hash(&a), token_hash(&b));
    }

    #[test]
    fn nicknames_look_like_hua_you_and_4_digits() {
        let name = random_nickname().unwrap();
        assert!(name.starts_with("花友"));
        assert_eq!(name.chars().count(), 6);
    }

    #[test]
    fn too_soon_rounds_seconds_up() {
        let e = AuthError::TooSoon { retry_after: 1_001 };
        assert_eq!(e.to_string(), "验证码发得太频繁了，请 2 秒后再试");
    }
}
