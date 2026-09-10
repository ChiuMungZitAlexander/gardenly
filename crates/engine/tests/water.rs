//! 测试数值：水最多 5 滴，每 60 秒恢复 1 滴，浇一块地 1 滴。
mod common;

use common::*;
use engine::{ActionError, Water};

const MIN: i64 = 60_000;

#[test]
fn a_new_player_has_full_water_and_no_drop_on_the_way() {
    let c = config();
    let s = fresh(&c);
    assert_eq!(s.water_now(&c, NOW), 5);
    assert_eq!(s.next_water_at(&c, NOW), None);
}

#[test]
fn recovers_one_drop_per_interval_up_to_the_cap() {
    let c = config();
    let mut s = fresh(&c);
    s.water = Water { amount: 0, at: NOW };
    assert_eq!(s.water_now(&c, NOW + MIN - 1), 0);
    assert_eq!(s.next_water_at(&c, NOW + MIN - 1), Some(NOW + MIN));
    assert_eq!(s.water_now(&c, NOW + MIN), 1);
    assert_eq!(s.next_water_at(&c, NOW + MIN), Some(NOW + 2 * MIN));
    assert_eq!(s.water_now(&c, NOW + 5 * MIN), 5);
    assert_eq!(s.water_now(&c, NOW + 500 * MIN), 5);
    assert_eq!(s.next_water_at(&c, NOW + 5 * MIN), None);
}

#[test]
fn watering_keeps_the_progress_towards_the_next_drop() {
    let c = config();
    let mut s = fresh(&c);
    s.water = Water { amount: 2, at: NOW };
    s.plant(&c, 0, "fast", NOW).unwrap();
    // 1.5 分钟后有 3 滴，再过半分钟就是下一滴
    s.water_plot(&c, 0, NOW + 90_000).unwrap();
    assert_eq!(
        s.water,
        Water {
            amount: 2,
            at: NOW + MIN
        }
    );
    assert_eq!(s.next_water_at(&c, NOW + 90_000), Some(NOW + 2 * MIN));
    assert_eq!(s.water_now(&c, NOW + 2 * MIN), 3);
}

#[test]
fn full_water_does_not_bank_progress() {
    let c = config();
    let mut s = fresh(&c);
    s.plant(&c, 0, "fast", NOW).unwrap();
    // 满了 10 分钟，浇水后下一滴还是要等一整个间隔
    s.water_plot(&c, 0, NOW + 10 * MIN).unwrap();
    assert_eq!(s.water_now(&c, NOW + 10 * MIN), 4);
    assert_eq!(s.next_water_at(&c, NOW + 10 * MIN), Some(NOW + 11 * MIN));
    assert_eq!(s.water_now(&c, NOW + 11 * MIN - 1), 4);
    assert_eq!(s.water_now(&c, NOW + 11 * MIN), 5);
}

#[test]
fn water_above_a_lowered_cap_is_kept_but_does_not_grow() {
    let c = config();
    let mut s = fresh(&c);
    s.water = Water { amount: 8, at: NOW };
    assert_eq!(s.water_now(&c, NOW + 60 * MIN), 8);
    assert_eq!(s.next_water_at(&c, NOW + 60 * MIN), None);
}

#[test]
fn runs_out_after_the_last_drop() {
    let c = config();
    let mut s = fresh(&c);
    s.plots = vec![engine::Plot::Empty; 6];
    for plot in 0..5 {
        grow(&c, &mut s, plot, "fast", NOW);
    }
    s.plant(&c, 5, "fast", NOW).unwrap();
    assert_eq!(s.water_now(&c, NOW), 0);
    assert_eq!(s.water_plot(&c, 5, NOW), Err(ActionError::NotEnoughWater));
    assert_eq!(s.water_plot(&c, 5, NOW + MIN), Ok(()));
}
