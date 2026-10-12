//! 地块：播种 → 浇水 → 成熟 → 收获，没浇水之前可以铲掉；还有解锁花和买地。
//! 一种花要先有能插它的花瓶才能种（见 [`crate::VaseStatus`]）。

use crate::{ActionError, Config, Millis, PlayerState, Plot, Yield};

/// 一种花现在能不能种
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowerStatus {
    /// 能种
    Ok,
    /// 等级不够；level 是要求的等级
    Locked { level: i64 },
    /// 等级够了，还要花 cost 花币解锁
    Purchasable { cost: i64 },
    /// 还没上线
    Upcoming,
    /// 已经下架
    Ended,
    /// 能插这种花的花瓶，玩家一个都还没有
    NeedsVase,
    /// 配置里没有
    Unknown,
}

impl FlowerStatus {
    fn into_result(self) -> Result<(), ActionError> {
        match self {
            FlowerStatus::Ok => Ok(()),
            FlowerStatus::Locked { level } => Err(ActionError::FlowerLocked { level }),
            FlowerStatus::Purchasable { .. } => Err(ActionError::FlowerNotUnlocked),
            FlowerStatus::Upcoming => Err(ActionError::FlowerUpcoming),
            FlowerStatus::Ended => Err(ActionError::FlowerEnded),
            FlowerStatus::NeedsVase => Err(ActionError::FlowerNeedsVase),
            FlowerStatus::Unknown => Err(ActionError::UnknownFlower),
        }
    }
}

/// 下一块能买的地
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NextPlot {
    /// 第几块地（从 1 数）
    pub number: usize,
    /// 要多少金币
    pub cost: i64,
}

impl PlayerState {
    pub fn flower_status(&self, config: &Config, flower_id: &str, now: Millis) -> FlowerStatus {
        let Some(f) = config.flower(flower_id) else {
            return FlowerStatus::Unknown;
        };
        if now < f.available_from {
            return FlowerStatus::Upcoming;
        }
        if f.available_until.is_some_and(|until| now >= until) {
            return FlowerStatus::Ended;
        }
        // 哪个花瓶都不收的花（配置里留下的旧花）也算在这里：种了也没处用
        if !config
            .vases_with(flower_id)
            .any(|v| self.has_vase(config, &v.id))
        {
            return FlowerStatus::NeedsVase;
        }
        if self.level < f.unlock_level {
            return FlowerStatus::Locked {
                level: f.unlock_level,
            };
        }
        let unlocked = self.flowers.get(flower_id).is_some_and(|pf| pf.unlocked);
        if f.unlock_cost > 0 && !unlocked {
            return FlowerStatus::Purchasable {
                cost: f.unlock_cost,
            };
        }
        FlowerStatus::Ok
    }

    /// 在空地上播种。种子不要钱，能种的花随便种。
    pub fn plant(
        &mut self,
        config: &Config,
        plot: usize,
        flower_id: &str,
        now: Millis,
    ) -> Result<(), ActionError> {
        match self.plots.get(plot) {
            None => return Err(ActionError::NoSuchPlot),
            Some(Plot::Empty) => {}
            Some(_) => return Err(ActionError::PlotNotEmpty),
        }
        self.flower_status(config, flower_id, now).into_result()?;

        self.plots[plot] = Plot::Planted {
            flower_id: flower_id.to_owned(),
            planted_at: now,
        };
        Ok(())
    }

    /// 铲除：把种了花的地清回空地。没浇水的、正在长的都能铲；已经成熟的不能铲，去收获。
    /// 什么也不退：种子不要钱，浇下去的水也不还
    pub fn clear_plot(&mut self, plot: usize, now: Millis) -> Result<(), ActionError> {
        let p = self.plots.get(plot).ok_or(ActionError::NoSuchPlot)?;
        if matches!(p, Plot::Empty) {
            return Err(ActionError::PlotEmpty);
        }
        if p.ready_at().is_some_and(|ready_at| now >= ready_at) {
            return Err(ActionError::AlreadyRipe);
        }
        self.plots[plot] = Plot::Empty;
        Ok(())
    }

    /// 给播了种的地浇水，开始计时；成熟时间按现在的时间 buff 算好，之后不再变
    pub fn water_plot(
        &mut self,
        config: &Config,
        plot: usize,
        now: Millis,
    ) -> Result<(), ActionError> {
        let (flower_id, planted_at) = match self.plots.get(plot) {
            None => return Err(ActionError::NoSuchPlot),
            Some(Plot::Empty) => return Err(ActionError::PlotEmpty),
            Some(Plot::Growing { .. }) => return Err(ActionError::AlreadyWatered),
            Some(Plot::Planted {
                flower_id,
                planted_at,
            }) => (flower_id.clone(), *planted_at),
        };
        if config.flower(&flower_id).is_none() {
            return Err(ActionError::UnknownFlower);
        }
        self.spend_water(config, config.rules().water_per_plot, now)?;

        let grow_ms = self.grow_ms(config, &flower_id);
        self.plots[plot] = Plot::Growing {
            flower_id,
            planted_at,
            watered_at: now,
            grow_ms,
        };
        Ok(())
    }

    /// 收获成熟的花：花进仓库，拿精华、金币和经验，地变回空地。
    /// 花数、金币和精华按收获这一刻的 buff 算。
    pub fn harvest(
        &mut self,
        config: &Config,
        plot: usize,
        now: Millis,
    ) -> Result<Yield, ActionError> {
        let p = self.plots.get(plot).ok_or(ActionError::NoSuchPlot)?;
        let flower_id = p.flower_id().ok_or(ActionError::PlotEmpty)?.to_owned();
        if config.flower(&flower_id).is_none() {
            // 配置里已经没有的花：清掉这块地，什么也不给
            self.plots[plot] = Plot::Empty;
            return Ok(Yield::default());
        }
        let ready_at = p.ready_at().ok_or(ActionError::NotWatered)?;
        if now < ready_at {
            return Err(ActionError::NotGrown);
        }

        let got = self.harvest_yield(config, &flower_id);
        self.plots[plot] = Plot::Empty;
        self.coins += got.coins;
        let pf = self.flower_mut(&flower_id);
        pf.stock += got.qty;
        pf.essence += got.essence;
        pf.harvested += 1;
        self.add_xp(config, got.xp);
        Ok(got)
    }

    /// 花花币解锁一种花（要先到它的解锁等级）
    pub fn unlock_flower(
        &mut self,
        config: &Config,
        flower_id: &str,
        now: Millis,
    ) -> Result<(), ActionError> {
        let cost = match self.flower_status(config, flower_id, now) {
            FlowerStatus::Purchasable { cost } => cost,
            FlowerStatus::Ok => return Err(ActionError::AlreadyUnlocked),
            other => return other.into_result(),
        };
        if self.flower_coins < cost {
            return Err(ActionError::NotEnoughFlowerCoins);
        }
        self.flower_coins -= cost;
        self.flower_mut(flower_id).unlocked = true;
        Ok(())
    }

    /// 下一块地的价格；地已经买满时为 None
    pub fn next_plot(&self, config: &Config) -> Option<NextPlot> {
        if self.plots.len() >= config.rules().max_plots {
            return None;
        }
        let number = self.plots.len() + 1;
        let cost = config.plot_cost(number)?;
        Some(NextPlot { number, cost })
    }

    /// 花金币买下一块地
    pub fn buy_plot(&mut self, config: &Config) -> Result<(), ActionError> {
        let next = self.next_plot(config).ok_or(ActionError::PlotsMaxed)?;
        if self.coins < next.cost {
            return Err(ActionError::NotEnoughCoins);
        }
        self.coins -= next.cost;
        self.plots.push(Plot::Empty);
        Ok(())
    }
}
