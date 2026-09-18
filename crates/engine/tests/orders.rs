//! 测试数值：一张订单要 1/2 种花艺的权重 50/50，每种 1 到 3 个；
//! 奖励按花艺总价算：金币 25%、花币 30%、经验 10%（都向上取整）；
//! 20% 的订单会把第一种花艺里的一朵换成还没解锁的花；交单或拒绝后冷却 10 秒。
//!
//! 新玩家只有 basic 花瓶，能种的花：槽位 1 fast，槽位 2 mid、limited，槽位 3 sleepy；
//! extra（槽位 2）等级够了，还要 30 花币解锁。
mod common;

use std::collections::HashSet;

use common::*;
use engine::{
    ActionError, Arrangement, Config, Order, OrderItem, OrderSlot, PlayerState, Reward, SeededRng,
};

fn item(arrangement: Arrangement, qty: i64) -> OrderItem {
    OrderItem { arrangement, qty }
}

fn basic(flowers: [&str; 3]) -> Arrangement {
    Arrangement::new("basic", flowers)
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

/// 把 slot 0 换成一张固定的订单：最普通的花艺 2 个，带 limited 的 1 个
fn fixed_order(s: &mut PlayerState) {
    s.orders[0] = OrderSlot::Open(Order {
        items: vec![
            item(plain(), 2),
            item(basic(["fast", "limited", "sleepy"]), 1),
        ],
        reward: Reward {
            coins: 11,
            flower_coins: 13,
            xp: 5,
        },
        created_at: NOW,
    });
}

/// 只让 slot 0 现在补单
fn only_first_slot(s: &mut PlayerState) {
    s.orders = std::array::from_fn(|i| OrderSlot::Cooling {
        ready_at: if i == 0 { NOW } else { NOW + 1_000 },
    });
}

/// 三个位都重新补一遍，返回补出来的所有花艺
fn reroll_all(c: &Config, s: &mut PlayerState, rng: &mut SeededRng) -> Vec<OrderItem> {
    s.orders = std::array::from_fn(|_| OrderSlot::Cooling { ready_at: NOW });
    s.refresh_orders(c, NOW, rng);
    (0..3).flat_map(|i| open(s, i).items.clone()).collect()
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
        only_first_slot(&mut s);
        // 0.6 → 2 种花艺。
        // 第一种：花瓶 0.0 → basic；槽位 1 只有 fast（0.0）；槽位 2 的 0.5 → limited；
        //         槽位 3 只有 sleepy（0.0）；0.99 → 3 个。
        // 第二种：basic；fast；0.0 → mid；sleepy；0.0 → 1 个。
        // 最后 0.9：不换成没解锁的花。
        let rng = &mut rng_of(&[0.6, 0.0, 0.0, 0.5, 0.0, 0.99, 0.0, 0.0, 0.0, 0.0, 0.0, 0.9]);
        assert_eq!(s.refresh_orders(&c, NOW, rng), [0]);
        assert_eq!(
            *open(&s, 0),
            Order {
                items: vec![
                    item(basic(["fast", "limited", "sleepy"]), 3),
                    item(plain(), 1),
                ],
                // 总价 3×15 + 1×14 = 59：金币 14.75 → 15，花币 17.7 → 18，经验 5.9 → 6
                reward: Reward {
                    coins: 15,
                    flower_coins: 18,
                    xp: 6,
                },
                created_at: NOW,
            }
        );
        assert_eq!(s.next_order_at(), Some(NOW + 1_000));
    }

    #[test]
    fn the_same_arrangement_twice_becomes_one_line() {
        let c = config();
        let mut s = fresh(&c);
        only_first_slot(&mut s);
        // 2 种，两次都挑到最普通的花艺：2 个 + 3 个
        let rng = &mut rng_of(&[0.6, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.99, 0.9]);
        s.refresh_orders(&c, NOW, rng);
        assert_eq!(open(&s, 0).items, [item(plain(), 5)]);
    }

    #[test]
    fn rewards_round_up() {
        let c = config();
        let mut s = fresh(&c);
        only_first_slot(&mut s);
        // 1 种，最普通的花艺 1 个，总价 14：金币 3.5 → 4，花币 4.2 → 5，经验 1.4 → 2
        let rng = &mut rng_of(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.9]);
        s.refresh_orders(&c, NOW, rng);
        assert_eq!(open(&s, 0).items, [item(plain(), 1)]);
        assert_eq!(
            open(&s, 0).reward,
            Reward {
                coins: 4,
                flower_coins: 5,
                xp: 2,
            }
        );
    }

    #[test]
    fn sometimes_asks_for_a_flower_the_player_has_not_unlocked() {
        let c = config();
        let mut s = fresh(&c);
        only_first_slot(&mut s);
        // 1 种，最普通的花艺 2 个；0.19 < 20% → 把槽位 2 换成还没解锁的 extra
        let rng = &mut rng_of(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.19, 0.0]);
        s.refresh_orders(&c, NOW, rng);
        assert_eq!(
            open(&s, 0).items,
            [item(basic(["fast", "extra", "sleepy"]), 2)]
        );
        // extra 也值 5：总价 2×14 = 28，花币 8.4 → 9
        assert_eq!(open(&s, 0).reward.flower_coins, 9);

        // 0.2 就不换了
        only_first_slot(&mut s);
        let rng = &mut rng_of(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.2, 0.0]);
        s.refresh_orders(&c, NOW, rng);
        assert_eq!(open(&s, 0).items, [item(plain(), 2)]);
    }

    #[test]
    fn locked_flowers_show_up_about_as_often_as_the_rules_say() {
        let c = config();
        let mut s = fresh(&c);
        let mut rng = SeededRng::new(11);
        let (mut orders, mut with_extra) = (0, 0);
        for _ in 0..400 {
            s.orders = std::array::from_fn(|_| OrderSlot::Cooling { ready_at: NOW });
            s.refresh_orders(&c, NOW, &mut rng);
            for slot in 0..3 {
                orders += 1;
                let order = open(&s, slot);
                let locked = |it: &OrderItem| it.arrangement.flowers[1] == "extra";
                if order.items.iter().any(locked) {
                    with_extra += 1;
                    // 只换第一种花艺里的一朵
                    assert!(locked(&order.items[0]));
                    assert_eq!(order.items.iter().filter(|it| locked(it)).count(), 1);
                }
            }
        }
        // 1200 张订单的 20% 是 240 张
        assert!((180..=300).contains(&with_extra), "{with_extra} / {orders}");
    }

    #[test]
    fn never_asks_for_a_locked_flower_once_everything_is_unlocked() {
        let c = config();
        let mut s = fresh(&c);
        s.flower_coins = 30;
        s.unlock_flower(&c, "extra", NOW).unwrap();
        only_first_slot(&mut s);
        // 换花的随机数是 0.0，但 basic 里已经没有能用花币解锁的花了；
        // 槽位 2 现在是 mid、limited、extra，0.0 → mid
        let rng = &mut rng_of(&[0.0]);
        s.refresh_orders(&c, NOW, rng);
        assert_eq!(open(&s, 0).items, [item(plain(), 1)]);
    }

    #[test]
    fn only_uses_vases_the_player_has_and_flowers_they_can_plant() {
        let c = config();
        let mut s = fresh(&c);
        let mut rng = SeededRng::new(7);
        let mut seen = HashSet::new();
        for _ in 0..300 {
            for it in reroll_all(&c, &mut s, &mut rng) {
                assert_eq!(it.arrangement.vase_id, "basic");
                assert!((1..=6).contains(&it.qty), "{it:?}");
                assert!(c.arrangement_price(&it.arrangement).is_some());
                seen.extend(it.arrangement.flowers);
            }
            for slot in 0..3 {
                let n = open(&s, slot).items.len();
                assert!((1..=2).contains(&n));
            }
        }
        // slow、tall、rare 等级不够，future 还没上线；extra 是那朵「还没解锁」的花
        let expected: HashSet<_> = ["fast", "mid", "limited", "sleepy", "extra"]
            .map(String::from)
            .into();
        assert_eq!(seen, expected);
    }

    #[test]
    fn a_new_vase_and_new_flowers_join_the_orders() {
        let c = config();
        let mut s = fresh(&c);
        s.level = 3;
        s.flower_coins = 80;
        let mut rng = SeededRng::new(3);
        let seen = |s: &mut PlayerState, rng: &mut SeededRng| {
            let mut vases = HashSet::new();
            let mut flowers = HashSet::new();
            for _ in 0..100 {
                for it in reroll_all(&c, s, rng) {
                    vases.insert(it.arrangement.vase_id);
                    flowers.extend(it.arrangement.flowers);
                }
            }
            (vases, flowers)
        };
        let (vases, flowers) = seen(&mut s, &mut rng);
        assert!(!vases.contains("fancy"));
        // slow 等级够了、还没买：只会作为「还没解锁的花」出现
        assert!(flowers.contains("slow") && flowers.contains("tall"));

        s.unlock_vase(&c, "fancy").unwrap();
        s.unlock_flower(&c, "slow", NOW).unwrap();
        let (vases, flowers) = seen(&mut s, &mut rng);
        assert!(vases.contains("fancy"));
        assert!(flowers.contains("gem_a1") && flowers.contains("gem_c3"));
    }

    #[test]
    fn waits_when_no_vase_can_be_filled() {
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
    fn takes_the_arrangements_pays_the_reward_and_cools_down() {
        let (c, mut s) = with_orders();
        fixed_order(&mut s);
        let with_limited = basic(["fast", "limited", "sleepy"]);
        s.arrangements.insert(plain(), 5);
        s.arrangements.insert(with_limited.clone(), 1);
        assert_eq!(
            s.complete_order(&c, 0, NOW + 1_000),
            Ok(Reward {
                coins: 11,
                flower_coins: 13,
                xp: 5,
            })
        );
        assert_eq!(s.arrangement_stock(&plain()), 3);
        assert_eq!(s.arrangement_stock(&with_limited), 0);
        // 用完的花艺不留 0 的记录
        assert!(!s.arrangements.contains_key(&with_limited));
        assert_eq!((s.coins, s.flower_coins), (10 + 11, 13));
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
        s.arrangements.insert(plain(), 2);
        s.arrangements
            .insert(basic(["fast", "limited", "sleepy"]), 1);
        s.complete_order(&c, 0, NOW).unwrap();
        assert_eq!(s.next_order_at(), Some(NOW + 10_000));
        let rng = &mut SeededRng::new(9);
        assert!(s.refresh_orders(&c, NOW + 9_999, rng).is_empty());
        assert_eq!(s.refresh_orders(&c, NOW + 10_000, rng), [0]);
        assert_eq!(open(&s, 0).created_at, NOW + 10_000);
    }

    #[test]
    fn is_refused_without_enough_arrangements_and_changes_nothing() {
        let (c, mut s) = with_orders();
        fixed_order(&mut s);
        s.arrangements.insert(plain(), 2);
        // 手里有花、但没插成花艺，不算
        pf(&mut s, "fast").stock = 9;
        pf(&mut s, "limited").stock = 9;
        pf(&mut s, "sleepy").stock = 9;
        let before = s.clone();
        assert_eq!(
            s.complete_order(&c, 0, NOW),
            Err(ActionError::NotEnoughArrangements)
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
        let with_limited = basic(["fast", "limited", "sleepy"]);
        s.orders[0] = OrderSlot::Open(Order {
            items: vec![item(with_limited.clone(), 1)],
            reward: Reward {
                coins: 4,
                flower_coins: 5,
                xp: 2,
            },
            created_at: NOW,
        });
        s.arrangements.insert(with_limited, 1);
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
