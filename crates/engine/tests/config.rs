mod common;

use std::collections::BTreeMap;

use common::*;
use engine::{Arrangement, Config, ConfigError, Flower, Grade, Rules, Vase};

fn problems(rules: Rules, flowers: Vec<Flower>) -> Vec<String> {
    problems_with(rules, flowers, level_xp(), plot_costs())
}

fn problems_with(
    rules: Rules,
    flowers: Vec<Flower>,
    level_xp: Vec<i64>,
    plot_costs: BTreeMap<usize, i64>,
) -> Vec<String> {
    let (flowers, vases) = potted(flowers);
    rejected(Config::new(rules, flowers, vases, level_xp, plot_costs))
}

fn rejected(config: Result<Config, ConfigError>) -> Vec<String> {
    match config {
        Ok(_) => panic!("expected the config to be rejected"),
        Err(ConfigError { problems }) => problems,
    }
}

/// 给一组花配上花瓶：测试用的那一整套花用 [`vases`]；别的花补几朵凑满 9 种，放进一个花瓶 pot
fn potted(mut flowers: Vec<Flower>) -> (Vec<Flower>, Vec<Vase>) {
    if flowers.iter().any(|f| f.id == "fast") {
        return (flowers, vases());
    }
    let mut ids: Vec<String> = Vec::new();
    for f in &flowers {
        if !ids.contains(&f.id) {
            ids.push(f.id.clone());
        }
    }
    for n in ids.len() + 1..=9 {
        let id = format!("filler_{n}");
        flowers.push(flower(&id, |_| {}));
        ids.push(id);
    }
    let slot = |i: usize| [ids[i].as_str(), ids[i + 1].as_str(), ids[i + 2].as_str()];
    let pot = vase("pot", [slot(0), slot(3), slot(6)], |_| {});
    (flowers, vec![pot])
}

fn flower_problems(edit: impl FnOnce(&mut Flower)) -> Vec<String> {
    problems(rules(), vec![flower("rose", edit)])
}

#[test]
fn the_test_config_is_valid() {
    config();
}

#[test]
fn time_helper_is_beijing_time() {
    assert_eq!(at(2026, 12, 7, 12, 0, 0), NOW);
}

mod catalog {
    use super::*;

    #[test]
    fn flowers_are_ordered_by_unlock_level_then_grow_time_then_id() {
        let ids: Vec<_> = config().flowers().iter().map(|f| f.id.clone()).collect();
        assert_eq!(
            ids[..6],
            ["extra", "fast", "limited", "mid", "future", "sleepy"]
        );
        assert_eq!(ids[15..], ["tall", "slow", "rare"]);
    }

    #[test]
    fn looks_up_a_flower_by_id() {
        let c = config();
        assert_eq!(c.flower("mid").map(|f| f.harvest_qty), Some(2));
        assert!(c.flower("no_such_flower").is_none());
    }

    #[test]
    fn available_flowers_hide_upcoming_and_ended_ones() {
        let c = config();
        let ids = |t| {
            c.available_flowers(t)
                .map(|f| f.id.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(NOW)[..5], ["extra", "fast", "limited", "mid", "sleepy"]);
        assert!(!ids(NOW).contains(&"future"));
        // 上线那一刻就能看到，下架那一刻就看不到
        assert!(ids(at(2026, 12, 14, 0, 0, 0)).contains(&"future"));
        assert!(!ids(at(2026, 12, 13, 23, 59, 59)).contains(&"future"));
        assert!(ids(at(2026, 12, 9, 23, 59, 59)).contains(&"limited"));
        assert!(!ids(at(2026, 12, 10, 0, 0, 0)).contains(&"limited"));
    }

    #[test]
    fn xp_and_plot_tables() {
        let c = config();
        assert_eq!(c.xp_to_next(1), Some(2));
        assert_eq!(c.xp_to_next(10), Some(20));
        assert_eq!(c.xp_to_next(11), None);
        assert_eq!(c.xp_to_next(0), None);
        assert_eq!(c.plot_cost(3), Some(300));
        assert_eq!(c.plot_cost(2), None);
        assert_eq!(c.level_xp(), level_xp());
        assert_eq!(*c.plot_costs(), plot_costs());
    }

    #[test]
    fn grades_are_written_as_in_the_database() {
        for g in Grade::ALL {
            assert_eq!(g.as_str().parse::<Grade>(), Ok(g));
            assert_eq!(serde_json::to_value(g).unwrap(), g.as_str());
        }
        assert!("mythic".parse::<Grade>().is_err());
    }

    #[test]
    fn rules_round_trip_through_json_and_reject_unknown_fields() {
        let json = serde_json::to_value(rules()).unwrap();
        let back: Rules = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(back, rules());

        let mut typo = json;
        typo["water_maximum"] = 5.into();
        assert!(serde_json::from_value::<Rules>(typo).is_err());
    }
}

mod flower_validation {
    use super::*;

    #[test]
    fn reports_every_bad_field_with_the_flower_and_field_name() {
        let p = flower_problems(|f| {
            f.grow_seconds = 0;
            f.value = 0;
        });
        assert_eq!(
            p,
            [
                "flower rose: grow_seconds: must be positive",
                "flower rose: value: must be positive",
            ]
        );
    }

    #[test]
    fn rejects_an_id_that_is_not_lower_snake_case() {
        for id in ["Rose", "1rose", "ro-se", ""] {
            let mut f = flower("x", |_| {});
            f.id = id.to_owned();
            let p = problems(rules(), vec![f]);
            assert!(
                p.iter()
                    .any(|p| p.ends_with("id: must be lower_snake_case")),
                "{id}: {p:?}"
            );
        }
    }

    #[test]
    fn checks_the_ranges_of_numbers() {
        let p = flower_problems(|f| {
            f.unlock_level = 0;
            f.unlock_cost = -1;
            f.harvest_qty = 0;
            f.harvest_coins = -1;
            f.xp = -1;
            f.essence = 0;
            f.reroll_cost = 0;
        });
        let fields: Vec<_> = p.iter().map(|p| p.split(": ").nth(1).unwrap()).collect();
        assert_eq!(
            fields,
            [
                "unlock_level",
                "unlock_cost",
                "harvest_qty",
                "harvest_coins",
                "xp",
                "essence",
                "reroll_cost",
            ]
        );
    }

    #[test]
    fn allows_free_flowers_and_harvests_without_coins_or_xp() {
        let (flowers, vases) = potted(vec![flower("rose", |f| {
            f.unlock_cost = 0;
            f.harvest_coins = 0;
            f.xp = 0;
        })]);
        let c = Config::new(rules(), flowers, vases, level_xp(), plot_costs());
        assert!(c.is_ok());
    }

    #[test]
    fn rejects_empty_name_and_asset() {
        let p = flower_problems(|f| {
            f.name.clear();
            f.asset.clear();
        });
        assert_eq!(
            p,
            [
                "flower rose: name: must not be empty",
                "flower rose: asset: must not be empty",
            ]
        );
    }

    #[test]
    fn rejects_available_until_that_is_not_after_available_from() {
        let p = flower_problems(|f| f.available_until = Some(f.available_from));
        assert_eq!(
            p,
            ["flower rose: available_until: must be after available_from"]
        );
    }

    #[test]
    fn rejects_level_costs_without_essence() {
        let p = flower_problems(|f| {
            f.level_costs[1].essence = 0;
            // 不要金币的升级是可以的
            f.level_costs[2].coins = 0;
            f.level_costs[3].coins = -1;
        });
        assert_eq!(
            p,
            [
                "flower rose: level_costs.1: essence must be positive and coins must not be negative",
                "flower rose: level_costs.3: essence must be positive and coins must not be negative",
            ]
        );
    }

    #[test]
    fn needs_a_cost_for_every_level_up() {
        let p = flower_problems(|f| {
            f.level_costs.pop();
        });
        assert_eq!(
            p,
            ["flower rose: level_costs: must list exactly 5 level-ups (up to level 6)"]
        );
    }

    #[test]
    fn rejects_buff_values_that_go_down() {
        let p = flower_problems(|f| f.buffs.coins = [1, 2, 1, 4, 5]);
        assert_eq!(
            p,
            ["flower rose: buffs.coins: must not go down from one level to the next"]
        );
    }

    #[test]
    fn rejects_grow_buffs_that_could_add_up_past_90_percent() {
        let p = flower_problems(|f| f.buffs.grow = [10, 15, 20, 25, 31]);
        assert_eq!(
            p,
            ["flower rose: buffs.grow: three level-5 grow buffs must add up to at most 90"]
        );
    }

    #[test]
    fn rejects_buff_values_out_of_range() {
        let p = flower_problems(|f| {
            f.buffs.essence = [0, 1, 1, 1, 1];
            f.buffs.grow = [0, 1, 1, 1, 1];
        });
        assert_eq!(
            p,
            [
                "flower rose: buffs.essence: must be positive",
                "flower rose: buffs.grow: must be between 1 and 99",
            ]
        );
    }

    #[test]
    fn rejects_the_same_id_twice() {
        let p = problems(
            rules(),
            vec![flower("rose", |_| {}), flower("rose", |_| {})],
        );
        assert_eq!(p, ["flower rose: id: appears more than once"]);
    }

    #[test]
    fn needs_at_least_one_flower() {
        let p = rejected(Config::new(
            rules(),
            vec![],
            vec![],
            level_xp(),
            plot_costs(),
        ));
        assert_eq!(
            p,
            [
                "flowers: there must be at least one flower",
                "vases: there must be at least one vase",
            ]
        );
    }

    #[test]
    fn collects_problems_from_every_flower() {
        let p = problems(
            rules(),
            vec![
                flower("rose", |f| f.grow_seconds = 0),
                flower("tulip", |f| f.essence = 0),
            ],
        );
        assert_eq!(
            p,
            [
                "flower rose: grow_seconds: must be positive",
                "flower tulip: essence: must be positive",
            ]
        );
    }
}

mod rules_validation {
    use super::*;

    fn rule_problems(edit: impl FnOnce(&mut Rules)) -> Vec<String> {
        let mut r = rules();
        edit(&mut r);
        problems(r, flowers())
    }

    #[test]
    fn checks_flower_levels() {
        assert_eq!(
            rule_problems(|r| r.flower_upgrade_level = 0),
            ["rules: flower_upgrade_level: must be at least 1"]
        );
        assert_eq!(
            rule_problems(|r| {
                r.flower_star_levels = [1, 4, 5];
                r.flower_bonus_levels = vec![3, 7];
            }),
            [
                "rules: flower_star_levels: must be between 2 and flower_max_level",
                "rules: flower_bonus_levels: must be between 2 and flower_max_level",
            ]
        );
        assert_eq!(
            rule_problems(|r| {
                r.flower_star_levels = [3, 3, 5];
                r.flower_bonus_levels = vec![5, 3];
            }),
            [
                "rules: flower_star_levels: must go up from one to the next",
                "rules: flower_bonus_levels: must go up from one to the next",
            ]
        );
        // 不多收也可以
        let mut r = rules();
        r.flower_bonus_levels.clear();
        assert!(Config::new(r, flowers(), vases(), level_xp(), plot_costs()).is_ok());
    }

    #[test]
    fn checks_plots() {
        assert_eq!(
            rule_problems(|r| r.start_plots = 0),
            [
                "rules: start_plots: must be at least 1",
                // 第 1、2 块变成要买的了，但没有价格
                "plot_costs: plot 1: missing price",
                "plot_costs: plot 2: missing price",
            ]
        );
        assert_eq!(
            rule_problems(|r| r.max_plots = 1),
            [
                "rules: max_plots: must not be less than start_plots",
                "plot_costs: plot 3: only plots 3 to 1 are bought",
            ]
        );
    }

    #[test]
    fn checks_water() {
        assert_eq!(
            rule_problems(|r| r.water_per_plot = 6),
            ["rules: water_per_plot: must be between 1 and water_max"]
        );
        assert_eq!(
            rule_problems(|r| r.water_regen_seconds = 0),
            ["rules: water_regen_seconds: must be at least 1"]
        );
    }

    #[test]
    fn checks_weights() {
        assert_eq!(
            rule_problems(|r| {
                r.tier_weights = [0; 5];
                r.order_kind_weights = vec![0; 2];
            }),
            [
                "rules: tier_weights: must not all be 0",
                "rules: order_kind_weights: must not all be 0",
            ]
        );
    }

    #[test]
    fn checks_order_sizes_and_shares() {
        assert_eq!(
            rule_problems(|r| {
                r.order_qty_min = 3;
                r.order_qty_max = 2;
            }),
            ["rules: order_qty_max: must not be less than order_qty_min"]
        );
        assert_eq!(
            rule_problems(|r| r.order_qty_min = 0),
            ["rules: order_qty_min: must be at least 1"]
        );
        assert_eq!(
            rule_problems(|r| {
                r.order_coins_pct = -1;
                r.order_locked_pct = 101;
            }),
            [
                "rules: order_coins_pct: must not be negative",
                "rules: order_locked_pct: must be between 0 and 100",
            ]
        );
    }

    #[test]
    fn checks_the_market() {
        assert_eq!(
            rule_problems(|r| {
                r.market_group_size = 0;
                r.market_sale_seconds = -1;
                r.market_start_slots = 0;
                r.market_slot_costs = vec![100, -1];
            }),
            [
                "rules: market_group_size: must be at least 1",
                "rules: market_sale_seconds: must not be negative",
                "rules: market_start_slots: must be at least 1",
                "rules: market_slot_costs: must not be negative",
            ]
        );
    }

    #[test]
    fn checks_the_level_table() {
        assert_eq!(
            problems_with(rules(), flowers(), vec![], plot_costs()),
            ["level_xp: there must be at least one level"]
        );
        assert_eq!(
            problems_with(rules(), flowers(), vec![2, 0], plot_costs()),
            ["level_xp: level 2: must be positive"]
        );
    }

    #[test]
    fn needs_a_price_for_every_plot_that_is_bought() {
        let mut r = rules();
        r.max_plots = 5;
        assert_eq!(
            problems_with(r, flowers(), level_xp(), BTreeMap::from([(3, 1), (5, -1)])),
            [
                "plot_costs: plot 4: missing price",
                "plot_costs: plot 5: must not be negative",
            ]
        );
    }
}

mod vase_validation {
    use super::*;

    fn vase_problems(edit: impl FnOnce(&mut Vec<Vase>)) -> Vec<String> {
        let mut v = vases();
        edit(&mut v);
        rejected(Config::new(rules(), flowers(), v, level_xp(), plot_costs()))
    }

    #[test]
    fn vases_are_ordered_by_level_then_cost_and_found_by_id_or_flower() {
        let c = config();
        let ids: Vec<_> = c.vases().iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, ["basic", "fancy"]);
        assert_eq!(c.vase("fancy").map(|v| v.price_pct), Some(150));
        assert!(c.vase("no_such_vase").is_none());
        let with = |id| c.vases_with(id).map(|v| v.id.as_str()).collect::<Vec<_>>();
        assert_eq!(with("mid"), ["basic"]);
        assert_eq!(with("gem_b2"), ["fancy"]);
        assert_eq!(c.vase("basic").unwrap().slot_of("limited"), Some(1));
        assert_eq!(c.vase("basic").unwrap().slot_of("gem_a1"), None);
    }

    #[test]
    fn checks_the_fields_of_a_vase() {
        let p = vase_problems(|v| {
            v[1].name.clear();
            v[1].unlock_level = 0;
            v[1].unlock_cost = -1;
            v[1].price_pct = 0;
            v[1].asset.clear();
        });
        let fields: Vec<_> = p.iter().map(|p| p.split(": ").nth(1).unwrap()).collect();
        // 0 级的花瓶配不上任何花，所以后面还跟着三条槽位的问题
        assert_eq!(
            fields[..5],
            ["name", "unlock_level", "unlock_cost", "price_pct", "asset"]
        );
        assert!(p[0].starts_with("vase fancy: "), "{p:?}");
    }

    #[test]
    fn rejects_unknown_and_repeated_flowers() {
        let p = vase_problems(|v| {
            v[1].slots[0][1] = "no_such_flower".to_owned();
            v[1].slots[2][2] = "gem_b1".to_owned();
        });
        assert_eq!(
            p,
            [
                "vase fancy: slots: gem_b1 appears more than once",
                "vase fancy: slots.0: there is no flower no_such_flower",
            ]
        );
    }

    #[test]
    fn a_flower_no_vase_holds_is_kept_but_cannot_be_used() {
        // 库里留下的旧花不拦着服务端启动；它种不了、解锁不了，也不会出现在订单里
        let mut f = flowers();
        f.push(flower("old", |_| {}));
        let c = Config::new(rules(), f, vases(), level_xp(), plot_costs()).unwrap();
        assert!(c.flower("old").is_some());
        assert_eq!(c.vases_with("old").count(), 0);
        let s = fresh(&c);
        assert_eq!(
            s.flower_status(&c, "old", NOW),
            engine::FlowerStatus::NeedsVase
        );
    }

    #[test]
    fn the_first_flower_of_each_slot_must_come_with_the_vase() {
        // slow 要 3 级和 50 花币，放在第一个就拿到花瓶也用不了
        let p = vase_problems(|v| v[0].slots[0].swap(0, 1));
        assert_eq!(
            p,
            [
                "vase basic: slots.0: the first flower slow must need no flower coins and no higher level than the vase"
            ]
        );
    }

    #[test]
    fn needs_a_vase_that_new_players_get_for_free() {
        assert_eq!(
            vase_problems(|v| v[0].unlock_cost = 5),
            ["vases: one vase must be free at level 1, or new players cannot make anything"]
        );
        assert_eq!(
            vase_problems(|v| {
                v.remove(1);
                v.remove(0);
            })[0],
            "vases: there must be at least one vase"
        );
    }

    #[test]
    fn rejects_the_same_vase_twice() {
        let p = vase_problems(|v| v.push(v[1].clone()));
        assert_eq!(p, ["vase fancy: id: appears more than once"]);
    }

    #[test]
    fn prices_an_arrangement_from_its_flowers_and_vase() {
        let c = config();
        // 5 + 4 + 5 = 14，系数 100%
        assert_eq!(c.arrangement_price(&plain()), Some(14));
        // slow 值 20：20 + 4 + 5 = 29
        let with_slow = Arrangement::new("basic", ["slow", "mid", "sleepy"]);
        assert_eq!(c.arrangement_price(&with_slow), Some(29));
        // 10 + 10 + 10 = 30，系数 150%
        let gems = Arrangement::new("fancy", ["gem_a1", "gem_b2", "gem_c3"]);
        assert_eq!(c.arrangement_price(&gems), Some(45));
        // 一组 4 个
        assert_eq!(c.group_price(&gems), Some(180));
        // 花和槽位对不上、没有这个花瓶
        let wrong_slot = Arrangement::new("basic", ["mid", "fast", "sleepy"]);
        assert_eq!(c.arrangement_price(&wrong_slot), None);
        let no_vase = Arrangement::new("nope", ["fast", "mid", "sleepy"]);
        assert_eq!(c.arrangement_price(&no_vase), None);
    }

    #[test]
    fn rounds_the_price_to_the_nearest_coin() {
        // 14 × 125% = 17.5 → 18；14 × 110% = 15.4 → 15
        let price = |pct| {
            let mut v = vases();
            v[0].price_pct = pct;
            Config::new(rules(), flowers(), v, level_xp(), plot_costs())
                .unwrap()
                .arrangement_price(&plain())
        };
        assert_eq!(price(125), Some(18));
        assert_eq!(price(110), Some(15));
    }

    #[test]
    fn market_slots_have_prices_after_the_free_ones() {
        let c = config();
        assert_eq!(c.market_max_slots(), 4);
        assert_eq!(c.market_slot_cost(2), None);
        assert_eq!(c.market_slot_cost(3), Some(100));
        assert_eq!(c.market_slot_cost(4), Some(400));
        assert_eq!(c.market_slot_cost(5), None);
    }
}
