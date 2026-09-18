//! 市场。测试数值：一组 4 个，上架 600 秒后卖出；开局 2 个市场位，
//! 第 3、4 个要 100、400 金币；收金币时另给售价 10% 的经验（向上取整）。
mod common;

use common::*;
use engine::{ActionError, Arrangement, Config, MarketSlot, NextMarketSlot, PlayerState, Sale};

const SOLD: i64 = NOW + 600_000;

/// 库存里有 9 个最普通的花艺（单价 14，一组 56）
fn stocked() -> (Config, PlayerState) {
    let c = config();
    let mut s = fresh(&c);
    s.arrangements.insert(plain(), 9);
    (c, s)
}

/// slot 0 已经上架了一组
fn listed() -> (Config, PlayerState) {
    let (c, mut s) = stocked();
    s.market_list(&c, 0, &plain(), NOW).unwrap();
    (c, s)
}

mod listing {
    use super::*;

    #[test]
    fn a_new_player_has_the_free_slots_empty() {
        let c = config();
        let s = fresh(&c);
        assert_eq!(s.market, [MarketSlot::Empty, MarketSlot::Empty]);
    }

    #[test]
    fn takes_a_group_out_of_stock_and_fixes_the_price() {
        let (c, mut s) = stocked();
        assert_eq!(s.market_list(&c, 1, &plain(), NOW), Ok(56));
        assert_eq!(s.arrangement_stock(&plain()), 5);
        assert_eq!(
            s.market[1],
            MarketSlot::Listed {
                arrangement: plain(),
                qty: 4,
                price: 56,
                listed_at: NOW,
                ready_at: SOLD,
            }
        );
        assert_eq!(s.market[1].ready_at(), Some(SOLD));
        assert_eq!(s.market[0], MarketSlot::Empty);
        // 上架不给金币
        assert_eq!(s.coins, 10);
    }

    #[test]
    fn a_better_vase_sells_for_more() {
        let c = config();
        let mut s = fresh(&c);
        let gems = Arrangement::new("fancy", ["gem_a1", "gem_b1", "gem_c1"]);
        s.arrangements.insert(gems.clone(), 4);
        // (10 + 10 + 10) × 150% × 4
        assert_eq!(s.market_list(&c, 0, &gems, NOW), Ok(180));
        assert!(s.arrangements.is_empty());
    }

    #[test]
    fn is_refused_without_a_whole_group_and_changes_nothing() {
        let (c, mut s) = stocked();
        s.arrangements.insert(plain(), 3);
        let before = s.clone();
        assert_eq!(
            s.market_list(&c, 0, &plain(), NOW),
            Err(ActionError::NotEnoughArrangements)
        );
        let other = Arrangement::new("basic", ["fast", "limited", "sleepy"]);
        assert_eq!(
            s.market_list(&c, 0, &other, NOW),
            Err(ActionError::NotEnoughArrangements)
        );
        assert_eq!(s, before);
    }

    #[test]
    fn is_refused_for_a_busy_or_missing_slot() {
        let (c, mut s) = listed();
        let before = s.clone();
        assert_eq!(
            s.market_list(&c, 0, &plain(), NOW),
            Err(ActionError::MarketSlotBusy)
        );
        assert_eq!(
            s.market_list(&c, 2, &plain(), NOW),
            Err(ActionError::NoSuchMarketSlot)
        );
        assert_eq!(s, before);
        // 卖出了还没收，位子也还占着
        assert_eq!(
            s.market_list(&c, 0, &plain(), SOLD),
            Err(ActionError::MarketSlotBusy)
        );
    }
}

mod collecting {
    use super::*;

    #[test]
    fn pays_the_price_once_it_is_sold_and_frees_the_slot() {
        let (c, mut s) = listed();
        // 56 金币，经验 5.6 → 6
        assert_eq!(s.market_collect(&c, 0, SOLD), Ok(Sale { coins: 56, xp: 6 }));
        assert_eq!(s.coins, 10 + 56);
        // 6 经验：1→2 级用 2，2→3 级用 4
        assert_eq!((s.level, s.xp), (3, 0));
        assert_eq!(s.market[0], MarketSlot::Empty);
        assert_eq!(
            s.market_collect(&c, 0, SOLD),
            Err(ActionError::MarketSlotEmpty)
        );
    }

    #[test]
    fn can_wait_as_long_as_the_player_likes() {
        let (c, mut s) = listed();
        let next_week = SOLD + 7 * 24 * 3_600_000;
        assert_eq!(s.market_collect(&c, 0, next_week).map(|s| s.coins), Ok(56));
    }

    #[test]
    fn is_refused_before_it_is_sold() {
        let (c, mut s) = listed();
        let before = s.clone();
        assert_eq!(
            s.market_collect(&c, 0, SOLD - 1),
            Err(ActionError::NotSoldYet)
        );
        assert_eq!(
            s.market_collect(&c, 1, SOLD),
            Err(ActionError::MarketSlotEmpty)
        );
        assert_eq!(
            s.market_collect(&c, 5, SOLD),
            Err(ActionError::NoSuchMarketSlot)
        );
        assert_eq!(s, before);
    }

    #[test]
    fn the_price_stays_as_listed_when_the_numbers_change() {
        let (_, mut s) = listed();
        let mut flowers = flowers();
        for f in &mut flowers {
            f.value *= 10;
        }
        let dearer = Config::new(rules(), flowers, vases(), level_xp(), plot_costs()).unwrap();
        assert_eq!(s.market_collect(&dearer, 0, SOLD).map(|s| s.coins), Ok(56));
    }
}

mod cancelling {
    use super::*;

    #[test]
    fn throws_the_group_away_for_nothing() {
        let (_, mut s) = listed();
        assert_eq!(s.market_cancel(0, SOLD - 1), Ok(()));
        assert_eq!(s.market[0], MarketSlot::Empty);
        // 花艺不退，金币不给
        assert_eq!(s.arrangement_stock(&plain()), 5);
        assert_eq!(s.coins, 10);
    }

    #[test]
    fn is_refused_once_sold_or_for_an_empty_slot() {
        let (_, mut s) = listed();
        let before = s.clone();
        assert_eq!(s.market_cancel(0, SOLD), Err(ActionError::AlreadySold));
        assert_eq!(s.market_cancel(1, NOW), Err(ActionError::MarketSlotEmpty));
        assert_eq!(s.market_cancel(2, NOW), Err(ActionError::NoSuchMarketSlot));
        assert_eq!(s, before);
    }
}

mod slots {
    use super::*;

    #[test]
    fn more_slots_are_bought_with_coins_in_order() {
        let c = config();
        let mut s = fresh(&c);
        s.coins = 500;
        assert_eq!(
            s.next_market_slot(&c),
            Some(NextMarketSlot {
                number: 3,
                cost: 100
            })
        );
        assert_eq!(s.buy_market_slot(&c), Ok(()));
        assert_eq!((s.coins, s.market.len()), (400, 3));
        assert_eq!(
            s.next_market_slot(&c),
            Some(NextMarketSlot {
                number: 4,
                cost: 400
            })
        );
        assert_eq!(s.buy_market_slot(&c), Ok(()));
        assert_eq!((s.coins, s.market.len()), (0, 4));
        assert_eq!(s.market[3], MarketSlot::Empty);

        assert_eq!(s.next_market_slot(&c), None);
        assert_eq!(s.buy_market_slot(&c), Err(ActionError::MarketSlotsMaxed));
    }

    #[test]
    fn is_refused_without_enough_coins() {
        let c = config();
        let mut s = fresh(&c);
        s.coins = 99;
        let before = s.clone();
        assert_eq!(s.buy_market_slot(&c), Err(ActionError::NotEnoughCoins));
        assert_eq!(s, before);
    }

    #[test]
    fn a_bought_slot_works_like_the_free_ones() {
        let (c, mut s) = stocked();
        s.coins = 100;
        s.buy_market_slot(&c).unwrap();
        assert_eq!(s.market_list(&c, 2, &plain(), NOW), Ok(56));
        assert_eq!(s.market_list(&c, 0, &plain(), NOW + 1), Ok(56));
        assert_eq!(s.arrangement_stock(&plain()), 1);
        assert_eq!(s.market_collect(&c, 2, SOLD).map(|s| s.coins), Ok(56));
        assert_eq!(s.market_collect(&c, 0, SOLD), Err(ActionError::NotSoldYet));
    }

    #[test]
    fn the_market_survives_saving_and_loading() {
        let (_, s) = listed();
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["market"][1], serde_json::json!({ "state": "empty" }));
        assert_eq!(json["market"][0]["state"], "listed");
        assert_eq!(json["market"][0]["price"], 56);
        let back: PlayerState = serde_json::from_value(json).unwrap();
        assert_eq!(back, s);
    }
}
