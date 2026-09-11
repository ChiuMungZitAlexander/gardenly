//! 发短信。现在只有 [`ConsoleSms`]：不真发，把短信内容打印在服务端终端，
//! 方便本地手测。接真正的短信服务商时再加一种实现。

use std::future::Future;
use std::pin::Pin;

pub type SendFuture<'a> = Pin<Box<dyn Future<Output = anyhow::Result<()>> + Send + 'a>>;

pub trait SmsSender: Send + Sync + 'static {
    /// 给 `phone`（E.164 格式）发一条短信
    fn send<'a>(&'a self, phone: &'a str, text: &'a str) -> SendFuture<'a>;
}

/// 模拟短信：打印在终端，不花钱
#[derive(Debug, Default)]
pub struct ConsoleSms;

impl SmsSender for ConsoleSms {
    fn send<'a>(&'a self, phone: &'a str, text: &'a str) -> SendFuture<'a> {
        Box::pin(async move {
            tracing::info!(target: "sms", "模拟短信 → {phone}：{text}");
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn console_sms_always_succeeds() {
        ConsoleSms
            .send("+85291234567", "【梦幻花园】验证码 123456")
            .await
            .unwrap();
    }
}
