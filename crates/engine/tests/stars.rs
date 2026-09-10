//! 测试花的升星数值都一样：升星 2/5、4/10、8/20（精华/金币），刷新 3 金币，
//! buff：精华、金币 1–5，时间 10/15/20/25/30%。5 级开放升星。
mod common;

use common::*;
use engine::{
    ActionError, Buff, BuffTotals, BuffType, Config, PendingReroll, PlayerState, StarCost, Yield,
    roll_buff,
};

const WEIGHTS: [u32; 5] = [50, 25, 15, 7, 3];

fn b(kind: BuffType, tier: u8) -> Buff {
    Buff { kind, tier }
}

/// 到了升星等级、手里有金币、fast 有 100 精华
fn starter() -> (Config, PlayerState) {
    let c = config();
    let mut s = fresh(&c);
    s.level = 5;
    s.coins = 100;
    pf(&mut s, "fast").essence = 100;
    (c, s)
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

mod star_up {
    use super::*;

    #[test]
    fn is_refused_below_the_open_level_and_charges_nothing() {
        let (c, mut s) = starter();
        s.level = 4;
        let before = s.clone();
        assert_eq!(
            s.star_up(&c, "fast", &mut rng_of(&[0.0])),
            Err(ActionError::StarsLocked { level: 5 })
        );
        assert_eq!(s, before);
    }

    #[test]
    fn works_with_exactly_enough_essence_and_coins() {
        let (c, mut s) = starter();
        pf(&mut s, "fast").essence = 2;
        s.coins = 5;
        assert_eq!(
            s.star_up(&c, "fast", &mut rng_of(&[0.5, 0.0])),
            Ok(b(BuffType::Coins, 1))
        );
        assert_eq!(s.essence("fast"), 0);
        assert_eq!(s.coins, 0);
        assert_eq!(s.buffs("fast"), [b(BuffType::Coins, 1)]);
    }

    #[test]
    fn is_refused_without_enough_essence_or_coins_and_charges_nothing() {
        let (c, mut s) = starter();
        pf(&mut s, "fast").essence = 1;
        assert_eq!(
            s.star_up(&c, "fast", &mut rng_of(&[0.0])),
            Err(ActionError::NotEnoughEssence)
        );
        pf(&mut s, "fast").essence = 2;
        s.coins = 4;
        assert_eq!(
            s.star_up(&c, "fast", &mut rng_of(&[0.0])),
            Err(ActionError::NotEnoughCoins)
        );
        assert_eq!((s.essence("fast"), s.coins), (2, 4));
        assert!(s.buffs("fast").is_empty());
    }

    #[test]
    fn costs_the_next_stars_price_and_stops_at_3_stars() {
        let (c, mut s) = starter();
        let rng = &mut rng_of(&[0.0]);
        assert_eq!(
            s.next_star_cost(&c, "fast"),
            Some(StarCost {
                essence: 2,
                coins: 5,
            })
        );
        s.star_up(&c, "fast", rng).unwrap();
        assert_eq!(
            s.next_star_cost(&c, "fast"),
            Some(StarCost {
                essence: 4,
                coins: 10,
            })
        );
        s.star_up(&c, "fast", rng).unwrap();
        s.star_up(&c, "fast", rng).unwrap();
        assert_eq!(s.buffs("fast").len(), 3);
        assert_eq!(s.next_star_cost(&c, "fast"), None);
        assert_eq!(s.star_up(&c, "fast", rng), Err(ActionError::MaxStars));
        assert_eq!(s.coins, 100 - 5 - 10 - 20);
        assert_eq!(s.essence("fast"), 100 - 2 - 4 - 8);
    }

    #[test]
    fn is_refused_for_a_flower_that_is_not_in_the_config() {
        let (c, mut s) = starter();
        assert_eq!(
            s.star_up(&c, "gone", &mut rng_of(&[0.0])),
            Err(ActionError::UnknownFlower)
        );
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
        // 升星刷出 3 级金币 buff（+3）
        s.star_up(&c, "fast", &mut rng_of(&[0.5, 0.8])).unwrap();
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
            Err(ActionError::StarsLocked { level: 5 })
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
