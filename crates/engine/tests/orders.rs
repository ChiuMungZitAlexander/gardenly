//! 测试数值：一张订单要 1/2/3 种花的权重 50/30/20，每种花 1 到 3 次收获的量，
//! 花币 = 金币 × 10%，经验 = 金币 × 20%（都向上取整），交单或拒绝后冷却 10 秒。
mod common;

use std::collections::HashSet;

use common::*;
use engine::{ActionError, Config, Order, OrderItem, OrderSlot, PlayerState, Reward, SeededRng};

fn item(flower_id: &str, qty: i64) -> OrderItem {
    OrderItem {
        flower_id: flower_id.to_owned(),
        qty,
    }
}

fn open(s: &PlayerState, slot: usize) -> &Order {
    match &s.orders[slot] {
        OrderSlot::Open(order) => order,
        other => panic!("slot {slot} has no order: {other:?}"),
    }
}

/// 三个位都有订单的新玩家
fn with_orders() -> (Config, PlayerState) {
    let c = config();
    let mut s = fresh(&c);
    s.refresh_orders(&c, NOW, &mut SeededRng::new(1));
    (c, s)
}

/// 把 slot 0 换成一张固定的订单：fast 3 朵、mid 2 朵
fn fixed_order(s: &mut PlayerState) {
    s.orders[0] = OrderSlot::Open(Order {
        items: vec![item("fast", 3), item("mid", 2)],
        reward: Reward {
            coins: 23,
            flower_coins: 3,
            xp: 5,
        },
        created_at: NOW,
    });
}

mod generating {
    use super::*;

    #[test]
    fn a_new_player_gets_three_orders_right_away() {
        let c = config();
        let mut s = fresh(&c);
        assert_eq!(s.refresh_orders(&c, NOW, &mut SeededRng::new(1)), [0, 1, 2]);
        assert!(s.orders.iter().all(|o| matches!(o, OrderSlot::Open(_))));
        assert_eq!(s.next_order_at(), None);
    }

    #[test]
    fn picks_kinds_flowers_and_amounts_from_the_random_numbers() {
        let c = config();
        let mut s = fresh(&c);
        s.orders = std::array::from_fn(|i| {
            if i == 0 {
                OrderSlot::Cooling { ready_at: NOW }
            } else {
                OrderSlot::Cooling {
                    ready_at: NOW + 1_000,
                }
            }
        });
        // 能种的花按配置顺序是 fast、limited、mid、sleepy。
        // 0.6 → 2 种；0.0 → fast；0.5 → 剩下 [sleepy, limited, mid] 里的 limited；
        // fast 0.99 → 3 次收获；limited 0.0 → 1 次。
        let rng = &mut rng_of(&[0.6, 0.0, 0.5, 0.99, 0.0]);
        assert_eq!(s.refresh_orders(&c, NOW, rng), [0]);
        assert_eq!(
            *open(&s, 0),
            Order {
                items: vec![item("fast", 3), item("limited", 1)],
                // 金币 3×5 + 1×5 = 20，花币 20×10% = 2，经验 20×20% = 4
                reward: Reward {
                    coins: 20,
                    flower_coins: 2,
                    xp: 4,
                },
                created_at: NOW,
            }
        );
        assert_eq!(s.next_order_at(), Some(NOW + 1_000));
    }

    #[test]
    fn amounts_are_in_whole_harvests_of_each_flower() {
        let c = config();
        let mut s = fresh(&c);
        // 1 种花；mid（每次收 2 朵）；2 次收获
        let rng = &mut rng_of(&[0.0, 0.5, 0.5]);
        s.refresh_orders(&c, NOW, rng);
        assert_eq!(open(&s, 0).items, [item("mid", 4)]);
        assert_eq!(open(&s, 0).reward.coins, 4 * 4);
    }

    #[test]
    fn rewards_round_up() {
        let c = config();
        let mut s = fresh(&c);
        // 1 种花，fast，1 次收获：金币 5，花币 0.5 → 1，经验 1
        s.refresh_orders(&c, NOW, &mut rng_of(&[0.0]));
        assert_eq!(
            open(&s, 0).reward,
            Reward {
                coins: 5,
                flower_coins: 1,
                xp: 1,
            }
        );
    }

    #[test]
    fn only_use_flowers_the_player_can_plant_now() {
        let c = config();
        let mut s = fresh(&c);
        let mut rng = SeededRng::new(7);
        let mut seen = HashSet::new();
        for _ in 0..300 {
            s.orders = std::array::from_fn(|_| OrderSlot::Cooling { ready_at: NOW });
            s.refresh_orders(&c, NOW, &mut rng);
            for slot in 0..3 {
                let order = open(&s, slot);
                let ids: Vec<_> = order.items.iter().map(|i| i.flower_id.clone()).collect();
                let distinct: HashSet<_> = ids.iter().collect();
                assert!((1..=3).contains(&ids.len()));
                assert_eq!(distinct.len(), ids.len(), "no flower twice: {ids:?}");
                for i in &order.items {
                    let per_harvest = c.flower(&i.flower_id).unwrap().harvest_qty;
                    assert!((1..=3).contains(&(i.qty / per_harvest)));
                    assert_eq!(i.qty % per_harvest, 0);
                }
                seen.extend(ids);
            }
        }
        // slow 等级不够，future 还没上线
        let expected: HashSet<_> = ["fast", "limited", "mid", "sleepy"]
            .map(String::from)
            .into();
        assert_eq!(seen, expected);
    }

    #[test]
    fn a_flower_bought_with_flower_coins_joins_the_orders() {
        let c = config();
        let mut s = fresh(&c);
        s.level = 3;
        s.flower_coins = 50;
        let mut rng = SeededRng::new(3);
        let has_slow = |s: &mut PlayerState, rng: &mut SeededRng| {
            (0..100).any(|_| {
                s.orders = std::array::from_fn(|_| OrderSlot::Cooling { ready_at: NOW });
                s.refresh_orders(&c, NOW, rng);
                (0..3).any(|i| open(s, i).items.iter().any(|it| it.flower_id == "slow"))
            })
        };
        assert!(!has_slow(&mut s, &mut rng));
        s.unlock_flower(&c, "slow", NOW).unwrap();
        assert!(has_slow(&mut s, &mut rng));
    }

    #[test]
    fn asks_for_no_more_kinds_than_the_player_has() {
        let c = Config::new(
            rules(),
            vec![flower("only", |_| {})],
            level_xp(),
            plot_costs(),
        )
        .unwrap();
        let mut s = fresh(&c);
        // 0.99 → 想要 3 种，但只有 1 种能种
        s.refresh_orders(&c, NOW, &mut rng_of(&[0.99, 0.0, 0.0]));
        assert_eq!(open(&s, 0).items, [item("only", 1)]);
    }

    #[test]
    fn waits_when_no_flower_can_be_planted() {
        let c = config();
        let early = at(2026, 11, 30, 0, 0, 0);
        let mut s = PlayerState::new(&c, early);
        assert!(
            s.refresh_orders(&c, early, &mut SeededRng::new(1))
                .is_empty()
        );
        assert_eq!(s.next_order_at(), Some(early));
        assert_eq!(s.refresh_orders(&c, NOW, &mut SeededRng::new(1)), [0, 1, 2]);
    }
}

mod completing {
    use super::*;

    #[test]
    fn takes_the_flowers_pays_the_reward_and_cools_down() {
        let (c, mut s) = with_orders();
        fixed_order(&mut s);
        pf(&mut s, "fast").stock = 5;
        pf(&mut s, "mid").stock = 2;
        assert_eq!(
            s.complete_order(&c, 0, NOW + 1_000),
            Ok(Reward {
                coins: 23,
                flower_coins: 3,
                xp: 5,
            })
        );
        assert_eq!((s.stock("fast"), s.stock("mid")), (2, 0));
        assert_eq!((s.coins, s.flower_coins), (10 + 23, 3));
        // 5 经验：1→2 级用 2，剩 3
        assert_eq!((s.level, s.xp), (2, 3));
        assert_eq!(
            s.orders[0],
            OrderSlot::Cooling {
                ready_at: NOW + 11_000,
            }
        );
    }

    #[test]
    fn a_new_order_comes_after_the_cooldown() {
        let (c, mut s) = with_orders();
        fixed_order(&mut s);
        pf(&mut s, "fast").stock = 3;
        pf(&mut s, "mid").stock = 2;
        s.complete_order(&c, 0, NOW).unwrap();
        assert_eq!(s.next_order_at(), Some(NOW + 10_000));
        let rng = &mut SeededRng::new(9);
        assert!(s.refresh_orders(&c, NOW + 9_999, rng).is_empty());
        assert_eq!(s.refresh_orders(&c, NOW + 10_000, rng), [0]);
        assert_eq!(open(&s, 0).created_at, NOW + 10_000);
    }

    #[test]
    fn is_refused_without_enough_flowers_and_changes_nothing() {
        let (c, mut s) = with_orders();
        fixed_order(&mut s);
        pf(&mut s, "fast").stock = 3;
        pf(&mut s, "mid").stock = 1;
        let before = s.clone();
        assert_eq!(
            s.complete_order(&c, 0, NOW),
            Err(ActionError::NotEnoughStock)
        );
        assert_eq!(s, before);
    }

    #[test]
    fn is_refused_while_cooling_down_or_for_a_missing_slot() {
        let (c, mut s) = with_orders();
        s.reject_order(&c, 1, NOW).unwrap();
        assert_eq!(
            s.complete_order(&c, 1, NOW),
            Err(ActionError::OrderCoolingDown)
        );
        assert_eq!(
            s.complete_order(&c, 3, NOW),
            Err(ActionError::NoSuchOrderSlot)
        );
    }

    #[test]
    fn still_works_after_a_flower_in_it_is_taken_down() {
        let (c, mut s) = with_orders();
        s.orders[0] = OrderSlot::Open(Order {
            items: vec![item("limited", 1)],
            reward: Reward {
                coins: 5,
                flower_coins: 1,
                xp: 1,
            },
            created_at: NOW,
        });
        pf(&mut s, "limited").stock = 1;
        assert!(s.complete_order(&c, 0, at(2026, 12, 11, 0, 0, 0)).is_ok());
    }
}

mod rejecting {
    use super::*;

    #[test]
    fn gives_nothing_and_cools_down() {
        let (c, mut s) = with_orders();
        let before = s.clone();
        assert_eq!(s.reject_order(&c, 2, NOW + 500), Ok(()));
        assert_eq!(
            s.orders[2],
            OrderSlot::Cooling {
                ready_at: NOW + 10_500,
            }
        );
        assert_eq!(
            (s.coins, s.flower_coins, s.xp),
            (before.coins, before.flower_coins, before.xp)
        );
        assert_eq!(s.orders[..2], before.orders[..2]);
    }

    #[test]
    fn is_refused_while_cooling_down() {
        let (c, mut s) = with_orders();
        s.reject_order(&c, 0, NOW).unwrap();
        assert_eq!(
            s.reject_order(&c, 0, NOW),
            Err(ActionError::OrderCoolingDown)
        );
    }
}
