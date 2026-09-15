//! 服务端的时钟。验证码过期、发送限额、令牌有效期、花什么时候熟都按它算，
//! 测试里换成 [`ManualClock`] 就能不等真实时间。

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use engine::Millis;
use time::OffsetDateTime;
use tokio::sync::Notify;

pub type Sleep<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

pub trait Clock: Send + Sync + 'static {
    /// 现在的 Unix 毫秒
    fn now(&self) -> Millis;

    /// 等到这个时钟走到 `at`
    fn sleep_until(&self, at: Millis) -> Sleep<'_>;
}

/// 系统时间，正式环境用
#[derive(Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Millis {
        crate::config_store::to_millis(OffsetDateTime::now_utc())
    }

    fn sleep_until(&self, at: Millis) -> Sleep<'_> {
        let ms = u64::try_from(at - self.now()).unwrap_or(0);
        Box::pin(tokio::time::sleep(Duration::from_millis(ms)))
    }
}

/// 只有调用 [`ManualClock::advance`] 才会走的时钟
#[derive(Debug)]
pub struct ManualClock {
    now: AtomicI64,
    moved: Notify,
}

impl ManualClock {
    pub fn new(start: Millis) -> Self {
        Self {
            now: AtomicI64::new(start),
            moved: Notify::new(),
        }
    }

    /// 往前拨，叫醒所有在等的
    pub fn advance(&self, ms: Millis) {
        self.now.fetch_add(ms, Ordering::SeqCst);
        self.moved.notify_waiters();
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Millis {
        self.now.load(Ordering::SeqCst)
    }

    fn sleep_until(&self, at: Millis) -> Sleep<'_> {
        Box::pin(async move {
            loop {
                // 先登记再看时间，免得错过中间的 advance
                let moved = self.moved.notified();
                tokio::pin!(moved);
                moved.as_mut().enable();
                if self.now() >= at {
                    return;
                }
                moved.await;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_clock_moves_only_when_told() {
        let clock = ManualClock::new(1_000);
        assert_eq!(clock.now(), 1_000);
        clock.advance(60_000);
        assert_eq!(clock.now(), 61_000);
    }

    #[tokio::test]
    async fn manual_sleep_ends_when_the_clock_gets_there() {
        let clock = std::sync::Arc::new(ManualClock::new(0));
        let sleeper = {
            let clock = clock.clone();
            tokio::spawn(async move { clock.sleep_until(10_000).await })
        };
        tokio::task::yield_now().await;
        clock.advance(5_000);
        tokio::task::yield_now().await;
        assert!(!sleeper.is_finished());
        clock.advance(5_000);
        tokio::time::timeout(Duration::from_secs(1), sleeper)
            .await
            .unwrap()
            .unwrap();
    }

    #[test]
    fn system_clock_is_after_2026() {
        assert!(SystemClock.now() > 1_767_225_600_000);
    }
}
