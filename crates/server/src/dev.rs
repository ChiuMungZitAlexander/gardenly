//! 开发工具，只在设了 `DEV_TOOLS=true` 时能用：客户端发 `{"op": "dev_advance", "ms": 3600000}`
//! 让服务端时间快进，不用真的等花长熟、订单冷却。
//!
//! 快进对所有玩家都生效，只会往前、不能倒回去；快进的总量存在库里，重启后接着用。
//! 正式环境不要打开。

use anyhow::Result;
use engine::Millis;
use serde::Deserialize;
use sqlx::PgPool;

use crate::clock::ShiftedClock;

/// 一次最多快进 30 天
pub const MAX_ADVANCE_MS: Millis = 30 * 24 * 60 * 60 * 1000;

/// 开发工具的操作，`op` 都以 `dev_` 开头
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum DevOp {
    /// 服务端时间快进 `ms` 毫秒（1 到 [`MAX_ADVANCE_MS`]）
    DevAdvance { ms: Millis },
}

/// 库里存的快进总量
pub async fn clock_offset(db: &PgPool) -> Result<Millis> {
    Ok(
        sqlx::query_scalar("SELECT clock_offset_ms FROM server_meta")
            .fetch_one(db)
            .await?,
    )
}

/// 快进 `ms` 毫秒，返回快进的总量
pub async fn advance(db: &PgPool, clock: &ShiftedClock, ms: Millis) -> Result<Millis> {
    let offset: Millis = sqlx::query_scalar(
        "UPDATE server_meta SET clock_offset_ms = clock_offset_ms + $1 RETURNING clock_offset_ms",
    )
    .bind(ms)
    .fetch_one(db)
    .await?;
    clock.raise_offset(offset);
    Ok(offset)
}
