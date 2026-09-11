mod common;

use std::collections::BTreeMap;

use common::*;
use engine::{Config, ConfigError, Flower, Grade, Rules};

fn problems(rules: Rules, flowers: Vec<Flower>) -> Vec<String> {
    problems_with(rules, flowers, level_xp(), plot_costs())
}

fn problems_with(
    rules: Rules,
    flowers: Vec<Flower>,
    level_xp: Vec<i64>,
    plot_costs: BTreeMap<usize, i64>,
) -> Vec<String> {
    match Config::new(rules, flowers, level_xp, plot_costs) {
        Ok(_) => panic!("expected the config to be rejected"),
        Err(ConfigError { problems }) => problems,
    }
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
        assert_eq!(ids, ["fast", "limited", "mid", "future", "sleepy", "slow"]);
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
        assert_eq!(ids(NOW), ["fast", "limited", "mid", "sleepy", "slow"]);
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
            f.order_price = 0;
        });
        assert_eq!(
            p,
            [
                "flower rose: grow_seconds: must be positive",
                "flower rose: order_price: must be positive",
            ]
        );
    }

    #[test]
    fn rejects_an_id_that_is_not_lower_snake_case() {
        for id in ["Rose", "1rose", "ro-se", ""] {
            let mut f = flower("x", |_| {});
            f.id = id.to_owned();
            let p = problems(rules(), vec![f]);
            assert_eq!(p.len(), 1, "{id}: {p:?}");
            assert!(p[0].ends_with("id: must be lower_snake_case"), "{p:?}");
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
        let c = Config::new(
            rules(),
            vec![flower("rose", |f| {
                f.unlock_cost = 0;
                f.harvest_coins = 0;
                f.xp = 0;
            })],
            level_xp(),
            plot_costs(),
        );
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
    fn rejects_star_costs_that_are_not_positive() {
        let p = flower_problems(|f| f.stars[1].coins = 0);
        assert_eq!(
            p,
            ["flower rose: stars.1: essence and coins must be positive"]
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
        assert_eq!(
            problems(rules(), vec![]),
            ["flowers: there must be at least one flower"]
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
                r.order_kind_weights = [0; 3];
            }),
            [
                "rules: tier_weights: must not all be 0",
                "rules: order_kind_weights: must not all be 0",
            ]
        );
    }

    #[test]
    fn checks_order_sizes() {
        assert_eq!(
            rule_problems(|r| {
                r.order_harvests_min = 3;
                r.order_harvests_max = 2;
            }),
            ["rules: order_harvests_max: must not be less than order_harvests_min"]
        );
        assert_eq!(
            rule_problems(|r| r.order_harvests_min = 0),
            ["rules: order_harvests_min: must be at least 1"]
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
