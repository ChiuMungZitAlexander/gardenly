//! 服务端正在用的配置和最低客户端版本。
//!
//! garden-admin 导入新配置、或者改最低客户端版本后会发 NOTIFY，[`spawn_listener`]
//! 收到就从库里重新读；在线的会话通过 [`Live::subscribe`] 得知，再通知客户端。

use std::fmt;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, anyhow};
use sqlx::PgPool;
use sqlx::postgres::PgListener;
use tokio::sync::watch;

use crate::config_store::{self, CONFIG_CHANNEL, StoredConfig};

/// 改了最低客户端版本后发通知的频道
pub const CLIENT_VERSION_CHANNEL: &str = "client_version_changed";

/// 某一刻的配置和最低客户端版本
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    /// 还没导入过配置时为 None，这时玩家连不上
    pub config: Option<Arc<StoredConfig>>,
    pub min_client_version: ClientVersion,
}

impl Snapshot {
    pub fn config_version(&self) -> Option<i64> {
        self.config.as_ref().map(|c| c.version)
    }
}

/// 所有会话共用一份，换配置时大家都能收到
#[derive(Clone)]
pub struct Live(Arc<watch::Sender<Arc<Snapshot>>>);

impl Default for Live {
    fn default() -> Self {
        Self(Arc::new(watch::Sender::new(Arc::default())))
    }
}

impl Live {
    pub fn get(&self) -> Arc<Snapshot> {
        self.0.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<Arc<Snapshot>> {
        self.0.subscribe()
    }

    /// 从库里重新读；配置版本或最低客户端版本变了才通知订阅者
    pub async fn reload(&self, db: &PgPool) -> Result<()> {
        let snapshot = Snapshot {
            config: config_store::load(db).await?.map(Arc::new),
            min_client_version: min_client_version(db).await?,
        };
        self.0.send_if_modified(|current| {
            let changed = current.config_version() != snapshot.config_version()
                || current.min_client_version != snapshot.min_client_version;
            if changed {
                *current = Arc::new(snapshot);
            }
            changed
        });
        Ok(())
    }
}

/// 库里的最低客户端版本
pub async fn min_client_version(db: &PgPool) -> Result<ClientVersion> {
    let min: String = sqlx::query_scalar("SELECT min_client_version FROM server_meta")
        .fetch_one(db)
        .await?;
    min.parse()
        .map_err(|e: String| anyhow!("server_meta.min_client_version: {e}"))
}

/// 改最低客户端版本，返回原来的。所有服务端收到通知后，
/// 低于这个版本的客户端连不上，在线的会收到 `update_required` 后断开。
pub async fn set_min_client_version(db: &PgPool, version: ClientVersion) -> Result<ClientVersion> {
    let mut tx = db.begin().await?;
    let old: String = sqlx::query_scalar("SELECT min_client_version FROM server_meta FOR UPDATE")
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query("UPDATE server_meta SET min_client_version = $1")
        .bind(version.to_string())
        .execute(&mut *tx)
        .await?;
    // 提交时才真正发出去
    sqlx::query("SELECT pg_notify($1, $2)")
        .bind(CLIENT_VERSION_CHANNEL)
        .bind(version.to_string())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    old.parse()
        .map_err(|e: String| anyhow!("server_meta.min_client_version: {e}"))
}

/// 后台一直听着配置和最低版本的变化，有变化就重新读。
/// 和数据库断开时 PgListener 会自动重连；重连后也重新读一次，免得漏掉通知。
pub fn spawn_listener(db: PgPool, live: Live) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            if let Err(err) = listen(&db, &live).await {
                tracing::warn!("配置通知断开了，1 秒后重连：{err:#}");
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    })
}

async fn listen(db: &PgPool, live: &Live) -> Result<()> {
    let mut listener = PgListener::connect_with(db).await?;
    listener
        .listen_all([CONFIG_CHANNEL, CLIENT_VERSION_CHANNEL])
        .await?;
    // 开始听之后先读一次，中间的变化不会漏
    live.reload(db).await?;
    loop {
        let n = listener.recv().await?;
        tracing::info!(
            channel = n.channel(),
            payload = n.payload(),
            "收到通知，重新读配置"
        );
        live.reload(db).await?;
    }
}

/// 客户端版本，`主.次.修订`，比如 `1.2.0`
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClientVersion(pub u32, pub u32, pub u32);

impl FromStr for ClientVersion {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bad = || format!("{s:?} 不是 主.次.修订 格式的版本号，比如 1.2.0");
        let mut parts = s.trim().split('.').map(|p| {
            if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
                return Err(bad());
            }
            p.parse::<u32>().map_err(|_| bad())
        });
        let mut next = || parts.next().ok_or_else(bad)?;
        let v = Self(next()?, next()?, next()?);
        if parts.next().is_some() {
            return Err(bad());
        }
        Ok(v)
    }
}

impl fmt::Display for ClientVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        let v = |s: &str| s.parse::<ClientVersion>().unwrap();
        assert!(v("1.10.0") > v("1.9.9"));
        assert!(v("2.0.0") > v("1.99.99"));
        assert_eq!(v(" 0.1.2 "), ClientVersion(0, 1, 2));
        assert_eq!(v("1.2.3").to_string(), "1.2.3");
    }

    #[test]
    fn malformed_versions_are_rejected() {
        for bad in [
            "", "1", "1.2", "1.2.3.4", "1.x.3", "v1.2.3", "1..3", "-1.2.3",
        ] {
            assert!(bad.parse::<ClientVersion>().is_err(), "{bad:?}");
        }
    }
}
