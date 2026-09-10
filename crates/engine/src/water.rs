//! 水：有上限，按时间自动恢复，浇水时扣。
//!
//! 库里只存某一刻的水量（[`Water`]），不随时间写库；现在有多少水、下一滴什么时候到，
//! 都按恢复速度现算。水满的时候不攒恢复进度。

use crate::{ActionError, Config, Millis, PlayerState, Water};

impl PlayerState {
    /// 现在有多少水
    pub fn water_now(&self, config: &Config, now: Millis) -> i64 {
        self.settled_water(config, now).amount
    }

    /// 下一滴水什么时候到；水满时为 None
    pub fn next_water_at(&self, config: &Config, now: Millis) -> Option<Millis> {
        let w = self.settled_water(config, now);
        (w.amount < config.rules().water_max).then(|| w.at + regen_ms(config))
    }

    /// 扣水；不够就什么也不动
    pub(crate) fn spend_water(
        &mut self,
        config: &Config,
        amount: i64,
        now: Millis,
    ) -> Result<(), ActionError> {
        let mut w = self.settled_water(config, now);
        if w.amount < amount {
            return Err(ActionError::NotEnoughWater);
        }
        w.amount -= amount;
        self.water = w;
        Ok(())
    }

    /// 把恢复的水算进去：amount 是 now 的水量，at 是恢复进度的起点
    fn settled_water(&self, config: &Config, now: Millis) -> Water {
        let max = config.rules().water_max;
        let regen = regen_ms(config);
        let w = self.water;
        // 满了（包括调低上限后超出的部分）不攒进度，也不扣掉多出来的水
        if w.amount >= max {
            return Water {
                amount: w.amount,
                at: now,
            };
        }
        let drops = (now - w.at).max(0) / regen;
        if w.amount + drops >= max {
            Water {
                amount: max,
                at: now,
            }
        } else {
            Water {
                amount: w.amount + drops,
                at: w.at + drops * regen,
            }
        }
    }
}

fn regen_ms(config: &Config) -> i64 {
    config.rules().water_regen_seconds * 1000
}
