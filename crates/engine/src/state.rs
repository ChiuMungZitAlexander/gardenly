//! 一个玩家的全部状态。结构和数据库里玩家的几张表一一对应，服务端负责读写。

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::config::VASE_SLOTS;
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerFlower {
    /// 用花币解锁过（不用花币的花不记）
    pub unlocked: bool,
    /// 累计收获次数，也就是图鉴
    pub harvested: i64,
    /// 本花精华，只能升这种花
    pub essence: i64,
    /// 仓库里有几朵
    pub stock: i64,
    /// 这种花的等级，从 1 级开始，用本花精华和金币升
    #[serde(default = "first_level")]
    pub level: i64,
    /// 按星位排的 buff，长度就是星数；升到规定的等级时得一颗星
    pub buffs: Vec<Buff>,
}

fn first_level() -> i64 {
    1
}

impl Default for PlayerFlower {
    fn default() -> Self {
        PlayerFlower {
            unlocked: false,
            harvested: 0,
            essence: 0,
            stock: 0,
            level: first_level(),
            buffs: Vec::new(),
        }
    }
}

/// at 那一刻的水量。现在有多少要按恢复速度算，见 [`PlayerState::water_now`]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Water {
    pub amount: i64,
    pub at: Millis,
}

/// 一种花艺：哪个花瓶，三个槽位各插哪种花
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Arrangement {
    pub vase_id: String,
    /// 按槽位排的三种花
    pub flowers: [String; VASE_SLOTS],
}

impl Arrangement {
    pub fn new(vase_id: &str, flowers: [&str; VASE_SLOTS]) -> Self {
        Arrangement {
            vase_id: vase_id.to_owned(),
            flowers: flowers.map(str::to_owned),
        }
    }
}

/// 一个市场位
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum MarketSlot {
    /// 空着
    Empty,
    /// 上架了一组；ready_at 之后算卖出，等玩家来收金币
    Listed {
        arrangement: Arrangement,
        /// 这一组有几个
        qty: i64,
        /// 卖出后给多少金币，上架时定好
        price: i64,
        listed_at: Millis,
        ready_at: Millis,
    },
}

impl MarketSlot {
    /// 什么时候卖出；空位为 None
    pub fn ready_at(&self) -> Option<Millis> {
        match self {
            MarketSlot::Listed { ready_at, .. } => Some(*ready_at),
            MarketSlot::Empty => None,
        }
    }
}

/// 订单要的一种花艺和个数
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderItem {
    pub arrangement: Arrangement,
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
    /// 用花币买下的花瓶（到等级就送的花瓶不记）
    pub vases: BTreeSet<String>,
    /// 库存里的花艺和个数，没有上限；一个也没有的不在这里
    #[serde(with = "arrangement_stock")]
    pub arrangements: BTreeMap<Arrangement, i64>,
    /// 市场位；长度就是已有的位子数
    pub market: Vec<MarketSlot>,
}

/// 花艺库存在 JSON 里写成一个列表：`[{"vase_id": …, "flowers": […], "qty": 3}, …]`
mod arrangement_stock {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::Arrangement;

    #[derive(Serialize, Deserialize)]
    struct Stack<A> {
        #[serde(flatten)]
        arrangement: A,
        qty: i64,
    }

    pub fn serialize<S: Serializer>(
        stock: &BTreeMap<Arrangement, i64>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(
            stock
                .iter()
                .map(|(arrangement, &qty)| Stack { arrangement, qty }),
        )
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<Arrangement, i64>, D::Error> {
        let stacks = Vec::<Stack<Arrangement>>::deserialize(deserializer)?;
        Ok(stacks.into_iter().map(|s| (s.arrangement, s.qty)).collect())
    }
}

impl PlayerState {
    /// 新玩家：开局的金币、花币、地和市场位，水是满的；订单位马上可以出订单（见 [`PlayerState::refresh_orders`]）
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
            vases: BTreeSet::new(),
            arrangements: BTreeMap::new(),
            market: vec![MarketSlot::Empty; rules.market_start_slots],
        }
    }

    /// 仓库里这种花有几朵
    pub fn stock(&self, flower_id: &str) -> i64 {
        self.flowers.get(flower_id).map_or(0, |f| f.stock)
    }

    /// 库存里这种花艺有几个
    pub fn arrangement_stock(&self, arrangement: &Arrangement) -> i64 {
        self.arrangements.get(arrangement).copied().unwrap_or(0)
    }

    /// 从库存里拿走几个花艺；调用前要先查够不够。拿光了就把这一项去掉
    pub(crate) fn take_arrangements(&mut self, arrangement: &Arrangement, qty: i64) {
        if let Some(have) = self.arrangements.get_mut(arrangement) {
            *have -= qty;
            if *have <= 0 {
                self.arrangements.remove(arrangement);
            }
        }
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
