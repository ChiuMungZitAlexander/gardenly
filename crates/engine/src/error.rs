use std::fmt;

/// 操作被拒绝的原因。[`ActionError::code`] 是给客户端认的固定英文，
/// Display 是中文提示；以后做多语言时客户端按 code 翻译。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionError {
    NoSuchPlot,
    PlotNotEmpty,
    PlotEmpty,
    AlreadyWatered,
    NotWatered,
    NotGrown,
    UnknownFlower,
    /// 等级不够；level 是要求的等级
    FlowerLocked {
        level: i64,
    },
    /// 等级够了，还要花花币解锁
    FlowerNotUnlocked,
    FlowerUpcoming,
    FlowerEnded,
    AlreadyUnlocked,
    NotEnoughCoins,
    NotEnoughFlowerCoins,
    NotEnoughWater,
    NotEnoughEssence,
    NotEnoughStock,
    PlotsMaxed,
    /// 等级不够升星；level 是开放升星的等级
    StarsLocked {
        level: i64,
    },
    MaxStars,
    NoBuffInSlot,
    RerollPending,
    NoPendingReroll,
    NoSuchOrderSlot,
    OrderCoolingDown,
}

impl ActionError {
    pub fn code(&self) -> &'static str {
        match self {
            ActionError::NoSuchPlot => "no_such_plot",
            ActionError::PlotNotEmpty => "plot_not_empty",
            ActionError::PlotEmpty => "plot_empty",
            ActionError::AlreadyWatered => "already_watered",
            ActionError::NotWatered => "not_watered",
            ActionError::NotGrown => "not_grown",
            ActionError::UnknownFlower => "unknown_flower",
            ActionError::FlowerLocked { .. } => "flower_locked",
            ActionError::FlowerNotUnlocked => "flower_not_unlocked",
            ActionError::FlowerUpcoming => "flower_upcoming",
            ActionError::FlowerEnded => "flower_ended",
            ActionError::AlreadyUnlocked => "already_unlocked",
            ActionError::NotEnoughCoins => "not_enough_coins",
            ActionError::NotEnoughFlowerCoins => "not_enough_flower_coins",
            ActionError::NotEnoughWater => "not_enough_water",
            ActionError::NotEnoughEssence => "not_enough_essence",
            ActionError::NotEnoughStock => "not_enough_stock",
            ActionError::PlotsMaxed => "plots_maxed",
            ActionError::StarsLocked { .. } => "stars_locked",
            ActionError::MaxStars => "max_stars",
            ActionError::NoBuffInSlot => "no_buff_in_slot",
            ActionError::RerollPending => "reroll_pending",
            ActionError::NoPendingReroll => "no_pending_reroll",
            ActionError::NoSuchOrderSlot => "no_such_order_slot",
            ActionError::OrderCoolingDown => "order_cooling_down",
        }
    }
}

impl fmt::Display for ActionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            ActionError::NoSuchPlot => "没有这块地",
            ActionError::PlotNotEmpty => "这块地已经种了",
            ActionError::PlotEmpty => "这块地是空的",
            ActionError::AlreadyWatered => "已经浇过水了",
            ActionError::NotWatered => "还没浇水",
            ActionError::NotGrown => "还没成熟",
            ActionError::UnknownFlower => "没有这种花",
            ActionError::FlowerLocked { level } => return write!(f, "{level} 级才能种"),
            ActionError::FlowerNotUnlocked => "还没解锁",
            ActionError::FlowerUpcoming => "还没上线",
            ActionError::FlowerEnded => "已经下架",
            ActionError::AlreadyUnlocked => "已经解锁了",
            ActionError::NotEnoughCoins => "金币不够",
            ActionError::NotEnoughFlowerCoins => "花币不够",
            ActionError::NotEnoughWater => "水不够",
            ActionError::NotEnoughEssence => "精华不够",
            ActionError::NotEnoughStock => "仓库里的花不够",
            ActionError::PlotsMaxed => "土地已经买满了",
            ActionError::StarsLocked { level } => return write!(f, "{level} 级开放升星"),
            ActionError::MaxStars => "已经满星了",
            ActionError::NoBuffInSlot => "这个星位还没有 buff",
            ActionError::RerollPending => "先决定上一次刷新的结果",
            ActionError::NoPendingReroll => "没有待选的 buff",
            ActionError::NoSuchOrderSlot => "没有这个订单位",
            ActionError::OrderCoolingDown => "新订单还没来",
        };
        f.write_str(msg)
    }
}

impl std::error::Error for ActionError {}
