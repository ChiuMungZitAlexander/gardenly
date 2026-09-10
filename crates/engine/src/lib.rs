//! 梦幻花园的玩法规则：播种、浇水、收获、仓库、订单、升级、解锁花、买地、升星、刷新。
//!
//! 这里只放纯规则，不碰数据库和网络；时间和随机数都由调用方传进来，
//! 这样服务端、机器人和数值模拟用的是同一份规则，测试也能固定结果。
//!
//! 每个操作都是 [`PlayerState`] 上的一个方法：先把所有条件检查完，
//! 不满足就返回 [`ActionError`]，玩家状态一点不动；满足才修改状态。

mod config;
mod error;
mod garden;
mod orders;
mod rng;
mod stars;
mod state;
mod water;

pub use config::{BuffValues, Config, ConfigError, Flower, Grade, Rules, StarCost};
pub use error::ActionError;
pub use garden::{FlowerStatus, NextPlot};
pub use rng::{Rng, SeededRng};
pub use stars::{BuffTotals, Yield, roll_buff};
pub use state::{
    BUFF_TYPES, Buff, BuffType, MAX_STARS, ORDER_SLOTS, Order, OrderItem, OrderSlot, PendingReroll,
    PlayerFlower, PlayerState, Plot, Reward, TIERS, Water,
};

/// 时间点：Unix 毫秒（UTC）。
pub type Millis = i64;
