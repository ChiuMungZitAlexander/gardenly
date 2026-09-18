//! 花瓶和插花：一个花瓶加三个槽位各一朵花，插成一个花艺放进库存。
//! 花艺没有库存上限，也不能拆回花；之后拿去市场成组地卖，或者交订单。

use crate::{ActionError, Arrangement, Config, PlayerState};

/// 一个花瓶玩家现在能不能用
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaseStatus {
    /// 已经有了
    Ok,
    /// 等级不够；level 是要求的等级
    Locked { level: i64 },
    /// 等级够了，还要花 cost 花币买
    Purchasable { cost: i64 },
    /// 配置里没有
    Unknown,
}

impl PlayerState {
    pub fn vase_status(&self, config: &Config, vase_id: &str) -> VaseStatus {
        let Some(v) = config.vase(vase_id) else {
            return VaseStatus::Unknown;
        };
        if self.vases.contains(vase_id) {
            return VaseStatus::Ok;
        }
        if self.level < v.unlock_level {
            return VaseStatus::Locked {
                level: v.unlock_level,
            };
        }
        if v.unlock_cost > 0 {
            return VaseStatus::Purchasable {
                cost: v.unlock_cost,
            };
        }
        VaseStatus::Ok
    }

    /// 有没有这个花瓶：买下的，或者到等级就送的
    pub fn has_vase(&self, config: &Config, vase_id: &str) -> bool {
        self.vase_status(config, vase_id) == VaseStatus::Ok
    }

    /// 花花币买一个花瓶（要先到它的等级）
    pub fn unlock_vase(&mut self, config: &Config, vase_id: &str) -> Result<(), ActionError> {
        let cost = match self.vase_status(config, vase_id) {
            VaseStatus::Purchasable { cost } => cost,
            VaseStatus::Ok => return Err(ActionError::VaseAlreadyOwned),
            VaseStatus::Locked { level } => return Err(ActionError::VaseLocked { level }),
            VaseStatus::Unknown => return Err(ActionError::UnknownVase),
        };
        if self.flower_coins < cost {
            return Err(ActionError::NotEnoughFlowerCoins);
        }
        self.flower_coins -= cost;
        self.vases.insert(vase_id.to_owned());
        Ok(())
    }

    /// 仓库里的花现在够插几个这种花艺；花瓶还没有、或者花和槽位对不上时是 0
    pub fn can_arrange(&self, config: &Config, arrangement: &Arrangement) -> i64 {
        if self.check_arrangement(config, arrangement).is_err() {
            return 0;
        }
        arrangement
            .flowers
            .iter()
            .map(|id| self.stock(id))
            .min()
            .unwrap_or(0)
    }

    /// 插花：每个花艺用掉三种花各一朵，放进花艺库存
    pub fn arrange(
        &mut self,
        config: &Config,
        arrangement: &Arrangement,
        qty: i64,
    ) -> Result<(), ActionError> {
        self.check_arrangement(config, arrangement)?;
        if qty < 1 {
            return Err(ActionError::BadQuantity);
        }
        if arrangement.flowers.iter().any(|id| self.stock(id) < qty) {
            return Err(ActionError::NotEnoughStock);
        }

        for id in &arrangement.flowers {
            self.flower_mut(id).stock -= qty;
        }
        *self.arrangements.entry(arrangement.clone()).or_default() += qty;
        Ok(())
    }

    /// 花瓶要有，三朵花要各自属于对应的槽位
    fn check_arrangement(
        &self,
        config: &Config,
        arrangement: &Arrangement,
    ) -> Result<(), ActionError> {
        let vase = config
            .vase(&arrangement.vase_id)
            .ok_or(ActionError::UnknownVase)?;
        match self.vase_status(config, &vase.id) {
            VaseStatus::Ok => {}
            VaseStatus::Locked { level } => return Err(ActionError::VaseLocked { level }),
            VaseStatus::Purchasable { .. } => return Err(ActionError::VaseNotBought),
            VaseStatus::Unknown => return Err(ActionError::UnknownVase),
        }
        let fits = vase
            .slots
            .iter()
            .zip(&arrangement.flowers)
            .all(|(slot, id)| slot.contains(id));
        if !fits {
            return Err(ActionError::WrongFlowerForSlot);
        }
        Ok(())
    }
}
