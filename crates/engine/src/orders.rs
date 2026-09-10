//! 订单：同时最多 3 张，每张要 1 到 3 种花，只用玩家现在能种的花。
//! 交单从仓库扣花，拿金币、花币和经验；交单或拒绝后这个位置冷却一会儿再来新订单。
//! 订单没有时限，奖励在生成时就定好。

use crate::rng::{Rng, pick_between, pick_index, pick_weighted};
use crate::{
    ActionError, Config, FlowerStatus, Millis, Order, OrderItem, OrderSlot, PlayerState, Reward,
};

impl PlayerState {
    /// 冷却到了的订单位补上新订单，返回补了哪几个位。
    /// 没有能种的花时（比如所有花都下架了）先空着，下次再补。
    pub fn refresh_orders(
        &mut self,
        config: &Config,
        now: Millis,
        rng: &mut impl Rng,
    ) -> Vec<usize> {
        let mut filled = Vec::new();
        for slot in 0..self.orders.len() {
            let ready =
                matches!(self.orders[slot], OrderSlot::Cooling { ready_at } if ready_at <= now);
            if !ready {
                continue;
            }
            if let Some(order) = self.generate_order(config, now, rng) {
                self.orders[slot] = OrderSlot::Open(order);
                filled.push(slot);
            }
        }
        filled
    }

    /// 最早什么时候有订单位冷却结束；服务端按这个时间去补订单、推送给客户端
    pub fn next_order_at(&self) -> Option<Millis> {
        self.orders
            .iter()
            .filter_map(|o| match o {
                OrderSlot::Cooling { ready_at } => Some(*ready_at),
                OrderSlot::Open(_) => None,
            })
            .min()
    }

    /// 交单：从仓库扣花，拿奖励，这个位置开始冷却
    pub fn complete_order(
        &mut self,
        config: &Config,
        slot: usize,
        now: Millis,
    ) -> Result<Reward, ActionError> {
        let order = self.open_order(slot)?;
        if order
            .items
            .iter()
            .any(|item| self.stock(&item.flower_id) < item.qty)
        {
            return Err(ActionError::NotEnoughStock);
        }

        let order = order.clone();
        for item in &order.items {
            self.flower_mut(&item.flower_id).stock -= item.qty;
        }
        self.coins += order.reward.coins;
        self.flower_coins += order.reward.flower_coins;
        self.add_xp(config, order.reward.xp);
        self.orders[slot] = cooling(config, now);
        Ok(order.reward)
    }

    /// 拒绝订单：什么也不给，这个位置开始冷却
    pub fn reject_order(
        &mut self,
        config: &Config,
        slot: usize,
        now: Millis,
    ) -> Result<(), ActionError> {
        self.open_order(slot)?;
        self.orders[slot] = cooling(config, now);
        Ok(())
    }

    fn open_order(&self, slot: usize) -> Result<&Order, ActionError> {
        match self.orders.get(slot) {
            None => Err(ActionError::NoSuchOrderSlot),
            Some(OrderSlot::Cooling { .. }) => Err(ActionError::OrderCoolingDown),
            Some(OrderSlot::Open(order)) => Ok(order),
        }
    }

    /// 随机一张订单：先按权重定要几种花，再从能种的花里不重复地挑，
    /// 每种要 order_harvests_min 到 order_harvests_max 次收获的量。
    /// 金币是每朵的 order_price 加起来，花币和经验按金币的百分比给。
    fn generate_order(&self, config: &Config, now: Millis, rng: &mut impl Rng) -> Option<Order> {
        let rules = config.rules();
        let candidates: Vec<_> = config
            .flowers()
            .iter()
            .filter(|f| self.flower_status(config, &f.id, now) == FlowerStatus::Ok)
            .collect();
        if candidates.is_empty() {
            return None;
        }

        let kinds = (pick_weighted(rng, &rules.order_kind_weights) + 1).min(candidates.len());
        let mut pool: Vec<usize> = (0..candidates.len()).collect();
        let mut picked: Vec<usize> = (0..kinds)
            .map(|_| pool.swap_remove(pick_index(rng, pool.len())))
            .collect();
        // 按配置里的顺序排，客户端显示稳定
        picked.sort_unstable();

        let mut items = Vec::with_capacity(kinds);
        let mut coins = 0;
        for f in picked.into_iter().map(|i| candidates[i]) {
            let harvests = pick_between(rng, rules.order_harvests_min, rules.order_harvests_max);
            let qty = harvests * f.harvest_qty;
            coins += qty * f.order_price;
            items.push(OrderItem {
                flower_id: f.id.clone(),
                qty,
            });
        }
        Some(Order {
            items,
            reward: Reward {
                coins,
                flower_coins: pct_ceil(coins, rules.order_flower_coins_pct),
                xp: pct_ceil(coins, rules.order_xp_pct),
            },
            created_at: now,
        })
    }
}

fn cooling(config: &Config, now: Millis) -> OrderSlot {
    OrderSlot::Cooling {
        ready_at: now + config.rules().order_cooldown_seconds * 1000,
    }
}

/// value × pct%，向上取整
fn pct_ceil(value: i64, pct: i64) -> i64 {
    (value * pct + 99) / 100
}
