//! 梦幻花园的玩法规则：播种、浇水、收获、仓库、订单、升级、解锁花、买地、升星、刷新。
//!
//! 这里只放纯规则，不碰数据库和网络；时间和随机数都由调用方传进来，
//! 这样服务端、机器人和数值模拟用的是同一份规则，测试也能固定结果。

mod config;
mod state;

pub use config::{BuffValues, Config, ConfigError, Flower, Grade, Rules, StarCost};
pub use state::{BUFF_TYPES, BuffType, MAX_STARS, TIERS};

/// 时间点：Unix 毫秒（UTC）。
pub type Millis = i64;
