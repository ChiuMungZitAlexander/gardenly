//! 测试专用：一套和正式数值无关的小花园，正式数值怎么调都不影响这些测试。
#![allow(dead_code)]

use std::collections::BTreeMap;

use engine::{
    Arrangement, BuffValues, Config, Flower, Grade, LevelCost, Millis, PlayerFlower, PlayerState,
    Rng, Rules, Vase,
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

/// 一朵合法的测试花：1 级、长 10 秒、每次收 1 朵、每朵值 5 金币。
/// 升级都一样：升到 2、3、4、5、6 级各要 1/2、2/5、4/10、8/20、16/40（精华/金币），
/// 刷新 3 金币，buff：精华、金币 1–5，时间 10/15/20/25/30%。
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
        value: 5,
        xp: 1,
        essence: 1,
        asset: format!("flowers/{id}.png"),
        available_from: at(2026, 12, 1, 0, 0, 0),
        available_until: None,
        level_costs: [(1, 2), (2, 5), (4, 10), (8, 20), (16, 40)]
            .map(|(essence, coins)| LevelCost { essence, coins })
            .to_vec(),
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
        flower_upgrade_level: 5,
        flower_max_level: 6,
        flower_star_levels: [3, 4, 5],
        flower_bonus_levels: vec![3, 5, 6],
        tier_weights: [50, 25, 15, 7, 3],
        order_cooldown_seconds: 10,
        order_kind_weights: vec![50, 50],
        order_qty_min: 1,
        order_qty_max: 3,
        order_coins_pct: 25,
        order_flower_coins_pct: 30,
        order_xp_pct: 10,
        order_locked_pct: 20,
        market_group_size: 4,
        market_sale_seconds: 600,
        market_start_slots: 2,
        market_slot_costs: vec![100, 400],
        market_xp_pct: 10,
    }
}

/// basic 花瓶的花：fast 和 mid 1 级就能种；slow 要 3 级再花 50 花币解锁；
/// future 12 月 14 日才上线；limited 12 月 10 日下架；extra 要花 30 花币解锁；
/// sleepy 要长一小时；tall 要 2 级；rare 要 4 级再花 80 花币。
/// fancy 花瓶的花是 gem_a1 到 gem_c3：都要 2 级，每朵值 10，
/// 每个槽位的第 2、3 种要花 10、20 花币解锁。
pub fn flowers() -> Vec<Flower> {
    let mut flowers = vec![
        flower("fast", |f| {
            f.harvest_coins = 3;
        }),
        flower("mid", |f| {
            f.grow_seconds = 20;
            f.harvest_qty = 2;
            f.harvest_coins = 10;
            f.value = 4;
            f.xp = 2;
        }),
        flower("slow", |f| {
            f.unlock_level = 3;
            f.unlock_cost = 50;
            f.grow_seconds = 60;
            f.harvest_coins = 30;
            f.value = 20;
            f.xp = 5;
        }),
        flower("future", |f| {
            f.grow_seconds = 30;
            f.available_from = at(2026, 12, 14, 0, 0, 0);
        }),
        flower("limited", |f| {
            f.available_until = Some(at(2026, 12, 10, 0, 0, 0));
        }),
        flower("extra", |f| {
            f.unlock_cost = 30;
        }),
        flower("sleepy", |f| {
            f.grow_seconds = 3600;
            f.harvest_coins = 30;
            f.xp = 3;
        }),
        flower("tall", |f| {
            f.unlock_level = 2;
        }),
        flower("rare", |f| {
            f.unlock_level = 4;
            f.unlock_cost = 80;
        }),
    ];
    for slot in ["a", "b", "c"] {
        for n in 1..=3 {
            flowers.push(flower(&format!("gem_{slot}{n}"), |f| {
                f.unlock_level = 2;
                f.unlock_cost = (n - 1) * 10;
                f.value = 10;
            }));
        }
    }
    flowers
}

pub fn vase(id: &str, slots: [[&str; 3]; 3], edit: impl FnOnce(&mut Vase)) -> Vase {
    let mut v = Vase {
        id: id.to_owned(),
        name: id.to_owned(),
        description: "test".to_owned(),
        grade: Grade::Ding,
        unlock_level: 1,
        unlock_cost: 0,
        price_pct: 100,
        slots: slots.map(|slot| slot.map(str::to_owned)),
        asset: format!("vases/{id}.png"),
    };
    edit(&mut v);
    v
}

/// basic 开局就有，系数 100%；fancy 要 2 级再花 30 花币买，系数 150%
pub fn vases() -> Vec<Vase> {
    vec![
        vase(
            "basic",
            [
                ["fast", "slow", "future"],
                ["mid", "limited", "extra"],
                ["sleepy", "tall", "rare"],
            ],
            |_| {},
        ),
        vase(
            "fancy",
            [
                ["gem_a1", "gem_a2", "gem_a3"],
                ["gem_b1", "gem_b2", "gem_b3"],
                ["gem_c1", "gem_c2", "gem_c3"],
            ],
            |v| {
                v.unlock_level = 2;
                v.unlock_cost = 30;
                v.price_pct = 150;
            },
        ),
    ]
}

/// basic 花瓶里最普通的花艺：fast + mid + sleepy，单价 5 + 4 + 5 = 14
pub fn plain() -> Arrangement {
    Arrangement::new("basic", ["fast", "mid", "sleepy"])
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
    Config::new(rules(), flowers(), vases(), level_xp(), plot_costs())
        .expect("test config is valid")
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
