//! 花瓶和插花。测试数值：basic 花瓶开局就有；fancy 要 2 级再花 30 花币买。
mod common;

use common::*;
use engine::{ActionError, Arrangement, Config, FlowerStatus, PlayerState, VaseStatus};

/// 2 级、手里有 100 花币的玩家
fn level_two() -> (Config, PlayerState) {
    let c = config();
    let mut s = fresh(&c);
    s.level = 2;
    s.flower_coins = 100;
    (c, s)
}

fn gems() -> Arrangement {
    Arrangement::new("fancy", ["gem_a1", "gem_b1", "gem_c1"])
}

mod vases {
    use super::*;

    #[test]
    fn a_new_player_has_the_free_vase_only() {
        let c = config();
        let s = fresh(&c);
        assert_eq!(s.vase_status(&c, "basic"), VaseStatus::Ok);
        assert!(s.has_vase(&c, "basic"));
        assert_eq!(s.vase_status(&c, "fancy"), VaseStatus::Locked { level: 2 });
        assert_eq!(s.vase_status(&c, "no_such_vase"), VaseStatus::Unknown);
        // 送的花瓶不用记在存档里
        assert!(s.vases.is_empty());
    }

    #[test]
    fn buying_a_vase_costs_flower_coins() {
        let (c, mut s) = level_two();
        assert_eq!(
            s.vase_status(&c, "fancy"),
            VaseStatus::Purchasable { cost: 30 }
        );
        assert_eq!(s.unlock_vase(&c, "fancy"), Ok(()));
        assert_eq!(s.flower_coins, 70);
        assert_eq!(s.vase_status(&c, "fancy"), VaseStatus::Ok);
        assert!(s.vases.contains("fancy"));
    }

    #[test]
    fn is_refused_when_it_cannot_be_bought_and_charges_nothing() {
        let (c, mut s) = level_two();
        s.flower_coins = 29;
        let before = s.clone();
        assert_eq!(
            s.unlock_vase(&c, "fancy"),
            Err(ActionError::NotEnoughFlowerCoins)
        );
        assert_eq!(
            s.unlock_vase(&c, "basic"),
            Err(ActionError::VaseAlreadyOwned)
        );
        assert_eq!(s.unlock_vase(&c, "nope"), Err(ActionError::UnknownVase));
        s.level = 1;
        assert_eq!(
            s.unlock_vase(&c, "fancy"),
            Err(ActionError::VaseLocked { level: 2 })
        );
        s.level = 2;
        assert_eq!(s, before);

        s.flower_coins = 30;
        s.unlock_vase(&c, "fancy").unwrap();
        assert_eq!(
            s.unlock_vase(&c, "fancy"),
            Err(ActionError::VaseAlreadyOwned)
        );
    }

    #[test]
    fn a_vases_flowers_wait_for_the_vase() {
        let (c, mut s) = level_two();
        // 等级够了，但还没有 fancy 花瓶：它的花种不了，也解锁不了
        assert_eq!(s.flower_status(&c, "gem_a1", NOW), FlowerStatus::NeedsVase);
        assert_eq!(s.flower_status(&c, "gem_a2", NOW), FlowerStatus::NeedsVase);
        assert_eq!(
            s.plant(&c, 0, "gem_a1", NOW),
            Err(ActionError::FlowerNeedsVase)
        );
        assert_eq!(
            s.unlock_flower(&c, "gem_a2", NOW),
            Err(ActionError::FlowerNeedsVase)
        );

        s.unlock_vase(&c, "fancy").unwrap();
        // 每个槽位的第一种花跟着花瓶就能种，其余的还要花币
        assert_eq!(s.flower_status(&c, "gem_a1", NOW), FlowerStatus::Ok);
        assert_eq!(
            s.flower_status(&c, "gem_a2", NOW),
            FlowerStatus::Purchasable { cost: 10 }
        );
        assert_eq!(s.plant(&c, 0, "gem_a1", NOW), Ok(()));
    }

    #[test]
    fn a_flower_asks_for_its_vase_before_its_level() {
        // 1 级的玩家：gem 花要 2 级，但先得有 fancy 花瓶，界面上说「要先有花瓶」
        let c = config();
        let s = fresh(&c);
        assert_eq!(s.flower_status(&c, "gem_a1", NOW), FlowerStatus::NeedsVase);
        // 有花瓶的花照旧看等级
        assert_eq!(
            s.flower_status(&c, "tall", NOW),
            FlowerStatus::Locked { level: 2 }
        );
    }
}

mod arranging {
    use super::*;

    /// fast、mid、sleepy 各 5、3、4 朵
    fn stocked() -> (Config, PlayerState) {
        let c = config();
        let mut s = fresh(&c);
        pf(&mut s, "fast").stock = 5;
        pf(&mut s, "mid").stock = 3;
        pf(&mut s, "sleepy").stock = 4;
        (c, s)
    }

    #[test]
    fn uses_one_of_each_flower_per_arrangement() {
        let (c, mut s) = stocked();
        assert_eq!(s.can_arrange(&c, &plain()), 3);
        assert_eq!(s.arrange(&c, &plain(), 2), Ok(()));
        assert_eq!(
            (s.stock("fast"), s.stock("mid"), s.stock("sleepy")),
            (3, 1, 2)
        );
        assert_eq!(s.arrangement_stock(&plain()), 2);
        assert_eq!(s.arrange(&c, &plain(), 1), Ok(()));
        assert_eq!(s.arrangement_stock(&plain()), 3);
        assert_eq!(s.can_arrange(&c, &plain()), 0);
    }

    #[test]
    fn each_combination_is_kept_apart() {
        let (c, mut s) = stocked();
        pf(&mut s, "limited").stock = 1;
        let with_limited = Arrangement::new("basic", ["fast", "limited", "sleepy"]);
        s.arrange(&c, &plain(), 1).unwrap();
        s.arrange(&c, &with_limited, 1).unwrap();
        assert_eq!(s.arrangement_stock(&plain()), 1);
        assert_eq!(s.arrangement_stock(&with_limited), 1);
        assert_eq!(s.arrangements.len(), 2);
    }

    #[test]
    fn is_refused_without_enough_flowers_and_changes_nothing() {
        let (c, mut s) = stocked();
        let before = s.clone();
        assert_eq!(s.arrange(&c, &plain(), 4), Err(ActionError::NotEnoughStock));
        assert_eq!(s.arrange(&c, &plain(), 0), Err(ActionError::BadQuantity));
        assert_eq!(s.arrange(&c, &plain(), -1), Err(ActionError::BadQuantity));
        assert_eq!(s, before);
    }

    #[test]
    fn each_flower_must_sit_in_its_own_slot() {
        let (c, mut s) = stocked();
        pf(&mut s, "gem_a1").stock = 5;
        let before = s.clone();
        for flowers in [
            // 顺序反了
            ["mid", "fast", "sleepy"],
            // 同一个槽位的两朵
            ["fast", "mid", "mid"],
            // 别的花瓶的花
            ["gem_a1", "mid", "sleepy"],
            // 没有这种花
            ["fast", "mid", "nope"],
        ] {
            let a = Arrangement::new("basic", flowers);
            assert_eq!(
                s.arrange(&c, &a, 1),
                Err(ActionError::WrongFlowerForSlot),
                "{flowers:?}"
            );
            assert_eq!(s.can_arrange(&c, &a), 0);
        }
        assert_eq!(s, before);
    }

    #[test]
    fn needs_the_vase() {
        let (c, mut s) = level_two();
        for id in ["gem_a1", "gem_b1", "gem_c1"] {
            pf(&mut s, id).stock = 2;
        }
        assert_eq!(s.arrange(&c, &gems(), 1), Err(ActionError::VaseNotBought));
        assert_eq!(s.can_arrange(&c, &gems()), 0);
        s.level = 1;
        assert_eq!(
            s.arrange(&c, &gems(), 1),
            Err(ActionError::VaseLocked { level: 2 })
        );
        let no_vase = Arrangement::new("nope", ["fast", "mid", "sleepy"]);
        assert_eq!(s.arrange(&c, &no_vase, 1), Err(ActionError::UnknownVase));

        s.level = 2;
        s.unlock_vase(&c, "fancy").unwrap();
        assert_eq!(s.arrange(&c, &gems(), 2), Ok(()));
        assert_eq!(s.arrangement_stock(&gems()), 2);
    }

    #[test]
    fn a_flower_in_stock_can_be_used_even_after_it_is_taken_down() {
        let (c, mut s) = stocked();
        pf(&mut s, "limited").stock = 1;
        let with_limited = Arrangement::new("basic", ["fast", "limited", "sleepy"]);
        // limited 12 月 10 日下架；插花不看时间，手里有花就行
        assert_eq!(s.arrange(&c, &with_limited, 1), Ok(()));
    }

    #[test]
    fn arrangements_survive_saving_and_loading() {
        let (c, mut s) = stocked();
        s.arrange(&c, &plain(), 2).unwrap();
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(
            json["arrangements"],
            serde_json::json!([
                { "vase_id": "basic", "flowers": ["fast", "mid", "sleepy"], "qty": 2 }
            ])
        );
        let back: PlayerState = serde_json::from_value(json).unwrap();
        assert_eq!(back, s);
    }
}
