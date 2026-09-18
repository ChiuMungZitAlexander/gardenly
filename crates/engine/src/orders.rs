//! 订单：同时最多 3 张，每张要一两种花艺、每种几个，只用玩家已有的花瓶。
//! 交单从库存扣花艺，拿花币、少量金币和经验；交单或拒绝后这个位置冷却一会儿再来新订单。
//! 订单没有时限，奖励在生成时就定好。

use crate::market::pct_ceil;
use crate::rng::{Rng, pick_between, pick_index, pick_weighted};
use crate::{
    ActionError, Arrangement, Config, FlowerStatus, Millis, Order, OrderItem, OrderSlot,
    PlayerState, Reward, VASE_SLOTS, Vase,
};

/// 一个花瓶现在能出什么订单
struct Choices<'c> {
    vase: &'c Vase,
    /// 每个槽位里玩家现在能种的花
    plantable: [Vec<&'c str>; VASE_SLOTS],
    /// 等级已到、还没用花币解锁的花，和它在第几个槽位
    locked: Vec<(usize, &'c str)>,
}

impl PlayerState {
    /// 冷却到了的订单位补上新订单，返回补了哪几个位。
    /// 没有能用的花瓶时（比如花都下架了）先空着，下次再补。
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

    /// 交单：从库存扣花艺，拿奖励，这个位置开始冷却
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
            .any(|item| self.arrangement_stock(&item.arrangement) < item.qty)
        {
            return Err(ActionError::NotEnoughArrangements);
        }

        let order = order.clone();
        for item in &order.items {
            self.take_arrangements(&item.arrangement, item.qty);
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

    /// 随机一张订单。依次取随机数：
    ///
    /// 1. 按权重定要几种花艺；
    /// 2. 每种花艺：在能用的花瓶里挑一个，三个槽位各在能种的花里挑一朵，再定要几个
    ///    （挑到一样的花艺就把个数加在一起）；
    /// 3. 按 order_locked_pct 的概率，把第一种花艺里的一朵换成还没解锁的花
    ///    （等级已到、能用花币解锁的），这个花瓶没有这样的花就不换。
    ///
    /// 奖励按订单里花艺的总价算：金币、花币、经验各是总价的一个百分比。
    fn generate_order(&self, config: &Config, now: Millis, rng: &mut impl Rng) -> Option<Order> {
        let rules = config.rules();
        let vases: Vec<Choices> = config
            .vases()
            .iter()
            .filter_map(|v| self.choices(config, v, now))
            .collect();
        if vases.is_empty() {
            return None;
        }

        let kinds = pick_weighted(rng, &rules.order_kind_weights) + 1;
        let mut items: Vec<OrderItem> = Vec::with_capacity(kinds);
        let mut first_vase = 0;
        for i in 0..kinds {
            let v = pick_index(rng, vases.len());
            if i == 0 {
                first_vase = v;
            }
            let flowers = std::array::from_fn(|slot| {
                let options = &vases[v].plantable[slot];
                options[pick_index(rng, options.len())].to_owned()
            });
            let qty = pick_between(rng, rules.order_qty_min, rules.order_qty_max);
            let arrangement = Arrangement {
                vase_id: vases[v].vase.id.clone(),
                flowers,
            };
            match items.iter_mut().find(|it| it.arrangement == arrangement) {
                Some(item) => item.qty += qty,
                None => items.push(OrderItem { arrangement, qty }),
            }
        }

        let locked = &vases[first_vase].locked;
        if rng.next_f64() * 100.0 < rules.order_locked_pct as f64 && !locked.is_empty() {
            let (slot, id) = locked[pick_index(rng, locked.len())];
            items[0].arrangement.flowers[slot] = id.to_owned();
        }

        let value: i64 = items
            .iter()
            .map(|it| it.qty * config.arrangement_price(&it.arrangement).unwrap_or(0))
            .sum();
        Some(Order {
            items,
            reward: Reward {
                coins: pct_ceil(value, rules.order_coins_pct),
                flower_coins: pct_ceil(value, rules.order_flower_coins_pct),
                xp: pct_ceil(value, rules.order_xp_pct),
            },
            created_at: now,
        })
    }

    /// 这个花瓶现在能出什么订单；玩家还没有它、或者有槽位一朵能种的花都没有时为 None
    fn choices<'c>(&self, config: &'c Config, vase: &'c Vase, now: Millis) -> Option<Choices<'c>> {
        if !self.has_vase(config, &vase.id) {
            return None;
        }
        let mut plantable: [Vec<&str>; VASE_SLOTS] = Default::default();
        let mut locked = Vec::new();
        for (slot, ids) in vase.slots.iter().enumerate() {
            for id in ids {
                match self.flower_status(config, id, now) {
                    FlowerStatus::Ok => plantable[slot].push(id),
                    FlowerStatus::Purchasable { .. } => locked.push((slot, id.as_str())),
                    _ => {}
                }
            }
        }
        if plantable.iter().any(Vec::is_empty) {
            return None;
        }
        Some(Choices {
            vase,
            plantable,
            locked,
        })
    }
}

fn cooling(config: &Config, now: Millis) -> OrderSlot {
    OrderSlot::Cooling {
        ready_at: now + config.rules().order_cooldown_seconds * 1000,
    }
}
