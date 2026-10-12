mod common;

use common::*;
use engine::{ActionError, FlowerStatus, NextPlot, OrderSlot, PlayerState, Plot, Water, Yield};

fn planted(flower_id: &str, at: i64) -> Plot {
    Plot::Planted {
        flower_id: flower_id.to_owned(),
        planted_at: at,
    }
}

#[test]
fn a_new_player_starts_with_coins_full_water_and_empty_plots() {
    let c = config();
    let s = fresh(&c);
    assert_eq!(s.coins, 10);
    assert_eq!(s.flower_coins, 0);
    assert_eq!(s.level, 1);
    assert_eq!(s.xp, 0);
    assert_eq!(s.water, Water { amount: 5, at: NOW });
    assert_eq!(s.plots, [Plot::Empty, Plot::Empty]);
    assert!(s.flowers.is_empty());
    assert_eq!(s.pending_reroll, None);
    assert!(
        s.orders
            .iter()
            .all(|o| *o == OrderSlot::Cooling { ready_at: NOW })
    );
}

mod plant {
    use super::*;

    #[test]
    fn is_free_and_waits_for_water() {
        let c = config();
        let mut s = fresh(&c);
        assert_eq!(s.plant(&c, 0, "fast", NOW), Ok(()));
        assert_eq!(s.coins, 10);
        assert_eq!(s.plots[0], planted("fast", NOW));
        assert_eq!(s.plots[0].ready_at(), None);
    }

    #[test]
    fn refuses_a_plot_that_is_not_empty() {
        let c = config();
        let mut s = fresh(&c);
        s.plant(&c, 0, "fast", NOW).unwrap();
        assert_eq!(s.plant(&c, 0, "mid", NOW), Err(ActionError::PlotNotEmpty));
        s.water_plot(&c, 0, NOW).unwrap();
        assert_eq!(s.plant(&c, 0, "mid", NOW), Err(ActionError::PlotNotEmpty));
        assert_eq!(s.plots[0].flower_id(), Some("fast"));
    }

    #[test]
    fn refuses_a_flower_above_the_player_level() {
        let c = config();
        let mut s = fresh(&c);
        assert_eq!(
            s.plant(&c, 0, "slow", NOW),
            Err(ActionError::FlowerLocked { level: 3 })
        );
        assert_eq!(s.plots[0], Plot::Empty);
    }

    #[test]
    fn refuses_a_flower_before_its_release_time_and_allows_it_from_then_on() {
        let c = config();
        let mut s = fresh(&c);
        assert_eq!(
            s.plant(&c, 0, "future", at(2026, 12, 13, 23, 59, 59)),
            Err(ActionError::FlowerUpcoming)
        );
        assert_eq!(s.plant(&c, 0, "future", at(2026, 12, 14, 0, 0, 0)), Ok(()));
    }

    #[test]
    fn refuses_a_flower_after_it_has_been_taken_down() {
        let c = config();
        let mut s = fresh(&c);
        assert_eq!(
            s.plant(&c, 0, "limited", at(2026, 12, 10, 0, 0, 0)),
            Err(ActionError::FlowerEnded)
        );
    }

    #[test]
    fn refuses_a_plot_the_player_does_not_own() {
        let c = config();
        let mut s = fresh(&c);
        assert_eq!(s.plant(&c, 2, "fast", NOW), Err(ActionError::NoSuchPlot));
        assert_eq!(s.plots.len(), 2);
    }

    #[test]
    fn refuses_an_unknown_flower() {
        let c = config();
        let mut s = fresh(&c);
        assert_eq!(
            s.plant(&c, 0, "no_such_flower", NOW),
            Err(ActionError::UnknownFlower)
        );
    }
}

mod clear {
    use super::*;

    #[test]
    fn empties_a_planted_plot_without_using_water() {
        let c = config();
        let mut s = fresh(&c);
        s.plant(&c, 0, "fast", NOW).unwrap();
        assert_eq!(s.clear_plot(0, NOW), Ok(()));
        assert_eq!(s.plots[0], Plot::Empty);
        assert_eq!(s.water_now(&c, NOW), 5);
        // 清空后马上能种别的
        assert_eq!(s.plant(&c, 0, "mid", NOW), Ok(()));
    }

    #[test]
    fn empties_a_growing_plot_and_gives_nothing_back() {
        let c = config();
        let mut s = fresh(&c);
        grow(&c, &mut s, 0, "fast", NOW);
        let ready_at = s.plots[0].ready_at().unwrap();
        let coins = s.coins;
        // 差一毫秒成熟也还能铲
        assert_eq!(s.clear_plot(0, ready_at - 1), Ok(()));
        assert_eq!(s.plots[0], Plot::Empty);
        // 浇掉的那滴水不还，也不给花和金币
        assert_eq!(s.water_now(&c, NOW), 4);
        assert_eq!(s.coins, coins);
        assert!(s.flowers.values().all(|f| f.stock == 0));
        assert_eq!(s.plant(&c, 0, "mid", NOW), Ok(()));
    }

    #[test]
    fn refuses_a_ripe_or_empty_plot() {
        let c = config();
        let mut s = fresh(&c);
        grow(&c, &mut s, 0, "fast", NOW);
        let ready_at = s.plots[0].ready_at().unwrap();
        let before = s.clone();
        assert_eq!(s.clear_plot(0, ready_at), Err(ActionError::AlreadyRipe));
        assert_eq!(
            s.clear_plot(0, ready_at + 60_000),
            Err(ActionError::AlreadyRipe)
        );
        assert_eq!(s.clear_plot(1, NOW), Err(ActionError::PlotEmpty));
        assert_eq!(s.clear_plot(2, NOW), Err(ActionError::NoSuchPlot));
        assert_eq!(s, before);
        // 成熟的还是能收
        assert!(s.harvest(&c, 0, ready_at).is_ok());
    }
}

mod water {
    use super::*;

    #[test]
    fn starts_the_timer_and_uses_one_drop() {
        let c = config();
        let mut s = fresh(&c);
        s.plant(&c, 0, "fast", NOW).unwrap();
        assert_eq!(s.water_plot(&c, 0, NOW + 5_000), Ok(()));
        assert_eq!(
            s.plots[0],
            Plot::Growing {
                flower_id: "fast".to_owned(),
                planted_at: NOW,
                watered_at: NOW + 5_000,
                grow_ms: 10_000,
            }
        );
        assert_eq!(s.plots[0].ready_at(), Some(NOW + 15_000));
        assert_eq!(s.water_now(&c, NOW + 5_000), 4);
    }

    #[test]
    fn refuses_an_empty_or_already_watered_plot() {
        let c = config();
        let mut s = fresh(&c);
        assert_eq!(s.water_plot(&c, 0, NOW), Err(ActionError::PlotEmpty));
        grow(&c, &mut s, 0, "fast", NOW);
        assert_eq!(s.water_plot(&c, 0, NOW), Err(ActionError::AlreadyWatered));
        assert_eq!(s.water_plot(&c, 5, NOW), Err(ActionError::NoSuchPlot));
        assert_eq!(s.water_now(&c, NOW), 4);
    }

    #[test]
    fn refuses_without_enough_water_and_changes_nothing() {
        let c = config();
        let mut s = fresh(&c);
        s.water = Water { amount: 0, at: NOW };
        s.plant(&c, 0, "fast", NOW).unwrap();
        let before = s.clone();
        assert_eq!(
            s.water_plot(&c, 0, NOW + 59_999),
            Err(ActionError::NotEnoughWater)
        );
        assert_eq!(s, before);
        // 1 分钟后恢复了 1 滴
        assert_eq!(s.water_plot(&c, 0, NOW + 60_000), Ok(()));
    }

    #[test]
    fn still_works_after_the_flower_has_been_taken_down() {
        let c = config();
        let mut s = fresh(&c);
        s.plant(&c, 0, "limited", at(2026, 12, 9, 23, 59, 55))
            .unwrap();
        assert_eq!(s.water_plot(&c, 0, at(2026, 12, 10, 0, 0, 5)), Ok(()));
    }
}

mod harvest {
    use super::*;

    #[test]
    fn refuses_before_watering_and_before_the_flower_is_grown() {
        let c = config();
        let mut s = fresh(&c);
        s.plant(&c, 0, "fast", NOW).unwrap();
        assert_eq!(s.harvest(&c, 0, NOW + 60_000), Err(ActionError::NotWatered));
        s.water_plot(&c, 0, NOW).unwrap();
        assert_eq!(s.harvest(&c, 0, NOW + 9_999), Err(ActionError::NotGrown));
        assert_eq!(s.plots[0].flower_id(), Some("fast"));
        assert_eq!(s.coins, 10);
    }

    #[test]
    fn puts_flowers_in_the_warehouse_and_pays_coins_essence_and_xp() {
        let c = config();
        let mut s = fresh(&c);
        grow(&c, &mut s, 0, "mid", NOW);
        assert_eq!(
            s.harvest(&c, 0, NOW + 20_000),
            Ok(Yield {
                qty: 2,
                coins: 10,
                essence: 1,
                xp: 2,
            })
        );
        assert_eq!(s.plots[0], Plot::Empty);
        assert_eq!(s.stock("mid"), 2);
        assert_eq!(s.essence("mid"), 1);
        assert_eq!(s.flowers["mid"].harvested, 1);
        assert_eq!(s.coins, 20);
        // 2 经验正好从 1 级升到 2 级
        assert_eq!((s.level, s.xp), (2, 0));
    }

    #[test]
    fn the_warehouse_has_no_limit() {
        let c = config();
        let mut s = fresh(&c);
        pf(&mut s, "fast").stock = 1_000_000;
        grow(&c, &mut s, 0, "fast", NOW);
        s.harvest(&c, 0, NOW + 10_000).unwrap();
        assert_eq!(s.stock("fast"), 1_000_001);
    }

    #[test]
    fn levels_up_through_several_levels_and_keeps_the_leftover_xp() {
        let c = config();
        let mut s = fresh(&c);
        s.xp = 5; // 1→2 要 2，2→3 要 4
        grow(&c, &mut s, 0, "mid", NOW);
        s.harvest(&c, 0, NOW + 20_000).unwrap();
        assert_eq!((s.level, s.xp), (3, 1));
    }

    #[test]
    fn stops_levelling_at_the_top_of_the_table_but_keeps_the_xp() {
        let c = config();
        let mut s = fresh(&c);
        s.level = 11;
        grow(&c, &mut s, 0, "mid", NOW);
        s.harvest(&c, 0, NOW + 20_000).unwrap();
        assert_eq!((s.level, s.xp), (11, 2));
    }

    #[test]
    fn still_works_after_the_flower_has_been_taken_down() {
        let c = config();
        let mut s = fresh(&c);
        grow(&c, &mut s, 0, "limited", at(2026, 12, 9, 23, 59, 55));
        assert!(s.harvest(&c, 0, at(2026, 12, 10, 0, 0, 5)).is_ok());
    }

    #[test]
    fn refuses_an_empty_plot() {
        let c = config();
        let mut s = fresh(&c);
        assert_eq!(s.harvest(&c, 0, NOW), Err(ActionError::PlotEmpty));
        assert_eq!(s.harvest(&c, 9, NOW), Err(ActionError::NoSuchPlot));
    }

    #[test]
    fn clears_a_flower_that_is_no_longer_in_the_config_and_gives_nothing() {
        let c = config();
        let mut s = fresh(&c);
        s.plots[0] = planted("gone", NOW);
        assert_eq!(s.harvest(&c, 0, NOW), Ok(Yield::default()));
        assert_eq!(s.plots[0], Plot::Empty);
        assert!(s.flowers.is_empty());
        assert_eq!(s.coins, 10);
    }
}

mod plots {
    use super::*;

    #[test]
    fn the_next_plot_has_the_price_for_its_number() {
        let c = config();
        assert_eq!(
            fresh(&c).next_plot(&c),
            Some(NextPlot {
                number: 3,
                cost: 300,
            })
        );
    }

    #[test]
    fn buying_pays_coins_and_adds_an_empty_plot_at_any_level() {
        let c = config();
        let mut s = fresh(&c);
        s.coins = 300;
        assert_eq!(s.buy_plot(&c), Ok(()));
        assert_eq!(s.coins, 0);
        assert_eq!(s.plots, [Plot::Empty, Plot::Empty, Plot::Empty]);
    }

    #[test]
    fn refuses_when_the_player_cannot_afford_it() {
        let c = config();
        let mut s = fresh(&c);
        s.coins = 299;
        assert_eq!(s.buy_plot(&c), Err(ActionError::NotEnoughCoins));
        assert_eq!(s.plots.len(), 2);
        assert_eq!(s.coins, 299);
    }

    #[test]
    fn refuses_beyond_the_maximum_number_of_plots() {
        let c = config();
        let mut s = fresh(&c);
        s.coins = 10_000;
        s.buy_plot(&c).unwrap();
        assert_eq!(s.next_plot(&c), None);
        assert_eq!(s.buy_plot(&c), Err(ActionError::PlotsMaxed));
        assert_eq!(s.coins, 9_700);
    }
}

mod unlocking {
    use super::*;

    /// 到了 slow 的解锁等级，花币够解锁
    fn ready() -> (engine::Config, PlayerState) {
        let c = config();
        let mut s = fresh(&c);
        s.level = 3;
        s.flower_coins = 60;
        (c, s)
    }

    #[test]
    fn cannot_plant_it_before_unlocking() {
        let (c, mut s) = ready();
        assert_eq!(
            s.plant(&c, 0, "slow", NOW),
            Err(ActionError::FlowerNotUnlocked)
        );
    }

    #[test]
    fn unlocking_pays_flower_coins_then_it_can_be_planted() {
        let (c, mut s) = ready();
        assert_eq!(s.unlock_flower(&c, "slow", NOW), Ok(()));
        assert_eq!(s.flower_coins, 10);
        assert_eq!(s.coins, 10);
        assert!(s.flowers["slow"].unlocked);
        assert_eq!(s.plant(&c, 0, "slow", NOW), Ok(()));
    }

    #[test]
    fn coins_do_not_count_only_flower_coins_do() {
        let (c, mut s) = ready();
        s.flower_coins = 49;
        s.coins = 1_000;
        assert_eq!(
            s.unlock_flower(&c, "slow", NOW),
            Err(ActionError::NotEnoughFlowerCoins)
        );
        assert_eq!((s.flower_coins, s.coins), (49, 1_000));
        assert_eq!(
            s.flower_status(&c, "slow", NOW),
            FlowerStatus::Purchasable { cost: 50 }
        );
    }

    #[test]
    fn refuses_below_the_flower_unlock_level() {
        let (c, mut s) = ready();
        s.level = 2;
        assert_eq!(
            s.unlock_flower(&c, "slow", NOW),
            Err(ActionError::FlowerLocked { level: 3 })
        );
        assert_eq!(s.flower_coins, 60);
    }

    #[test]
    fn refuses_a_flower_that_is_free_or_already_unlocked() {
        let (c, mut s) = ready();
        assert_eq!(
            s.unlock_flower(&c, "fast", NOW),
            Err(ActionError::AlreadyUnlocked)
        );
        s.unlock_flower(&c, "slow", NOW).unwrap();
        assert_eq!(
            s.unlock_flower(&c, "slow", NOW),
            Err(ActionError::AlreadyUnlocked)
        );
        assert_eq!(s.flower_coins, 10);
    }
}

#[test]
fn flower_status_explains_why_a_flower_cannot_be_planted() {
    let c = config();
    let mut s = fresh(&c);
    assert_eq!(s.flower_status(&c, "fast", NOW), FlowerStatus::Ok);
    assert_eq!(
        s.flower_status(&c, "slow", NOW),
        FlowerStatus::Locked { level: 3 }
    );
    assert_eq!(s.flower_status(&c, "future", NOW), FlowerStatus::Upcoming);
    assert_eq!(
        s.flower_status(&c, "limited", at(2026, 12, 10, 0, 0, 0)),
        FlowerStatus::Ended
    );
    assert_eq!(s.flower_status(&c, "nope", NOW), FlowerStatus::Unknown);
    s.level = 3;
    assert_eq!(
        s.flower_status(&c, "slow", NOW),
        FlowerStatus::Purchasable { cost: 50 }
    );
}

#[test]
fn errors_have_a_code_and_a_chinese_message() {
    let e = ActionError::FlowerLocked { level: 3 };
    assert_eq!(e.code(), "flower_locked");
    assert_eq!(e.to_string(), "3 级才能种");
    assert_eq!(ActionError::NotEnoughWater.to_string(), "水不够");
}
