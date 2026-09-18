//! 市场：一个市场位卖一组一样的花艺，上架后过一段时间卖出，玩家自己来收金币。
//! 中途可以下架，但这一组花艺作废，也不给金币。市场位开局送几个，其余用金币买。

use serde::Serialize;

use crate::{ActionError, Arrangement, Config, MarketSlot, Millis, PlayerState};

/// 收一组卖出的花艺拿到的东西
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Sale {
    pub coins: i64,
    pub xp: i64,
}

/// 下一个能买的市场位
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NextMarketSlot {
    /// 第几个位子（从 1 数）
    pub number: usize,
    /// 要多少金币
    pub cost: i64,
}

impl PlayerState {
    /// 上架一组：从库存扣掉一组的花艺，售价这一刻定好。返回售价
    pub fn market_list(
        &mut self,
        config: &Config,
        slot: usize,
        arrangement: &Arrangement,
        now: Millis,
    ) -> Result<i64, ActionError> {
        match self.market.get(slot) {
            None => return Err(ActionError::NoSuchMarketSlot),
            Some(MarketSlot::Listed { .. }) => return Err(ActionError::MarketSlotBusy),
            Some(MarketSlot::Empty) => {}
        }
        let rules = config.rules();
        let qty = rules.market_group_size;
        if self.arrangement_stock(arrangement) < qty {
            return Err(ActionError::NotEnoughArrangements);
        }
        // 库存里的花艺在配置里找不到（花瓶或花被拿掉了）就卖不了
        let price = config
            .group_price(arrangement)
            .ok_or(ActionError::UnknownVase)?;

        self.take_arrangements(arrangement, qty);
        self.market[slot] = MarketSlot::Listed {
            arrangement: arrangement.clone(),
            qty,
            price,
            listed_at: now,
            ready_at: now + rules.market_sale_seconds * 1000,
        };
        Ok(price)
    }

    /// 收金币：卖出之后才能收，收完位子空出来
    pub fn market_collect(
        &mut self,
        config: &Config,
        slot: usize,
        now: Millis,
    ) -> Result<Sale, ActionError> {
        let (price, ready_at) = self.listed(slot)?;
        if now < ready_at {
            return Err(ActionError::NotSoldYet);
        }
        let sale = Sale {
            coins: price,
            xp: pct_ceil(price, config.rules().market_xp_pct),
        };
        self.market[slot] = MarketSlot::Empty;
        self.coins += sale.coins;
        self.add_xp(config, sale.xp);
        Ok(sale)
    }

    /// 下架还没卖出的一组：花艺作废，不给金币
    pub fn market_cancel(&mut self, slot: usize, now: Millis) -> Result<(), ActionError> {
        let (_, ready_at) = self.listed(slot)?;
        if now >= ready_at {
            return Err(ActionError::AlreadySold);
        }
        self.market[slot] = MarketSlot::Empty;
        Ok(())
    }

    /// 下一个市场位的价格；已经买满时为 None
    pub fn next_market_slot(&self, config: &Config) -> Option<NextMarketSlot> {
        let number = self.market.len() + 1;
        let cost = config.market_slot_cost(number)?;
        Some(NextMarketSlot { number, cost })
    }

    /// 花金币买下一个市场位
    pub fn buy_market_slot(&mut self, config: &Config) -> Result<(), ActionError> {
        let next = self
            .next_market_slot(config)
            .ok_or(ActionError::MarketSlotsMaxed)?;
        if self.coins < next.cost {
            return Err(ActionError::NotEnoughCoins);
        }
        self.coins -= next.cost;
        self.market.push(MarketSlot::Empty);
        Ok(())
    }

    /// 这个位子上架的那一组的售价和卖出时间
    fn listed(&self, slot: usize) -> Result<(i64, Millis), ActionError> {
        match self.market.get(slot) {
            None => Err(ActionError::NoSuchMarketSlot),
            Some(MarketSlot::Empty) => Err(ActionError::MarketSlotEmpty),
            Some(MarketSlot::Listed {
                price, ready_at, ..
            }) => Ok((*price, *ready_at)),
        }
    }
}

/// value × pct%，向上取整
pub(crate) fn pct_ceil(value: i64, pct: i64) -> i64 {
    (value * pct + 99) / 100
}
