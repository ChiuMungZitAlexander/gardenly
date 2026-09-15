//! 在线会话的登记表：每个账号最多一个 WebSocket 连接。
//!
//! 新连接登记时会把同一个账号的旧连接踢掉；重新登录和退出登录也会踢。
//! 只管这一台服务器上的连接；以后开多台服务器时要改成通过数据库通知。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;

/// 为什么被踢下线
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kick {
    /// 同一个账号在别处登录或连上了
    LoggedInElsewhere,
    /// 退出登录了
    LoggedOut,
}

impl Kick {
    pub fn code(self) -> &'static str {
        match self {
            Kick::LoggedInElsewhere => "logged_in_elsewhere",
            Kick::LoggedOut => "logged_out",
        }
    }

    pub fn msg(self) -> &'static str {
        match self {
            Kick::LoggedInElsewhere => "账号在别处登录了",
            Kick::LoggedOut => "已经退出登录",
        }
    }
}

/// 账号 → (连接编号, 踢它用的通道)
type Table = HashMap<i64, (u64, mpsc::UnboundedSender<Kick>)>;

#[derive(Clone, Default)]
pub struct Sessions {
    inner: Arc<Mutex<Table>>,
    next_id: Arc<AtomicU64>,
}

impl Sessions {
    /// 登记一个新连接，踢掉这个账号原来的连接。返回连接编号和收「被踢」通知的通道。
    pub fn register(&self, account_id: i64) -> (u64, mpsc::UnboundedReceiver<Kick>) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::unbounded_channel();
        let old = self.lock().insert(account_id, (id, tx));
        if let Some((_, old)) = old {
            let _ = old.send(Kick::LoggedInElsewhere);
        }
        (id, rx)
    }

    /// 连接断开时注销；已经被新连接顶替的不动
    pub fn unregister(&self, account_id: i64, id: u64) {
        let mut map = self.lock();
        if map
            .get(&account_id)
            .is_some_and(|(current, _)| *current == id)
        {
            map.remove(&account_id);
        }
    }

    /// 踢掉这个账号现在的连接（如果有）
    pub fn kick(&self, account_id: i64, why: Kick) {
        if let Some((_, tx)) = self.lock().remove(&account_id) {
            let _ = tx.send(why);
        }
    }

    /// 在线的账号数
    pub fn online(&self) -> usize {
        self.lock().len()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Table> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_connection_kicks_the_first() {
        let s = Sessions::default();
        let (first, mut first_rx) = s.register(7);
        let (second, mut second_rx) = s.register(7);
        assert_eq!(first_rx.try_recv(), Ok(Kick::LoggedInElsewhere));
        // 旧连接断开时不能把新连接注销掉
        s.unregister(7, first);
        assert_eq!(s.online(), 1);
        s.kick(7, Kick::LoggedOut);
        assert_eq!(second_rx.try_recv(), Ok(Kick::LoggedOut));
        s.unregister(7, second);
        assert_eq!(s.online(), 0);
    }
}
