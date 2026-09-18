//! 玩法策略在几种典型局面下走哪一步，用仓库里真的花和数值。

use std::path::Path;

use engine::{
    Arrangement, Config, MarketSlot, Millis, Order, OrderItem, OrderSlot, PlayerState, Plot,
    Reward, SeededRng,
};
use sim::run::{DAY, HOUR, Player, apply, start_of_play};
use sim::strategy::{Action, next_action};

fn config() -> Config {
    content::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")).unwrap()
}

/// 早上 8 点
fn morning(config: &Config) -> Millis {
    start_of_play(config) + 8 * HOUR
}

/// 新玩家，订单位都还在冷却（没有订单），金币也还没有（开局的金币够买一块地，先不让它买）
fn fresh(config: &Config, now: Millis) -> PlayerState {
    let mut state = PlayerState::new(config, now);
    state.coins = 0;
    for slot in &mut state.orders {
        *slot = OrderSlot::Cooling {
            ready_at: now + DAY,
        };
    }
    state
}

/// 一直在线的玩家：什么时候都在
fn online(t: Millis) -> Millis {
    t
}

/// 陶土瓶里开局就能种的三种花插成的花艺
fn plain() -> Arrangement {
    Arrangement::new("clay", ["daisy_white", "pansy_purple", "sunflower_gold"])
}

fn stock(state: &mut PlayerState, flower_id: &str, qty: i64) {
    state.flowers.entry(flower_id.to_owned()).or_default().stock = qty;
}

fn order(arrangement: Arrangement, qty: i64, now: Millis) -> OrderSlot {
    OrderSlot::Open(Order {
        items: vec![OrderItem { arrangement, qty }],
        reward: Reward {
            coins: 5,
            flower_coins: 7,
            xp: 2,
        },
        created_at: now,
    })
}

fn listed(now: Millis) -> MarketSlot {
    MarketSlot::Listed {
        arrangement: plain(),
        qty: 12,
        price: 264,
        listed_at: now,
        ready_at: now + 2 * HOUR,
    }
}

#[test]
fn a_new_player_plants_for_the_market() {
    let config = config();
    let now = morning(&config);
    let mut state = fresh(&config, now);
    let mut rng = SeededRng::new(1);

    // 三种花缺得一样多，先种长得慢的
    let first = next_action(&state, &config, now, &online).unwrap();
    assert_eq!(
        first,
        Action::Plant {
            plot: 0,
            flower_id: "sunflower_gold".to_owned()
        }
    );
    apply(&mut state, &config, now, &first, &mut rng).unwrap();
    assert_eq!(
        next_action(&state, &config, now, &online),
        Some(Action::Water { plot: 0 })
    );
}

#[test]
fn flowers_are_arranged_once_there_are_enough_for_a_group() {
    let config = config();
    let now = morning(&config);
    let mut state = fresh(&config, now);
    let mut rng = SeededRng::new(1);
    stock(&mut state, "daisy_white", 12);
    stock(&mut state, "pansy_purple", 12);
    stock(&mut state, "sunflower_gold", 11);

    // 差一朵：先不插，去种
    assert_eq!(
        next_action(&state, &config, now, &online),
        Some(Action::Plant {
            plot: 0,
            flower_id: "sunflower_gold".to_owned()
        })
    );

    stock(&mut state, "sunflower_gold", 12);
    let arrange = next_action(&state, &config, now, &online).unwrap();
    assert_eq!(
        arrange,
        Action::Arrange {
            arrangement: plain(),
            qty: 12
        }
    );
    apply(&mut state, &config, now, &arrange, &mut rng).unwrap();

    // 整组上架，卖的是空着的第一个位子
    let list = next_action(&state, &config, now, &online).unwrap();
    assert_eq!(
        list,
        Action::MarketList {
            slot: 0,
            arrangement: plain()
        }
    );
    apply(&mut state, &config, now, &list, &mut rng).unwrap();
    assert!(matches!(state.market[0], MarketSlot::Listed { .. }));
    assert!(matches!(
        next_action(&state, &config, now, &online),
        Some(Action::Plant { .. })
    ));

    // 卖出以后收金币
    let later = now + 2 * HOUR;
    assert_eq!(
        next_action(&state, &config, later, &online),
        Some(Action::MarketCollect { slot: 0 })
    );
}

#[test]
fn an_order_is_made_and_handed_in() {
    let config = config();
    let now = morning(&config);
    let mut state = fresh(&config, now);
    let mut rng = SeededRng::new(1);
    // 市场位都占着，备货的花又不在手里，轮到订单
    state.market = vec![listed(now), listed(now)];
    state.orders[1] = order(plain(), 2, now);
    stock(&mut state, "daisy_white", 2);
    stock(&mut state, "pansy_purple", 2);
    stock(&mut state, "sunflower_gold", 2);
    // 有花等着用花币解锁，订单排在给市场备货前面
    state.level = 2;

    let arrange = next_action(&state, &config, now, &online).unwrap();
    assert_eq!(
        arrange,
        Action::Arrange {
            arrangement: plain(),
            qty: 2
        }
    );
    apply(&mut state, &config, now, &arrange, &mut rng).unwrap();
    let hand_in = next_action(&state, &config, now, &online).unwrap();
    assert_eq!(hand_in, Action::CompleteOrder { slot: 1 });
    apply(&mut state, &config, now, &hand_in, &mut rng).unwrap();
    assert_eq!(state.flower_coins, 7);
}

#[test]
fn an_order_for_a_flower_it_cannot_grow_is_turned_down() {
    let config = config();
    let now = morning(&config);
    let mut state = fresh(&config, now);
    let pink = Arrangement::new("clay", ["daisy_pink", "pansy_purple", "sunflower_gold"]);
    state.orders[2] = order(pink.clone(), 1, now);
    assert_eq!(
        next_action(&state, &config, now, &online),
        Some(Action::RejectOrder { slot: 2 })
    );

    // 手里正好有现成的，就交
    state.arrangements.insert(pink, 1);
    state.market = vec![listed(now), listed(now)];
    assert_eq!(
        next_action(&state, &config, now, &online),
        Some(Action::CompleteOrder { slot: 2 })
    );
}

#[test]
fn flower_coins_go_to_the_vase_first() {
    let config = config();
    let now = morning(&config);
    let mut state = fresh(&config, now);
    let celadon = config.vase("celadon").unwrap();
    state.level = celadon.unlock_level;

    // 够买一朵花，但花瓶还没买：攒着
    state.flower_coins = celadon.unlock_cost - 1;
    assert!(matches!(
        next_action(&state, &config, now, &online),
        Some(Action::Plant { .. })
    ));

    state.flower_coins = celadon.unlock_cost;
    assert_eq!(
        next_action(&state, &config, now, &online),
        Some(Action::UnlockVase {
            vase_id: "celadon".to_owned()
        })
    );

    // 花瓶买了以后，解锁最便宜的花
    state.vases.insert("celadon".to_owned());
    state.flower_coins = config.flower("daisy_pink").unwrap().unlock_cost;
    assert_eq!(
        next_action(&state, &config, now, &online),
        Some(Action::UnlockFlower {
            flower_id: "daisy_pink".to_owned()
        })
    );
}

#[test]
fn orders_come_first_while_saving_for_a_vase() {
    let config = config();
    let now = morning(&config);
    let mut state = fresh(&config, now);
    state.orders[0] = order(plain(), 1, now);
    stock(&mut state, "daisy_white", 1);
    stock(&mut state, "pansy_purple", 1);
    stock(&mut state, "sunflower_gold", 1);

    // 平时花先留给空着的市场位
    assert!(matches!(
        next_action(&state, &config, now, &online),
        Some(Action::Plant { .. })
    ));

    // 等级到了、花瓶还没买：先做订单攒花币
    state.level = config.vase("celadon").unwrap().unlock_level;
    assert_eq!(
        next_action(&state, &config, now, &online),
        Some(Action::Arrange {
            arrangement: plain(),
            qty: 1
        })
    );
}

#[test]
fn it_prepares_what_can_be_listed_before_it_leaves() {
    let config = config();
    let now = morning(&config);
    let mut state = fresh(&config, now);
    state.level = config.vase("glaze").unwrap().unlock_level;
    state.vases.insert("celadon".to_owned());
    state.vases.insert("glaze".to_owned());
    state.plots = vec![Plot::Empty; 20];
    state.market = vec![MarketSlot::Empty];
    let planted =
        |visit_at: &dyn Fn(Millis) -> Millis| match next_action(&state, &config, now, visit_at) {
            Some(Action::Plant { flower_id, .. }) => flower_id,
            other => panic!("{other:?}"),
        };

    // 一直在线：等一个半小时，卖最贵的琉璃瓶花艺
    assert_eq!(planted(&online), "peony_pink");

    // 只玩半小时：芍药要下次上线才收得到，位子白白空一上午；
    // 先种半小时内能上架的青瓷瓶花艺
    let player = Player::two_hours_a_day();
    assert_eq!(planted(&|t| player.visit_at(t)), "lavender_purple");
}

#[test]
fn coins_go_to_cheap_plots_then_to_a_market_slot() {
    let config = config();
    let now = morning(&config);
    let mut state = fresh(&config, now);
    let slot_cost = state.next_market_slot(&config).unwrap().cost;
    state.coins = slot_cost;
    state.market = vec![listed(now), listed(now)];
    // 水用完了，免得先去种花
    state.water.amount = 0;

    // 地还便宜：先买地
    assert_eq!(
        next_action(&state, &config, now, &online),
        Some(Action::BuyPlot)
    );

    // 地贵了、市场位都占着：买市场位
    while state.next_plot(&config).unwrap().cost * sim::strategy::SLOT_PATIENCE <= slot_cost {
        state.plots.push(Plot::Empty);
    }
    assert_eq!(
        next_action(&state, &config, now, &online),
        Some(Action::BuyMarketSlot)
    );

    // 有位子空着就不急着买新的
    state.market[1] = MarketSlot::Empty;
    state.coins = state.next_plot(&config).unwrap().cost - 1;
    assert_eq!(next_action(&state, &config, now, &online), None);
}
