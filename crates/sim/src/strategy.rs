//! 模拟玩家和机器人共用的玩法策略：看着存档决定下一步做什么。
//!
//! 每次只给一步（[`next_action`]），调用方执行完拿到新存档再问下一步，直到没事可做。
//! 策略是贪心的，按这个顺序：
//!
//! 1. 收获熟了的花
//! 2. 有刷新出来的 buff 就决定换不换（等级更高才换）
//! 3. 仓库够的订单马上交
//! 4. 花币够就解锁最便宜的花
//! 5. 20 级以后，精华和金币够就升星
//! 6. 金币够就买下一块地
//! 7. 地买满以后，金币多就刷新最差的 buff
//! 8. 给播了种的地浇水
//! 9. 有水就在空地上播种：先种订单缺的花，再种库存最少的花
//!
//! 订单从不拒绝：订单只用已解锁的花，慢一点总能交上。订单在已解锁的花里平均地挑，
//! 所以每种花的库存都备一点，新订单来了多半能马上交。

use std::collections::HashMap;

use engine::{Config, Flower, FlowerStatus, Millis, OrderSlot, PlayerState, Plot};

/// 策略要做的一步，和客户端能发的操作一一对应
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Harvest { plot: usize },
    ResolveReroll { replace: bool },
    CompleteOrder { slot: usize },
    UnlockFlower { flower_id: String },
    StarUp { flower_id: String },
    BuyPlot,
    Reroll { flower_id: String, slot: usize },
    Water { plot: usize },
    Plant { plot: usize, flower_id: String },
}

/// 刷新时金币至少要有刷新价的这么多倍才刷，免得把钱花光
const REROLL_RESERVE: i64 = 5;

/// 下一步做什么；没有要做的就是 None。
/// `next_visit` 是下次上线的时间，用来挑在那之前能熟、又最划算的花。
pub fn next_action(
    state: &PlayerState,
    config: &Config,
    now: Millis,
    next_visit: Millis,
) -> Option<Action> {
    let rules = config.rules();

    if let Some(plot) = state
        .plots
        .iter()
        .position(|p| p.ready_at().is_some_and(|at| at <= now))
    {
        return Some(Action::Harvest { plot });
    }

    if let Some(p) = &state.pending_reroll {
        let current = state.buffs(&p.flower_id).get(p.slot).map_or(0, |b| b.tier);
        return Some(Action::ResolveReroll {
            replace: p.buff.tier > current,
        });
    }

    for (slot, order) in state.orders.iter().enumerate() {
        if let OrderSlot::Open(order) = order
            && order
                .items
                .iter()
                .all(|it| state.stock(&it.flower_id) >= it.qty)
        {
            return Some(Action::CompleteOrder { slot });
        }
    }

    let cheapest = config
        .flowers()
        .iter()
        .filter_map(|f| match state.flower_status(config, &f.id, now) {
            FlowerStatus::Purchasable { cost } if cost <= state.flower_coins => Some((cost, f)),
            _ => None,
        })
        .min_by_key(|(cost, _)| *cost);
    if let Some((_, f)) = cheapest {
        return Some(Action::UnlockFlower {
            flower_id: f.id.clone(),
        });
    }

    if state.level >= rules.star_level {
        for f in config.flowers() {
            if let Some(cost) = state.next_star_cost(config, &f.id)
                && state.essence(&f.id) >= cost.essence
                && state.coins >= cost.coins
            {
                return Some(Action::StarUp {
                    flower_id: f.id.clone(),
                });
            }
        }
    }

    match state.next_plot(config) {
        Some(next) if state.coins >= next.cost => return Some(Action::BuyPlot),
        Some(_) => {}
        None => {
            if let Some(action) = reroll(state, config) {
                return Some(action);
            }
        }
    }

    if state.water_now(config, now) >= rules.water_per_plot {
        if let Some(plot) = state
            .plots
            .iter()
            .position(|p| matches!(p, Plot::Planted { .. }))
        {
            return Some(Action::Water { plot });
        }
        if let Some(plot) = state.plots.iter().position(|p| matches!(p, Plot::Empty))
            && let Some(f) = choose_flower(state, config, now, next_visit)
        {
            return Some(Action::Plant {
                plot,
                flower_id: f.id.clone(),
            });
        }
    }
    None
}

/// 地买满以后，金币富余时刷新等级最低的 buff
fn reroll(state: &PlayerState, config: &Config) -> Option<Action> {
    if state.level < config.rules().star_level {
        return None;
    }
    let (f, slot, _) = config
        .flowers()
        .iter()
        .filter(|f| state.coins >= f.reroll_cost * REROLL_RESERVE)
        .flat_map(|f| {
            state
                .buffs(&f.id)
                .iter()
                .enumerate()
                .map(move |(slot, b)| (f, slot, b.tier))
        })
        .filter(|&(_, _, tier)| usize::from(tier) < engine::TIERS)
        .min_by_key(|&(_, _, tier)| tier)?;
    Some(Action::Reroll {
        flower_id: f.id.clone(),
        slot,
    })
}

/// 空地上种什么：先种订单还缺的花，再种库存（加上地里的）最少的花；
/// 一样少就挑在下次上线前能熟、又最划算的
pub fn choose_flower<'c>(
    state: &PlayerState,
    config: &'c Config,
    now: Millis,
    next_visit: Millis,
) -> Option<&'c Flower> {
    let plantable: Vec<&Flower> = config
        .available_flowers(now)
        .filter(|f| state.flower_status(config, &f.id, now) == FlowerStatus::Ok)
        .collect();
    if plantable.is_empty() {
        return None;
    }

    // 仓库里的加上地里还没收的
    let mut have: HashMap<&str, i64> = HashMap::new();
    for f in &plantable {
        have.insert(&f.id, state.stock(&f.id));
    }
    for p in &state.plots {
        if let Some(id) = p.flower_id()
            && let (Some(n), Some(f)) = (have.get_mut(id), config.flower(id))
        {
            *n += f.harvest_qty;
        }
    }
    let mut need: HashMap<&str, i64> = HashMap::new();
    for slot in &state.orders {
        if let OrderSlot::Open(order) = slot {
            for it in &order.items {
                *need.entry(&it.flower_id).or_default() += it.qty;
            }
        }
    }
    let short = |f: &Flower| need.get(f.id.as_str()).copied().unwrap_or(0) - have[f.id.as_str()];

    // 1. 订单缺得最多的；一样多就挑长得快的
    if let Some(f) = plantable
        .iter()
        .filter(|f| short(f) > 0)
        .max_by_key(|f| (short(f), -f.grow_seconds))
    {
        return Some(f);
    }

    // 2. 库存最少的；一样少就挑最划算的
    let rate = |f: &Flower| value_rate(state, config, f, now, next_visit);
    plantable.into_iter().min_by(|a, b| {
        let (ha, hb) = (
            have[a.id.as_str()] / a.harvest_qty,
            have[b.id.as_str()] / b.harvest_qty,
        );
        ha.cmp(&hb).then(rate(b).total_cmp(&rate(a)))
    })
}

/// 种这朵花每小时大约能换多少金币（收获的金币加上按订单价卖掉）。
/// 下次上线之前熟的花也要等到下次上线才能收。水不够每块地都浇一遍的时候，
/// 一块地平均要等所有地轮一遍才又轮得到水，长得再快也没用。
fn value_rate(
    state: &PlayerState,
    config: &Config,
    f: &Flower,
    now: Millis,
    next_visit: Millis,
) -> f64 {
    let y = state.harvest_yield(config, &f.id);
    let value = y.coins + y.qty * f.order_price;
    let rules = config.rules();
    let round = state.plots.len() as i64 * rules.water_per_plot;
    let water_turn = if state.water_now(config, now) < round {
        round * rules.water_regen_seconds * 1000
    } else {
        0
    };
    let wait = state
        .grow_ms(config, &f.id)
        .max(next_visit - now)
        .max(water_turn)
        .max(1);
    value as f64 / wait as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::{Order, OrderItem, Reward};

    fn config() -> Config {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        content::load_dir(&dir).unwrap()
    }

    /// 所有花都已经上线的时间
    fn now(config: &Config) -> Millis {
        config
            .flowers()
            .iter()
            .map(|f| f.available_from)
            .max()
            .unwrap()
    }

    fn order(items: &[(&str, i64)]) -> OrderSlot {
        OrderSlot::Open(Order {
            items: items
                .iter()
                .map(|&(id, qty)| OrderItem {
                    flower_id: id.to_owned(),
                    qty,
                })
                .collect(),
            reward: Reward {
                coins: 10,
                flower_coins: 1,
                xp: 1,
            },
            created_at: 0,
        })
    }

    fn cooling() -> OrderSlot {
        OrderSlot::Cooling { ready_at: 0 }
    }

    fn apply(state: &mut PlayerState, config: &Config, now: Millis, action: &Action) {
        match action {
            Action::Plant { plot, flower_id } => state.plant(config, *plot, flower_id, now),
            Action::Water { plot } => state.water_plot(config, *plot, now),
            other => panic!("unexpected {other:?}"),
        }
        .unwrap();
    }

    #[test]
    fn plants_what_the_orders_need_then_waters() {
        let config = config();
        let now = now(&config);
        let mut s = PlayerState::new(&config, now);
        s.orders = [order(&[("pansy", 2)]), cooling(), cooling()];
        let a = next_action(&s, &config, now, now + 60_000).unwrap();
        assert_eq!(
            a,
            Action::Plant {
                plot: 0,
                flower_id: "pansy".into()
            }
        );
        apply(&mut s, &config, now, &a);
        assert_eq!(
            next_action(&s, &config, now, now + 60_000),
            Some(Action::Water { plot: 0 })
        );
    }

    #[test]
    fn harvests_and_completes_orders_first() {
        let config = config();
        let now = now(&config);
        let mut s = PlayerState::new(&config, now);
        s.orders = [order(&[("daisy", 1)]), cooling(), cooling()];
        s.plant(&config, 1, "daisy", now).unwrap();
        s.water_plot(&config, 1, now).unwrap();
        let later = now + 3_600_000;
        assert_eq!(
            next_action(&s, &config, later, later),
            Some(Action::Harvest { plot: 1 })
        );
        s.harvest(&config, 1, later).unwrap();
        assert_eq!(
            next_action(&s, &config, later, later),
            Some(Action::CompleteOrder { slot: 0 })
        );
    }

    #[test]
    fn picks_flowers_that_fit_until_the_next_visit() {
        let config = config();
        let now = now(&config);
        let mut s = PlayerState::new(&config, now);
        s.orders = [cooling(), cooling(), cooling()];
        s.level = 3;
        // 库存都够了，只看划算：马上回来就种快的，很久以后才回来就种值钱的
        for f in config.flowers() {
            s.flowers.entry(f.id.clone()).or_default().stock = 100;
        }
        let soon = choose_flower(&s, &config, now, now + 1_000).unwrap();
        let late = choose_flower(&s, &config, now, now + 10 * 3_600_000).unwrap();
        assert_ne!(soon.id, late.id);
        assert!(soon.grow_seconds < late.grow_seconds, "{soon:?} {late:?}");
    }

    #[test]
    fn does_nothing_without_water() {
        let config = config();
        let now = now(&config);
        let mut s = PlayerState::new(&config, now);
        s.orders = [cooling(), cooling(), cooling()];
        s.water.amount = 0;
        assert_eq!(next_action(&s, &config, now, now + 60_000), None);
    }
}
