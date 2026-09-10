//! 一个玩家的全部状态。结构和数据库里玩家的几张表一一对应，服务端负责读写。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Config, Millis};

/// 每种花最多几星
pub const MAX_STARS: usize = 3;
/// buff 有几级
pub const TIERS: usize = 5;
/// 同时最多几张订单
pub const ORDER_SLOTS: usize = 3;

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

/// 一个星位上的 buff；tier 是 1 到 5 级
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Buff {
    #[serde(rename = "type")]
    pub kind: BuffType,
    pub tier: u8,
}

/// 刷新出来、等玩家决定换不换的 buff
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingReroll {
    pub flower_id: String,
    /// 第几个星位（从 0 数）
    pub slot: usize,
    pub buff: Buff,
}

/// 一块地
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "stage", rename_all = "snake_case")]
pub enum Plot {
    /// 空地
    Empty,
    /// 播了种，等浇水
    Planted {
        flower_id: String,
        planted_at: Millis,
    },
    /// 浇过水在长；watered_at + grow_ms 之后成熟
    Growing {
        flower_id: String,
        planted_at: Millis,
        watered_at: Millis,
        /// 浇水时按当时的时间 buff 算好，之后升星、刷新都不影响
        grow_ms: i64,
    },
}

impl Plot {
    pub fn flower_id(&self) -> Option<&str> {
        match self {
            Plot::Empty => None,
            Plot::Planted { flower_id, .. } | Plot::Growing { flower_id, .. } => Some(flower_id),
        }
    }

    /// 什么时候成熟；还没浇水的地为 None
    pub fn ready_at(&self) -> Option<Millis> {
        match self {
            Plot::Growing {
                watered_at,
                grow_ms,
                ..
            } => Some(watered_at + grow_ms),
            _ => None,
        }
    }
}

/// 玩家和一种花的关系
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerFlower {
    /// 用花币解锁过（不用花币的花不记）
    pub unlocked: bool,
    /// 累计收获次数，也就是图鉴
    pub harvested: i64,
    /// 本花精华，只能升这种花
    pub essence: i64,
    /// 仓库里有几朵
    pub stock: i64,
    /// 按星位排的 buff，长度就是星数
    pub buffs: Vec<Buff>,
}

/// at 那一刻的水量。现在有多少要按恢复速度算，见 [`PlayerState::water_now`]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Water {
    pub amount: i64,
    pub at: Millis,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderItem {
    pub flower_id: String,
    pub qty: i64,
}

/// 交一张订单拿到的东西
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reward {
    pub coins: i64,
    pub flower_coins: i64,
    pub xp: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Order {
    pub items: Vec<OrderItem>,
    pub reward: Reward,
    pub created_at: Millis,
}

/// 一个订单位：要么有一张订单，要么在冷却
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum OrderSlot {
    Open(Order),
    Cooling { ready_at: Millis },
}

/// 一个玩家的全部状态
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerState {
    /// 金币
    pub coins: i64,
    /// 花币
    pub flower_coins: i64,
    pub water: Water,
    pub level: i64,
    /// 当前等级内已攒的经验
    pub xp: i64,
    pub plots: Vec<Plot>,
    /// 玩家碰过的花：解锁、收获、精华、仓库、星位；没碰过的花不在这里
    pub flowers: BTreeMap<String, PlayerFlower>,
    /// 同一时间最多一个
    pub pending_reroll: Option<PendingReroll>,
    pub orders: [OrderSlot; ORDER_SLOTS],
}

impl PlayerState {
    /// 新玩家：开局的金币、花币和地，水是满的；订单位马上可以出订单（见 [`PlayerState::refresh_orders`]）
    pub fn new(config: &Config, now: Millis) -> Self {
        let rules = config.rules();
        PlayerState {
            coins: rules.start_coins,
            flower_coins: rules.start_flower_coins,
            water: Water {
                amount: rules.water_max,
                at: now,
            },
            level: 1,
            xp: 0,
            plots: vec![Plot::Empty; rules.start_plots],
            flowers: BTreeMap::new(),
            pending_reroll: None,
            orders: std::array::from_fn(|_| OrderSlot::Cooling { ready_at: now }),
        }
    }

    /// 仓库里这种花有几朵
    pub fn stock(&self, flower_id: &str) -> i64 {
        self.flowers.get(flower_id).map_or(0, |f| f.stock)
    }

    /// 这种花的精华有多少
    pub fn essence(&self, flower_id: &str) -> i64 {
        self.flowers.get(flower_id).map_or(0, |f| f.essence)
    }

    /// 这种花的 buff，按星位排；长度就是星数
    pub fn buffs(&self, flower_id: &str) -> &[Buff] {
        self.flowers
            .get(flower_id)
            .map_or(&[][..], |f| f.buffs.as_slice())
    }

    pub(crate) fn flower_mut(&mut self, flower_id: &str) -> &mut PlayerFlower {
        self.flowers.entry(flower_id.to_owned()).or_default()
    }

    /// 加经验，够了就升级（可以连升几级）；到了最高级经验照攒，不再升
    pub(crate) fn add_xp(&mut self, config: &Config, xp: i64) {
        self.xp += xp;
        while let Some(need) = config.xp_to_next(self.level) {
            if self.xp < need {
                break;
            }
            self.xp -= need;
            self.level += 1;
        }
    }
}
