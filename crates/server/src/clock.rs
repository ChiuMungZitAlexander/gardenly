//! 服务端的时钟。验证码过期、发送限额、令牌有效期都按它算，
//! 测试里换成 [`ManualClock`] 就能不等真实时间。

use std::sync::atomic::{AtomicI64, Ordering};

use engine::Millis;
use time::OffsetDateTime;

pub trait Clock: Send + Sync + 'static {
    /// 现在的 Unix 毫秒
    fn now(&self) -> Millis;
}

/// 系统时间，正式环境用
#[derive(Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Millis {
        crate::config_store::to_millis(OffsetDateTime::now_utc())
    }
}

/// 只有调用 [`ManualClock::advance`] 才会走的时钟
#[derive(Debug)]
pub struct ManualClock(AtomicI64);

impl ManualClock {
    pub fn new(start: Millis) -> Self {
        Self(AtomicI64::new(start))
    }

    pub fn advance(&self, ms: Millis) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Millis {
        self.0.load(Ordering::SeqCst)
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

    #[test]
    fn system_clock_is_after_2026() {
        assert!(SystemClock.now() > 1_767_225_600_000);
    }
}
