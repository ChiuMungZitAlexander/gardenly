//! 用仓库里真的花和数值跑几天，确认模拟能跑完、结果可重复、几种玩家的差别说得通。

use std::path::Path;

use sim::run::{DAY, HOUR, MINUTE, Player, Run, simulate, start_of_play};

fn config() -> engine::Config {
    content::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")).unwrap()
}

#[test]
fn finds_the_next_visit() {
    let config = config();
    // 东八区 0 点
    let midnight = start_of_play(&config);
    let p = Player::every_two_hours();
    assert_eq!(p.next_visit_after(midnight), midnight + 8 * HOUR);
    assert_eq!(
        p.next_visit_after(midnight + 8 * HOUR),
        midnight + 10 * HOUR
    );
    assert_eq!(
        p.next_visit_after(midnight + 9 * HOUR),
        midnight + 10 * HOUR
    );
    assert_eq!(
        p.next_visit_after(midnight + 22 * HOUR),
        midnight + DAY + 8 * HOUR
    );
    // 正在线上的那一刻就算
    assert_eq!(p.visit_at(midnight + 10 * HOUR), midnight + 10 * HOUR);
    assert_eq!(p.visit_at(midnight + 10 * HOUR + 1), midnight + 12 * HOUR);

    let p = Player::always_online();
    assert_eq!(
        p.next_visit_after(midnight + 8 * HOUR + 1),
        midnight + 8 * HOUR + 5 * MINUTE
    );
    assert_eq!(
        p.next_visit_after(midnight + 23 * HOUR + 59 * MINUTE),
        midnight + DAY + 8 * HOUR
    );
}

#[test]
fn two_hours_a_day_is_four_half_hours() {
    let config = config();
    let midnight = start_of_play(&config);
    let p = Player::two_hours_a_day();
    assert_eq!(p.visits.len(), 4 * 30);
    assert_eq!(p.visit_at(midnight), midnight + 8 * HOUR);
    assert_eq!(
        p.next_visit_after(midnight + 8 * HOUR),
        midnight + 8 * HOUR + MINUTE
    );
    // 半小时玩完，下一次是中午
    assert_eq!(
        p.next_visit_after(midnight + 8 * HOUR + 29 * MINUTE),
        midnight + 12 * HOUR + 30 * MINUTE
    );
    assert_eq!(
        p.next_visit_after(midnight + 22 * HOUR + 29 * MINUTE),
        midnight + DAY + 8 * HOUR
    );
}

#[test]
fn the_same_seed_gives_the_same_run() {
    let config = config();
    let start = start_of_play(&config);
    let player = Player::every_two_hours();
    let a = simulate(&config, &player, start, 3, 7);
    let b = simulate(&config, &player, start, 3, 7);
    assert_eq!(a, b);
    let c = simulate(&config, &player, start, 3, 8);
    assert_ne!(a.state, c.state);
}

#[test]
fn playing_more_often_gets_further() {
    let config = config();
    let start = start_of_play(&config);
    let always = simulate(&config, &Player::always_online(), start, 2, 1);
    let every2h = simulate(&config, &Player::every_two_hours(), start, 2, 1);
    assert!(always.state.level > every2h.state.level);
    assert!(always.state.plots.len() > every2h.state.plots.len());
    let harvests = |r: &Run| r.days.iter().map(|d| d.harvests).sum::<i64>();
    assert!(harvests(&always) > harvests(&every2h));
    // 每 2 小时上线的一天最多收 8 轮
    let day = every2h.days[0];
    assert!(day.harvests <= 8 * every2h.state.plots.len() as i64);
}

#[test]
fn the_first_half_hour_is_enough_for_the_second_vase() {
    let config = config();
    let start = start_of_play(&config);
    let run = simulate(&config, &Player::two_hours_a_day(), start, 1, 1);
    let second = config
        .vases()
        .iter()
        .find(|v| v.unlock_cost > 0)
        .expect("有要花币买的花瓶");
    let day = run.vase_day(&second.id).expect("第一天就买得起");
    let minutes = day * 24.0 * 60.0;
    assert!(minutes < 30.0, "{minutes:.0} 分钟");
    // 花币只有订单给
    assert!(run.days[0].orders > 0);
    assert!(run.days[0].flower_coins_earned >= second.unlock_cost);
}

#[test]
fn the_market_is_where_the_coins_come_from() {
    let config = config();
    let start = start_of_play(&config);
    let run = simulate(&config, &Player::always_online(), start, 3, 1);
    let sum = |f: fn(&sim::run::Day) -> i64| run.days.iter().map(f).sum::<i64>();
    assert!(sum(|d| d.groups) > 0);
    assert!(sum(|d| d.market_coins) * 2 > sum(|d| d.coins_earned));
    // 金币够了就多买市场位
    assert!(run.state.market.len() > config.rules().market_start_slots);
    assert!(
        run.slot_day(config.rules().market_start_slots + 1)
            .is_some()
    );
    // 每次上线结束记一笔，累计数只增不减
    assert_eq!(run.timeline.len(), 3 * run.player.visits.len());
    assert!(
        run.timeline
            .windows(2)
            .all(|w| w[0].day < w[1].day && w[0].xp <= w[1].xp && w[0].coins <= w[1].coins)
    );
}

#[test]
fn the_report_compares_with_the_targets() {
    let config = config();
    let start = start_of_play(&config);
    let groups = vec![
        vec![simulate(&config, &Player::always_online(), start, 1, 1)],
        vec![simulate(&config, &Player::every_two_hours(), start, 1, 1)],
        vec![simulate(&config, &Player::two_hours_a_day(), start, 1, 1)],
    ];
    let report = sim::report::render(&config, &groups, 1);
    assert!(report.contains("| 到 20 级 |"), "{report}");
    assert!(report.contains("| 第 2 个花瓶（青瓷瓶） |"), "{report}");
    assert!(report.contains("| 3 个市场位 |"), "{report}");
    assert!(report.contains("### 每天 2 小时"), "{report}");
    assert!(report.contains("| 白雏菊 | 丁 | 1 |"), "{report}");

    let json: serde_json::Value = serde_json::from_str(&sim::report::json(&config, &groups))
        .expect("--json 输出的是合法的 JSON");
    let player = &json["每天 2 小时"];
    assert!(player["vases"]["clay"].is_number());
    assert_eq!(player["daily"].as_array().map(Vec::len), Some(1));
    assert_eq!(player["timeline"].as_array().map(Vec::len), Some(120));
}
