//! 用仓库里真的花和数值跑几天，确认模拟能跑完、结果可重复、两种玩家的差别说得通。

use std::path::Path;

use sim::run::{DAY, HOUR, MINUTE, Player, simulate, start_of_play};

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
    let orders = |r: &sim::run::Run| r.days.iter().map(|d| d.orders).sum::<i64>();
    assert!(orders(&always) > orders(&every2h));
    // 每 2 小时上线的一天最多收 8 轮
    let day = every2h.days[0];
    assert!(day.harvests <= 8 * every2h.state.plots.len() as i64);
}

#[test]
fn the_report_compares_with_the_targets() {
    let config = config();
    let start = start_of_play(&config);
    let groups = vec![
        vec![simulate(&config, &Player::always_online(), start, 1, 1)],
        vec![simulate(&config, &Player::every_two_hours(), start, 1, 1)],
    ];
    let report = sim::report::render(&config, &groups, 1);
    assert!(report.contains("| 到 20 级 |"), "{report}");
    assert!(report.contains("| 雏菊 | 丁 | 1 |"), "{report}");
}
