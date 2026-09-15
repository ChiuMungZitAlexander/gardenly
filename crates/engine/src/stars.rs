//! 升星：每种花用自己的精华加金币最多升 3 星，每星随机一个带等级的 buff；buff 可以花金币刷新。

use crate::rng::{Rng, pick_index, pick_weighted};
use crate::state::{BUFF_TYPES, MAX_STARS, TIERS};
use crate::{ActionError, Buff, Config, PendingReroll, PlayerState, StarCost};

/// 随机一个 buff：第一次取随机数定类型（三种各 1/3），第二次按权重定等级。
/// 只在不低于 min_tier 的几级里按权重比例抽，刷新时用它保证不会刷出更低的等级。
pub fn roll_buff(weights: &[u32; TIERS], min_tier: u8, rng: &mut impl Rng) -> Buff {
    let kind = BUFF_TYPES[pick_index(rng, BUFF_TYPES.len())];
    let min_tier = min_tier.clamp(1, TIERS as u8);
    let offset = pick_weighted(rng, &weights[usize::from(min_tier) - 1..]);
    Buff {
        kind,
        tier: min_tier + offset as u8,
    }
}

/// 一种花所有 buff 加起来的效果
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BuffTotals {
    /// 每次收获多掉几个精华
    pub essence: i64,
    /// 每次收获多拿几个金币
    pub coins: i64,
    /// 成熟时间缩短百分之几
    pub grow_pct: i64,
}

/// 收获一次得到的东西
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
pub struct Yield {
    /// 进仓库几朵
    pub qty: i64,
    pub coins: i64,
    pub essence: i64,
    pub xp: i64,
}

impl PlayerState {
    /// 这种花现在所有 buff 加起来；配置里没有这种花时全是 0
    pub fn buff_totals(&self, config: &Config, flower_id: &str) -> BuffTotals {
        let mut totals = BuffTotals::default();
        let Some(f) = config.flower(flower_id) else {
            return totals;
        };
        for b in self.buffs(flower_id) {
            let value = f.buffs.of(b.kind)[usize::from(b.tier) - 1];
            match b.kind {
                crate::BuffType::Essence => totals.essence += value,
                crate::BuffType::Coins => totals.coins += value,
                crate::BuffType::Grow => totals.grow_pct += value,
            }
        }
        totals
    }

    /// 现在浇水的话这种花要长多久（毫秒，已算上时间 buff）
    pub fn grow_ms(&self, config: &Config, flower_id: &str) -> i64 {
        let Some(f) = config.flower(flower_id) else {
            return 0;
        };
        // 秒 × 1000 × (100 − 百分比) / 100，正好是整数
        f.grow_seconds * 10 * (100 - self.buff_totals(config, flower_id).grow_pct)
    }

    /// 现在收获一次这种花能得到多少（已算上金币、精华 buff）
    pub fn harvest_yield(&self, config: &Config, flower_id: &str) -> Yield {
        let Some(f) = config.flower(flower_id) else {
            return Yield::default();
        };
        let t = self.buff_totals(config, flower_id);
        Yield {
            qty: f.harvest_qty,
            coins: f.harvest_coins + t.coins,
            essence: f.essence + t.essence,
            xp: f.xp,
        }
    }

    /// 升下一星要多少；已满星或没有这种花时为 None
    pub fn next_star_cost(&self, config: &Config, flower_id: &str) -> Option<StarCost> {
        let f = config.flower(flower_id)?;
        f.stars.get(self.buffs(flower_id).len()).copied()
    }

    /// 用本花精华和金币升一星，随机得到一个 buff
    pub fn star_up(
        &mut self,
        config: &Config,
        flower_id: &str,
        rng: &mut impl Rng,
    ) -> Result<Buff, ActionError> {
        if config.flower(flower_id).is_none() {
            return Err(ActionError::UnknownFlower);
        }
        self.check_star_level(config)?;
        let cost = self
            .next_star_cost(config, flower_id)
            .ok_or(ActionError::MaxStars)?;
        if self.essence(flower_id) < cost.essence {
            return Err(ActionError::NotEnoughEssence);
        }
        if self.coins < cost.coins {
            return Err(ActionError::NotEnoughCoins);
        }

        self.coins -= cost.coins;
        let buff = roll_buff(&config.rules().tier_weights, 1, rng);
        let pf = self.flower_mut(flower_id);
        pf.essence -= cost.essence;
        pf.buffs.push(buff);
        debug_assert!(pf.buffs.len() <= MAX_STARS);
        Ok(buff)
    }

    /// 花金币刷新一个星位：刷出来的等级不低于原来的，先放着等玩家决定换不换
    pub fn reroll(
        &mut self,
        config: &Config,
        flower_id: &str,
        slot: usize,
        rng: &mut impl Rng,
    ) -> Result<Buff, ActionError> {
        let f = config.flower(flower_id).ok_or(ActionError::UnknownFlower)?;
        self.check_star_level(config)?;
        if self.pending_reroll.is_some() {
            return Err(ActionError::RerollPending);
        }
        let current = *self
            .buffs(flower_id)
            .get(slot)
            .ok_or(ActionError::NoBuffInSlot)?;
        if self.coins < f.reroll_cost {
            return Err(ActionError::NotEnoughCoins);
        }

        self.coins -= f.reroll_cost;
        let buff = roll_buff(&config.rules().tier_weights, current.tier, rng);
        self.pending_reroll = Some(PendingReroll {
            flower_id: flower_id.to_owned(),
            slot,
            buff,
        });
        Ok(buff)
    }

    /// 换上刷出来的 buff（replace 为 true），或者保留原来的；两种都会清掉候选
    pub fn resolve_reroll(&mut self, replace: bool) -> Result<(), ActionError> {
        let p = self
            .pending_reroll
            .take()
            .ok_or(ActionError::NoPendingReroll)?;
        if replace
            && let Some(slot) = self
                .flowers
                .get_mut(&p.flower_id)
                .and_then(|f| f.buffs.get_mut(p.slot))
        {
            *slot = p.buff;
        }
        Ok(())
    }

    fn check_star_level(&self, config: &Config) -> Result<(), ActionError> {
        let level = config.rules().star_level;
        if self.level < level {
            return Err(ActionError::StarsLocked { level });
        }
        Ok(())
    }
}
