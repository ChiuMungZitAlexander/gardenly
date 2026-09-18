//! 数值模拟：让三种玩家（一直在线、每 2 小时上线一次、每天玩 2 小时）直接用 engine 玩几十天，
//! 看多久买到花瓶和市场位、买齐地、升到 20 级、解锁每朵花，和方案里的节奏目标比。
//!
//! [`strategy`] 是贪心的玩法策略，命令行机器人（走 WebSocket）也用它。

pub mod report;
pub mod run;
pub mod strategy;
