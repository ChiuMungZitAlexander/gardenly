//! 测试花的升级数值都一样：升到 2、3、4、5、6 级各要 1/2、2/5、4/10、8/20、16/40（精华/金币），
//! 最高 6 级；3、4、5 级各得一颗星，3、5、6 级各多收 1 朵。刷新 3 金币，
//! buff：精华、金币 1–5，时间 10/15/20/25/30%。玩家 5 级开放给花升级。
mod common;

use common::*;
use engine::{
    ActionError, Buff, BuffTotals, BuffType, Config, LevelCost, LevelUp, PendingReroll,
    PlayerState, Yield, roll_buff,
};

const WEIGHTS: [u32; 5] = [50, 25, 15, 7, 3];

fn b(kind: BuffType, tier: u8) -> Buff {
    Buff { kind, tier }
}

fn cost(essence: i64, coins: i64) -> LevelCost {
    LevelCost { essence, coins }
}

/// 到了开放升级的等级、手里有金币、fast 有 100 精华
fn starter() -> (Config, PlayerState) {
    let c = config();
    let mut s = fresh(&c);
    s.level = 5;
    s.coins = 100;
    pf(&mut s, "fast").essence = 100;
    (c, s)
}

/// 把 fast 升到 level 级；随机数都取 0.0（精华 1 级 buff）
fn raise(c: &Config, s: &mut PlayerState, level: i64) {
    while s.flower_level("fast") < level {
        s.level_up(c, "fast", &mut rng_of(&[0.0])).unwrap();
    }
}

#[test]
fn harvest_drops_the_flowers_own_essence() {
    let c = config();
    let mut s = fresh(&c);
    grow(&c, &mut s, 0, "fast", NOW);
    s.harvest(&c, 0, NOW + 10_000).unwrap();
    assert_eq!(s.essence("fast"), 1);
    assert_eq!(s.essence("mid"), 0);
}

mod roll {
    use super::*;

    #[test]
    fn picks_the_type_from_the_first_number() {
        let kind = |r| roll_buff(&WEIGHTS, 1, &mut rng_of(&[r, 0.0])).kind;
        assert_eq!(kind(0.0), BuffType::Essence);
        assert_eq!(kind(0.34), BuffType::Coins);
        assert_eq!(kind(0.999_999), BuffType::Grow);
    }

    #[test]
    fn picks_the_tier_by_weight_never_below_the_minimum() {
        let tier = |min, r| roll_buff(&WEIGHTS, min, &mut rng_of(&[0.0, r])).tier;
        assert_eq!(tier(1, 0.49), 1);
        assert_eq!(tier(1, 0.5), 2);
        assert_eq!(tier(1, 0.9699), 4);
        assert_eq!(tier(1, 0.97), 5);
        assert_eq!(tier(4, 0.69), 4);
        assert_eq!(tier(4, 0.7), 5);
        assert_eq!(tier(5, 0.0), 5);
        assert_eq!(tier(5, 0.999_999), 5);
    }
}

mod level_up {
    use super::*;

    #[test]
    fn a_new_flower_is_level_1() {
        let c = config();
        let s = fresh(&c);
        assert_eq!(s.flower_level("fast"), 1);
        assert_eq!(s.flower_level("never_seen"), 1);
        assert_eq!(s.next_level_cost(&c, "fast"), Some(cost(1, 2)));
    }

    #[test]
    fn is_refused_below_the_open_level_and_charges_nothing() {
        let (c, mut s) = starter();
        s.level = 4;
        let before = s.clone();
        assert_eq!(
            s.level_up(&c, "fast", &mut rng_of(&[0.0])),
            Err(ActionError::UpgradesLocked { level: 5 })
        );
        assert_eq!(s, before);
    }

    #[test]
    fn works_with_exactly_enough_essence_and_coins() {
        let (c, mut s) = starter();
        pf(&mut s, "fast").essence = 1;
        s.coins = 2;
        assert_eq!(
            s.level_up(&c, "fast", &mut rng_of(&[0.5, 0.0])),
            Ok(LevelUp {
                level: 2,
                buff: None,
            })
        );
        assert_eq!(s.flower_level("fast"), 2);
        assert_eq!(s.essence("fast"), 0);
        assert_eq!(s.coins, 0);
        // 2 级没有星
        assert!(s.buffs("fast").is_empty());
    }

    #[test]
    fn is_refused_without_enough_essence_or_coins_and_charges_nothing() {
        let (c, mut s) = starter();
        pf(&mut s, "fast").essence = 0;
        assert_eq!(
            s.level_up(&c, "fast", &mut rng_of(&[0.0])),
            Err(ActionError::NotEnoughEssence)
        );
        pf(&mut s, "fast").essence = 1;
        s.coins = 1;
        assert_eq!(
            s.level_up(&c, "fast", &mut rng_of(&[0.0])),
            Err(ActionError::NotEnoughCoins)
        );
        assert_eq!((s.essence("fast"), s.coins), (1, 1));
        assert_eq!(s.flower_level("fast"), 1);
    }

    #[test]
    fn a_star_level_opens_a_buff_slot_with_a_random_buff() {
        let (c, mut s) = starter();
        raise(&c, &mut s, 2);
        // 3 级是第一颗星：0.5 → 金币，0.8 → 3 级
        assert_eq!(
            s.level_up(&c, "fast", &mut rng_of(&[0.5, 0.8])),
            Ok(LevelUp {
                level: 3,
                buff: Some(b(BuffType::Coins, 3)),
            })
        );
        assert_eq!(s.buffs("fast"), [b(BuffType::Coins, 3)]);
    }

    #[test]
    fn levels_without_a_star_use_no_random_numbers() {
        let (c, mut s) = starter();
        // 只有一个随机数可用：升到 2 级不取随机数，否则 3 级的 buff 会变
        let mut rng = rng_of(&[0.99, 0.0]);
        s.level_up(&c, "fast", &mut rng).unwrap();
        let up = s.level_up(&c, "fast", &mut rng).unwrap();
        assert_eq!(up.buff, Some(b(BuffType::Grow, 1)));
    }

    #[test]
    fn costs_the_next_levels_price_and_stops_at_the_top_level() {
        let (c, mut s) = starter();
        let rng = &mut rng_of(&[0.0]);
        let mut stars = Vec::new();
        for (level, price) in [(2, cost(1, 2)), (3, cost(2, 5)), (4, cost(4, 10))] {
            assert_eq!(s.next_level_cost(&c, "fast"), Some(price));
            assert_eq!(s.level_up(&c, "fast", rng).unwrap().level, level);
            stars.push(s.buffs("fast").len());
        }
        s.level_up(&c, "fast", rng).unwrap();
        s.level_up(&c, "fast", rng).unwrap();
        // 2 级没有星，3、4、5 级各一颗，6 级没有
        assert_eq!(stars, [0, 1, 2]);
        assert_eq!(s.flower_level("fast"), 6);
        assert_eq!(s.buffs("fast").len(), 3);
        assert_eq!(s.next_level_cost(&c, "fast"), None);
        assert_eq!(
            s.level_up(&c, "fast", rng),
            Err(ActionError::MaxFlowerLevel)
        );
        assert_eq!(s.coins, 100 - 2 - 5 - 10 - 20 - 40);
        assert_eq!(s.essence("fast"), 100 - 1 - 2 - 4 - 8 - 16);
    }

    #[test]
    fn each_flower_has_its_own_level() {
        let (c, mut s) = starter();
        raise(&c, &mut s, 3);
        assert_eq!(s.flower_level("fast"), 3);
        assert_eq!(s.flower_level("mid"), 1);
        // mid 没有精华
        assert_eq!(
            s.level_up(&c, "mid", &mut rng_of(&[0.0])),
            Err(ActionError::NotEnoughEssence)
        );
    }

    #[test]
    fn is_refused_for_a_flower_that_is_not_in_the_config() {
        let (c, mut s) = starter();
        assert_eq!(
            s.level_up(&c, "gone", &mut rng_of(&[0.0])),
            Err(ActionError::UnknownFlower)
        );
    }

    #[test]
    fn the_level_survives_saving_and_loading() {
        let (c, mut s) = starter();
        raise(&c, &mut s, 4);
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["flowers"]["fast"]["level"], 4);
        let back: PlayerState = serde_json::from_value(json).unwrap();
        assert_eq!(back, s);
    }
}

mod harvest_bonus {
    use super::*;

    #[test]
    fn some_levels_add_a_flower_to_every_harvest() {
        let (c, mut s) = starter();
        pf(&mut s, "mid").essence = 100;
        // mid 每次收 2 朵；3、5、6 级各多收 1 朵
        let mut qty = vec![s.harvest_yield(&c, "mid").qty];
        for _ in 2..=6 {
            s.level_up(&c, "mid", &mut rng_of(&[0.0])).unwrap();
            qty.push(s.harvest_yield(&c, "mid").qty);
        }
        assert_eq!(qty, [2, 2, 3, 3, 4, 5]);
        grow(&c, &mut s, 0, "mid", NOW);
        assert_eq!(s.harvest(&c, 0, NOW + 20_000).unwrap().qty, 5);
        assert_eq!(s.stock("mid"), 5);
        // 别的花不受影响
        assert_eq!(s.harvest_yield(&c, "fast").qty, 1);
    }

    #[test]
    fn the_bonus_levels_come_from_the_rules() {
        let mut r = rules();
        r.flower_bonus_levels = vec![2];
        let c = Config::new(r, flowers(), vases(), level_xp(), plot_costs()).unwrap();
        let mut s = fresh(&c);
        pf(&mut s, "fast").level = 6;
        assert_eq!(s.harvest_yield(&c, "fast").qty, 2);
        pf(&mut s, "fast").level = 1;
        assert_eq!(s.harvest_yield(&c, "fast").qty, 1);
    }

    #[test]
    fn a_level_gained_while_the_flower_grows_counts_at_harvest() {
        let (c, mut s) = starter();
        grow(&c, &mut s, 0, "fast", NOW);
        raise(&c, &mut s, 3);
        assert_eq!(s.harvest(&c, 0, NOW + 10_000).unwrap().qty, 2);
    }
}

mod buff_effects {
    use super::*;

    #[test]
    fn coin_and_essence_buffs_change_what_a_harvest_pays() {
        let c = config();
        let mut s = fresh(&c);
        pf(&mut s, "fast").buffs = vec![
            b(BuffType::Coins, 2),
            b(BuffType::Coins, 1),
            b(BuffType::Essence, 3),
        ];
        let expected = Yield {
            qty: 1,
            coins: 3 + 2 + 1,
            essence: 1 + 3,
            xp: 1,
        };
        assert_eq!(s.harvest_yield(&c, "fast"), expected);
        grow(&c, &mut s, 0, "fast", NOW);
        assert_eq!(s.harvest(&c, 0, NOW + 10_000), Ok(expected));
        assert_eq!(s.coins, 10 + 6);
        assert_eq!(s.essence("fast"), 4);
    }

    #[test]
    fn grow_buffs_only_shorten_flowers_watered_afterwards() {
        let c = config();
        let mut s = fresh(&c);
        grow(&c, &mut s, 0, "fast", NOW);
        s.plant(&c, 1, "fast", NOW).unwrap();
        pf(&mut s, "fast").buffs = vec![b(BuffType::Grow, 3)];
        // 已经在长的不变；播了种还没浇水的，浇水时按新的 buff 算
        assert_eq!(s.plots[0].ready_at(), Some(NOW + 10_000));
        s.water_plot(&c, 1, NOW).unwrap();
        assert_eq!(s.plots[1].ready_at(), Some(NOW + 8_000));
    }

    #[test]
    fn a_star_gained_while_the_flower_grows_counts_at_harvest() {
        let (c, mut s) = starter();
        grow(&c, &mut s, 0, "fast", NOW);
        raise(&c, &mut s, 2);
        // 升到 3 级得星，刷出 3 级金币 buff（+3）
        s.level_up(&c, "fast", &mut rng_of(&[0.5, 0.8])).unwrap();
        assert_eq!(s.buffs("fast"), [b(BuffType::Coins, 3)]);
        let coins = s.coins;
        assert_eq!(s.harvest(&c, 0, NOW + 10_000).unwrap().coins, 3 + 3);
        assert_eq!(s.coins, coins + 6);
    }

    #[test]
    fn three_top_grow_buffs_take_off_at_most_90_percent() {
        let c = config();
        let mut s = fresh(&c);
        pf(&mut s, "fast").buffs = vec![b(BuffType::Grow, 5); 3];
        assert_eq!(s.grow_ms(&c, "fast"), 1_000);
    }

    #[test]
    fn buff_totals_ignore_a_flower_that_is_not_in_the_config() {
        let c = config();
        let mut s = fresh(&c);
        pf(&mut s, "gone").buffs = vec![b(BuffType::Coins, 5)];
        assert_eq!(s.buff_totals(&c, "gone"), BuffTotals::default());
    }
}

mod reroll {
    use super::*;

    /// fast 有一星（2 级精华），金币正好够刷新一次
    fn with_buff() -> (Config, PlayerState) {
        let (c, mut s) = starter();
        pf(&mut s, "fast").buffs = vec![b(BuffType::Essence, 2)];
        s.coins = 3;
        (c, s)
    }

    #[test]
    fn charges_coins_and_waits_for_a_decision() {
        let (c, mut s) = with_buff();
        assert_eq!(
            s.reroll(&c, "fast", 0, &mut rng_of(&[0.99, 0.0])),
            Ok(b(BuffType::Grow, 2))
        );
        assert_eq!(s.coins, 0);
        assert_eq!(
            s.pending_reroll,
            Some(PendingReroll {
                flower_id: "fast".to_owned(),
                slot: 0,
                buff: b(BuffType::Grow, 2),
            })
        );
        assert_eq!(s.buffs("fast"), [b(BuffType::Essence, 2)]);
    }

    #[test]
    fn is_refused_for_an_empty_slot_without_charging() {
        let (c, mut s) = with_buff();
        assert_eq!(
            s.reroll(&c, "fast", 1, &mut rng_of(&[0.0])),
            Err(ActionError::NoBuffInSlot)
        );
        assert_eq!(s.coins, 3);
    }

    #[test]
    fn is_refused_without_enough_coins() {
        let (c, mut s) = with_buff();
        s.coins = 2;
        assert_eq!(
            s.reroll(&c, "fast", 0, &mut rng_of(&[0.0])),
            Err(ActionError::NotEnoughCoins)
        );
        assert_eq!(s.coins, 2);
        assert_eq!(s.pending_reroll, None);
    }

    #[test]
    fn is_refused_below_the_open_level() {
        let (c, mut s) = with_buff();
        s.level = 4;
        assert_eq!(
            s.reroll(&c, "fast", 0, &mut rng_of(&[0.0])),
            Err(ActionError::UpgradesLocked { level: 5 })
        );
    }

    #[test]
    fn is_refused_while_another_candidate_is_waiting_without_charging() {
        let (c, mut s) = with_buff();
        s.coins = 100;
        s.reroll(&c, "fast", 0, &mut rng_of(&[0.99, 0.0])).unwrap();
        assert_eq!(
            s.reroll(&c, "fast", 0, &mut rng_of(&[0.0])),
            Err(ActionError::RerollPending)
        );
        assert_eq!(s.coins, 97);
        assert_eq!(
            s.pending_reroll.as_ref().map(|p| p.buff),
            Some(b(BuffType::Grow, 2))
        );
    }

    #[test]
    fn replacing_puts_the_candidate_in_the_slot() {
        let (c, mut s) = with_buff();
        s.reroll(&c, "fast", 0, &mut rng_of(&[0.99, 0.0])).unwrap();
        assert_eq!(s.resolve_reroll(true), Ok(()));
        assert_eq!(s.buffs("fast"), [b(BuffType::Grow, 2)]);
        assert_eq!(s.pending_reroll, None);
    }

    #[test]
    fn keeping_drops_the_candidate() {
        let (c, mut s) = with_buff();
        s.reroll(&c, "fast", 0, &mut rng_of(&[0.99, 0.0])).unwrap();
        assert_eq!(s.resolve_reroll(false), Ok(()));
        assert_eq!(s.buffs("fast"), [b(BuffType::Essence, 2)]);
        assert_eq!(s.pending_reroll, None);
    }

    #[test]
    fn there_is_nothing_to_decide_without_a_candidate() {
        let c = config();
        assert_eq!(
            fresh(&c).resolve_reroll(true),
            Err(ActionError::NoPendingReroll)
        );
    }
}
