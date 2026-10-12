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
    /// 已经成熟了（铲除只管没成熟的，成熟的去收获）
    AlreadyRipe,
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
    /// 玩家等级不够，还不能给花升级；level 是开放的等级
    UpgradesLocked {
        level: i64,
    },
    MaxFlowerLevel,
    NoBuffInSlot,
    RerollPending,
    NoPendingReroll,
    NoSuchOrderSlot,
    OrderCoolingDown,
    UnknownVase,
    /// 等级不够拿这个花瓶；level 是要求的等级
    VaseLocked {
        level: i64,
    },
    /// 等级够了，还要花花币买这个花瓶
    VaseNotBought,
    VaseAlreadyOwned,
    /// 这种花要先有能插它的花瓶
    FlowerNeedsVase,
    /// 这朵花不能插在这个槽位
    WrongFlowerForSlot,
    BadQuantity,
    NotEnoughArrangements,
    NoSuchMarketSlot,
    MarketSlotBusy,
    MarketSlotEmpty,
    NotSoldYet,
    AlreadySold,
    MarketSlotsMaxed,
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
            ActionError::AlreadyRipe => "already_ripe",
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
            ActionError::UpgradesLocked { .. } => "upgrades_locked",
            ActionError::MaxFlowerLevel => "max_flower_level",
            ActionError::NoBuffInSlot => "no_buff_in_slot",
            ActionError::RerollPending => "reroll_pending",
            ActionError::NoPendingReroll => "no_pending_reroll",
            ActionError::NoSuchOrderSlot => "no_such_order_slot",
            ActionError::OrderCoolingDown => "order_cooling_down",
            ActionError::UnknownVase => "unknown_vase",
            ActionError::VaseLocked { .. } => "vase_locked",
            ActionError::VaseNotBought => "vase_not_bought",
            ActionError::VaseAlreadyOwned => "vase_already_owned",
            ActionError::FlowerNeedsVase => "flower_needs_vase",
            ActionError::WrongFlowerForSlot => "wrong_flower_for_slot",
            ActionError::BadQuantity => "bad_quantity",
            ActionError::NotEnoughArrangements => "not_enough_arrangements",
            ActionError::NoSuchMarketSlot => "no_such_market_slot",
            ActionError::MarketSlotBusy => "market_slot_busy",
            ActionError::MarketSlotEmpty => "market_slot_empty",
            ActionError::NotSoldYet => "not_sold_yet",
            ActionError::AlreadySold => "already_sold",
            ActionError::MarketSlotsMaxed => "market_slots_maxed",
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
            ActionError::AlreadyRipe => "已经成熟了，收获就好",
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
            ActionError::UpgradesLocked { level } => {
                return write!(f, "{level} 级开放给花升级");
            }
            ActionError::MaxFlowerLevel => "这种花已经满级了",
            ActionError::NoBuffInSlot => "这个星位还没有 buff",
            ActionError::RerollPending => "先决定上一次刷新的结果",
            ActionError::NoPendingReroll => "没有待选的 buff",
            ActionError::NoSuchOrderSlot => "没有这个订单位",
            ActionError::OrderCoolingDown => "新订单还没来",
            ActionError::UnknownVase => "没有这个花瓶",
            ActionError::VaseLocked { level } => return write!(f, "{level} 级才能拿到这个花瓶"),
            ActionError::VaseNotBought => "还没有这个花瓶",
            ActionError::VaseAlreadyOwned => "已经有这个花瓶了",
            ActionError::FlowerNeedsVase => "先要有能插这种花的花瓶",
            ActionError::WrongFlowerForSlot => "这朵花不能插在这个位置",
            ActionError::BadQuantity => "数量不对",
            ActionError::NotEnoughArrangements => "花艺不够",
            ActionError::NoSuchMarketSlot => "没有这个市场位",
            ActionError::MarketSlotBusy => "这个市场位已经有东西在卖",
            ActionError::MarketSlotEmpty => "这个市场位是空的",
            ActionError::NotSoldYet => "还没卖出",
            ActionError::AlreadySold => "已经卖出了，收金币就行",
            ActionError::MarketSlotsMaxed => "市场位已经买满了",
        };
        f.write_str(msg)
    }
}

impl std::error::Error for ActionError {}
