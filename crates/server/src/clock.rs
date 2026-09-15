//! 服务端的时钟。验证码过期、发送限额、令牌有效期、花什么时候熟都按它算，
//! 测试里换成 [`ManualClock`] 就能不等真实时间，开发时用 [`ShiftedClock`] 快进。

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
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

/// 比另一个时钟快一段、而且可以继续往前拨的时钟。开发时用来快进，
/// 快进的总量存在库里（`server_meta.clock_offset_ms`），重启后接着用。
pub struct ShiftedClock {
    base: Arc<dyn Clock>,
    offset: AtomicI64,
    moved: Notify,
}

impl ShiftedClock {
    pub fn new(base: Arc<dyn Clock>, offset: Millis) -> Self {
        Self {
            base,
            offset: AtomicI64::new(offset),
            moved: Notify::new(),
        }
    }

    /// 比底下的时钟快多少毫秒
    pub fn offset(&self) -> Millis {
        self.offset.load(Ordering::SeqCst)
    }

    /// 至少快这么多（只会往前拨），叫醒所有在等的
    pub fn raise_offset(&self, offset: Millis) {
        self.offset.fetch_max(offset, Ordering::SeqCst);
        self.moved.notify_waiters();
    }
}

impl Clock for ShiftedClock {
    fn now(&self) -> Millis {
        self.base.now() + self.offset()
    }

    fn sleep_until(&self, at: Millis) -> Sleep<'_> {
        Box::pin(async move {
            loop {
                let moved = self.moved.notified();
                tokio::pin!(moved);
                moved.as_mut().enable();
                let offset = self.offset();
                if self.base.now() + offset >= at {
                    return;
                }
                tokio::select! {
                    () = self.base.sleep_until(at - offset) => {}
                    () = moved => {}
                }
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
        let clock = Arc::new(ManualClock::new(0));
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

    #[tokio::test]
    async fn shifted_sleep_ends_when_either_clock_gets_there() {
        let base = Arc::new(ManualClock::new(0));
        let clock = Arc::new(ShiftedClock::new(base.clone(), 1_000));
        assert_eq!(clock.now(), 1_000);

        let sleep = |at| {
            let clock = clock.clone();
            tokio::spawn(async move { clock.sleep_until(at).await })
        };
        let by_shift = sleep(5_000);
        let by_base = sleep(8_000);
        tokio::task::yield_now().await;
        clock.raise_offset(5_000);
        assert_eq!(clock.now(), 5_000);
        tokio::time::timeout(Duration::from_secs(1), by_shift)
            .await
            .unwrap()
            .unwrap();
        // 只会往前拨
        clock.raise_offset(2_000);
        assert_eq!(clock.offset(), 5_000);
        assert!(!by_base.is_finished());
        base.advance(3_000);
        tokio::time::timeout(Duration::from_secs(1), by_base)
            .await
            .unwrap()
            .unwrap();
    }

    #[test]
    fn system_clock_is_after_2026() {
        assert!(SystemClock.now() > 1_767_225_600_000);
    }
}
