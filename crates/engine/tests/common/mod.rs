//! 测试专用：一套和正式数值无关的小花园，正式数值怎么调都不影响这些测试。
#![allow(dead_code)]

use std::collections::BTreeMap;

use engine::{
    BuffValues, Config, Flower, Grade, Millis, PlayerFlower, PlayerState, Rng, Rules, StarCost,
};

/// 北京时间（+08:00）的某一刻
pub fn at(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> Millis {
    // Howard Hinnant 的 days_from_civil
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (mo + if mo > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    ((days * 24 + h - 8) * 3600 + mi * 60 + s) * 1000
}

/// 测试里的「现在」：2026-12-07 12:00 北京时间
pub const NOW: Millis = 1_796_616_000_000;

/// 一朵合法的测试花：1 级、长 10 秒、每次收 1 朵、订单里每朵 5 金币。
/// 升星都一样：升星 2/5、4/10、8/20（精华/金币），刷新 3 金币，
/// buff：精华、金币 1–5，时间 10/15/20/25/30%。
pub fn flower(id: &str, edit: impl FnOnce(&mut Flower)) -> Flower {
    let mut f = Flower {
        id: id.to_owned(),
        name: id.to_owned(),
        description: "test".to_owned(),
        grade: Grade::Ding,
        unlock_level: 1,
        unlock_cost: 0,
        grow_seconds: 10,
        harvest_qty: 1,
        harvest_coins: 1,
        order_price: 5,
        xp: 1,
        essence: 1,
        asset: format!("flowers/{id}.png"),
        available_from: at(2026, 12, 1, 0, 0, 0),
        available_until: None,
        stars: [
            StarCost {
                essence: 2,
                coins: 5,
            },
            StarCost {
                essence: 4,
                coins: 10,
            },
            StarCost {
                essence: 8,
                coins: 20,
            },
        ],
        reroll_cost: 3,
        buffs: BuffValues {
            essence: [1, 2, 3, 4, 5],
            coins: [1, 2, 3, 4, 5],
            grow: [10, 15, 20, 25, 30],
        },
    };
    edit(&mut f);
    f
}

pub fn rules() -> Rules {
    Rules {
        start_coins: 10,
        start_flower_coins: 0,
        start_plots: 2,
        max_plots: 3,
        water_max: 5,
        water_regen_seconds: 60,
        water_per_plot: 1,
        star_level: 5,
        tier_weights: [50, 25, 15, 7, 3],
        order_cooldown_seconds: 10,
        order_kind_weights: [50, 30, 20],
        order_harvests_min: 1,
        order_harvests_max: 3,
        order_flower_coins_pct: 10,
        order_xp_pct: 20,
    }
}

/// fast 和 mid 1 级就能种；slow 要 3 级再花 50 花币解锁；
/// future 12 月 14 日才上线；limited 12 月 10 日下架；sleepy 要长一小时。
pub fn flowers() -> Vec<Flower> {
    vec![
        flower("fast", |f| {
            f.harvest_coins = 3;
        }),
        flower("mid", |f| {
            f.grow_seconds = 20;
            f.harvest_qty = 2;
            f.harvest_coins = 10;
            f.order_price = 4;
            f.xp = 2;
        }),
        flower("slow", |f| {
            f.unlock_level = 3;
            f.unlock_cost = 50;
            f.grow_seconds = 60;
            f.harvest_coins = 30;
            f.order_price = 20;
            f.xp = 5;
        }),
        flower("future", |f| {
            f.grow_seconds = 30;
            f.available_from = at(2026, 12, 14, 0, 0, 0);
        }),
        flower("limited", |f| {
            f.available_until = Some(at(2026, 12, 10, 0, 0, 0));
        }),
        flower("sleepy", |f| {
            f.grow_seconds = 3600;
            f.harvest_coins = 30;
            f.xp = 3;
        }),
    ]
}

/// 从 n 级升到 n+1 级要 2n 经验，最高 11 级
pub fn level_xp() -> Vec<i64> {
    (1..=10).map(|level| level * 2).collect()
}

/// 只有第 3 块地要买，300 金币
pub fn plot_costs() -> BTreeMap<usize, i64> {
    BTreeMap::from([(3, 300)])
}

pub fn config() -> Config {
    Config::new(rules(), flowers(), level_xp(), plot_costs()).expect("test config is valid")
}

pub fn fresh(config: &Config) -> PlayerState {
    PlayerState::new(config, NOW)
}

/// 玩家和这种花的关系，没有就新建一个
pub fn pf<'a>(s: &'a mut PlayerState, flower_id: &str) -> &'a mut PlayerFlower {
    s.flowers.entry(flower_id.to_owned()).or_default()
}

/// 种好并浇好水
pub fn grow(config: &Config, s: &mut PlayerState, plot: usize, flower_id: &str, at: Millis) {
    s.plant(config, plot, flower_id, at).expect("plant");
    s.water_plot(config, plot, at).expect("water");
}

/// 按顺序吐出给定的随机数，用完再从头来，让结果固定
pub struct Scripted {
    values: Vec<f64>,
    next: usize,
}

pub fn rng_of(values: &[f64]) -> Scripted {
    Scripted {
        values: values.to_vec(),
        next: 0,
    }
}

impl Rng for Scripted {
    fn next_f64(&mut self) -> f64 {
        let v = self.values[self.next % self.values.len()];
        self.next += 1;
        v
    }
}
