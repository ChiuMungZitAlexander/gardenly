//! 一个玩家的全部状态。结构和数据库里玩家的几张表一一对应，服务端负责读写。

use serde::{Deserialize, Serialize};

/// 每种花最多几星
pub const MAX_STARS: usize = 3;
/// buff 有几级
pub const TIERS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuffType {
    /// 每次收获多掉精华
    Essence,
    /// 每次收获多拿金币
    Coins,
    /// 成熟时间缩短
    Grow,
}

pub const BUFF_TYPES: [BuffType; 3] = [BuffType::Essence, BuffType::Coins, BuffType::Grow];

impl BuffType {
    /// 和数据库里存的一样
    pub fn as_str(self) -> &'static str {
        match self {
            BuffType::Essence => "essence",
            BuffType::Coins => "coins",
            BuffType::Grow => "grow",
        }
    }
}
