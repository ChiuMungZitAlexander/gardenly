//! 让一个模拟玩家按作息玩很多天，记下什么时候买到第几块地、第几个市场位，
//! 升到几级，有了哪个花瓶、哪朵花。

use engine::{Config, Grade, Millis, PlayerState, SeededRng};

use crate::strategy::{Action, next_action};

pub const MINUTE: Millis = 60_000;
pub const HOUR: Millis = 60 * MINUTE;
pub const DAY: Millis = 24 * HOUR;
/// 模拟按东八区的作息算
pub const UTC_OFFSET: Millis = 8 * HOUR;
/// 一次上线最多做这么多步，防止策略出错时死循环
const MAX_STEPS_PER_VISIT: usize = 100_000;
/// 一次上线最多待多久：交完单等订单位冷却、接着交新订单，直到交不上或者到点
pub const MAX_VISIT: Millis = 10 * MINUTE;

/// 方案里的三种玩家
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    AlwaysOnline,
    EveryTwoHours,
    TwoHoursADay,
}

/// 一种玩家：每天什么时候上线
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    pub kind: Kind,
    pub name: &'static str,
    /// 一天里上线的时刻（从当天 0 点算起的毫秒），从早到晚排好
    pub visits: Vec<Millis>,
}

impl Player {
    /// 醒着（8 点到 24 点）每 5 分钟看一次
    pub fn always_online() -> Self {
        Self {
            kind: Kind::AlwaysOnline,
            name: "一直在线",
            visits: (8 * HOUR..24 * HOUR).step_by(5 * MINUTE as usize).collect(),
        }
    }

    /// 8、10……22 点各上线一次
    pub fn every_two_hours() -> Self {
        Self {
            kind: Kind::EveryTwoHours,
            name: "每 2 小时",
            visits: (8 * HOUR..24 * HOUR).step_by(2 * HOUR as usize).collect(),
        }
    }

    /// 每天玩 2 小时：8:00、12:30、18:30、22:00 各玩半小时，这半小时里一直在玩（每分钟动一次手）
    pub fn two_hours_a_day() -> Self {
        let sessions = [
            8 * HOUR,
            12 * HOUR + 30 * MINUTE,
            18 * HOUR + 30 * MINUTE,
            22 * HOUR,
        ];
        Self {
            kind: Kind::TwoHoursADay,
            name: "每天 2 小时",
            visits: sessions
                .iter()
                .flat_map(|s| (0..30).map(move |i| s + i * MINUTE))
                .collect(),
        }
    }

    /// `t` 那一刻或之后最早什么时候上线
    pub fn visit_at(&self, t: Millis) -> Millis {
        let midnight = (t + UTC_OFFSET).div_euclid(DAY) * DAY - UTC_OFFSET;
        let i = self.visits.partition_point(|&v| midnight + v < t);
        match self.visits.get(i) {
            Some(v) => midnight + v,
            None => midnight + DAY + self.visits[0],
        }
    }

    /// `t` 之后（不含 `t`）下一次上线的时间
    pub fn next_visit_after(&self, t: Millis) -> Millis {
        self.visit_at(t + 1)
    }
}

/// 没事可做时要不要多待一会儿：有订单位在 `arrived`（这次上线的时间）之后
/// [`MAX_VISIT`] 以内、下次上线之前冷却完，就等到那个时间，接着交新订单
pub fn wait_for_order(
    state: &PlayerState,
    arrived: Millis,
    now: Millis,
    next_visit: Millis,
) -> Option<Millis> {
    state
        .next_order_at()
        .filter(|&at| at > now && at - arrived <= MAX_VISIT && at < next_visit)
}

/// 模拟中发生的事，`day` 是从第一次上线起过了几天（可以有小数）
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Level {
        level: i64,
        day: f64,
    },
    Plot {
        count: usize,
        day: f64,
    },
    /// 能种的花多了一朵：到等级免费开放或者用花币解锁
    Flower {
        id: String,
        grade: Grade,
        cost: i64,
        day: f64,
    },
    /// 有了一个花瓶：到等级就送的，或者用花币买的
    Vase {
        id: String,
        day: f64,
    },
    /// 买了一个市场位，现在一共 count 个
    MarketSlot {
        count: usize,
        day: f64,
    },
    /// 一种花升到了得星的等级
    Star {
        id: String,
        stars: usize,
        day: f64,
    },
}

/// 每天的统计
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Day {
    pub harvests: i64,
    pub orders: i64,
    pub waterings: i64,
    /// 在市场上卖出、收了金币的组数
    pub groups: i64,
    /// 其中市场给的金币
    pub market_coins: i64,
    /// 给花升了几级
    pub flower_levels: i64,
    /// 这一天花在地、市场位、花（升级和刷新 buff）上的金币
    pub spent_on_plots: i64,
    pub spent_on_slots: i64,
    pub spent_on_flowers: i64,
    /// 这一天挣到的金币、花币、经验（收获、交单、市场）
    pub coins_earned: i64,
    pub flower_coins_earned: i64,
    pub xp_earned: i64,
    pub coins_end: i64,
    pub flower_coins_end: i64,
    pub level_end: i64,
    pub plots_end: usize,
    pub slots_end: usize,
}

/// 一次上线结束时的累计数，调数值的脚本用它算地价和升级经验
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub day: f64,
    /// 到这时一共挣了多少经验、金币
    pub xp: i64,
    pub coins: i64,
    /// 其中花在市场位和花上的金币（剩下的可以拿去买地）
    pub spent_elsewhere: i64,
}

/// 一次模拟的结果
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub player: Player,
    pub seed: u64,
    /// 开局送的市场位
    pub start_slots: usize,
    pub events: Vec<Event>,
    pub days: Vec<Day>,
    /// 每次上线结束时的累计数
    pub timeline: Vec<Point>,
    pub state: PlayerState,
}

impl Run {
    /// 第一次到 level 级是第几天
    pub fn level_day(&self, level: i64) -> Option<f64> {
        self.events.iter().find_map(|e| match e {
            Event::Level { level: l, day } if *l >= level => Some(*day),
            _ => None,
        })
    }

    /// 第一次有 count 块地是第几天
    pub fn plot_day(&self, count: usize) -> Option<f64> {
        self.events.iter().find_map(|e| match e {
            Event::Plot { count: c, day } if *c >= count => Some(*day),
            _ => None,
        })
    }

    /// 这朵花第几天能种
    pub fn flower_day(&self, id: &str) -> Option<f64> {
        self.events.iter().find_map(|e| match e {
            Event::Flower { id: i, day, .. } if i == id => Some(*day),
            _ => None,
        })
    }

    /// 第几天有了这个花瓶
    pub fn vase_day(&self, id: &str) -> Option<f64> {
        self.events.iter().find_map(|e| match e {
            Event::Vase { id: i, day } if i == id => Some(*day),
            _ => None,
        })
    }

    /// 第一次有 count 个市场位是第几天
    pub fn slot_day(&self, count: usize) -> Option<f64> {
        if count <= self.start_slots {
            return Some(0.0);
        }
        self.events.iter().find_map(|e| match e {
            Event::MarketSlot { count: c, day } if *c >= count => Some(*day),
            _ => None,
        })
    }

    /// 第一颗星是第几天
    pub fn first_star_day(&self) -> Option<f64> {
        self.events.iter().find_map(|e| match e {
            Event::Star { day, .. } => Some(*day),
            _ => None,
        })
    }

    pub fn stars(&self) -> usize {
        self.state.flowers.values().map(|f| f.buffs.len()).sum()
    }

    /// 所有花一共升了多少级
    pub fn flower_levels(&self) -> i64 {
        self.state.flowers.values().map(|f| f.level - 1).sum()
    }
}

/// 所有花都上线之后的第一个 0 点（东八区），模拟从这天开始
pub fn start_of_play(config: &Config) -> Millis {
    let latest = config
        .flowers()
        .iter()
        .map(|f| f.available_from)
        .max()
        .unwrap_or(0);
    (latest + UTC_OFFSET).div_euclid(DAY) * DAY + DAY - UTC_OFFSET
}

/// 让 player 从 start 那天开始玩 days 天
pub fn simulate(config: &Config, player: &Player, start: Millis, days: usize, seed: u64) -> Run {
    let mut rng = SeededRng::new(seed);
    let visits: Vec<Millis> = (0..days as i64)
        .flat_map(|d| player.visits.iter().map(move |v| start + d * DAY + v))
        .collect();
    let first = visits.first().copied().unwrap_or(start);
    let visit_at = |t| player.visit_at(t);
    let day_of = |t: Millis| (t - first) as f64 / DAY as f64;

    let mut state = PlayerState::new(config, first);
    let mut events = Vec::new();
    let mut stats = vec![Day::default(); days];
    let mut plantable = plantable_ids(&state, config, first);
    for id in &plantable {
        push_flower(&mut events, config, id, 0.0);
    }
    let mut vases = vase_ids(&state, config);
    for id in &vases {
        events.push(Event::Vase {
            id: id.clone(),
            day: 0.0,
        });
    }
    let start_slots = state.market.len();
    let mut timeline = Vec::with_capacity(visits.len());
    let mut total = Point {
        day: 0.0,
        xp: 0,
        coins: 0,
        spent_elsewhere: 0,
    };

    for (i, &arrived) in visits.iter().enumerate() {
        let next_visit = visits.get(i + 1).copied().unwrap_or(arrived + DAY);
        let today = &mut stats[((arrived - start) / DAY) as usize];
        let mut now = arrived;
        for step in 0.. {
            assert!(
                step < MAX_STEPS_PER_VISIT,
                "{} 第 {:.2} 天一次上线做了太多步",
                player.name,
                day_of(now)
            );
            state.refresh_orders(config, now, &mut rng);
            let action = match next_action(&state, config, now, &visit_at) {
                Some(action) => action,
                None => {
                    // 有订单位在冷却就等它来新订单，看能不能接着交
                    match wait_for_order(&state, arrived, now, next_visit) {
                        Some(at) => {
                            now = at;
                            continue;
                        }
                        None => break,
                    }
                }
            };
            let level = state.level;
            let plots = state.plots.len();
            let slots = state.market.len();
            let coins = state.coins;
            let gain = apply(&mut state, config, now, &action, &mut rng).unwrap_or_else(|e| {
                panic!("{} 第 {:.2} 天 {action:?}：{e}", player.name, day_of(now))
            });
            today.coins_earned += gain.coins;
            today.flower_coins_earned += gain.flower_coins;
            today.xp_earned += gain.xp;
            total.coins += gain.coins;
            total.xp += gain.xp;
            let spent = coins + gain.coins - state.coins;
            match &action {
                Action::Harvest { .. } => today.harvests += 1,
                Action::CompleteOrder { .. } => today.orders += 1,
                Action::Water { .. } => today.waterings += 1,
                Action::MarketCollect { .. } => {
                    today.groups += 1;
                    today.market_coins += gain.coins;
                }
                Action::BuyPlot => today.spent_on_plots += spent,
                Action::BuyMarketSlot => {
                    today.spent_on_slots += spent;
                    total.spent_elsewhere += spent;
                }
                Action::Reroll { .. } => {
                    today.spent_on_flowers += spent;
                    total.spent_elsewhere += spent;
                }
                Action::LevelUp { flower_id } => {
                    today.flower_levels += 1;
                    today.spent_on_flowers += spent;
                    total.spent_elsewhere += spent;
                    if gain.star {
                        events.push(Event::Star {
                            id: flower_id.clone(),
                            stars: state.buffs(flower_id).len(),
                            day: day_of(now),
                        });
                    }
                }
                _ => {}
            }
            if state.level > level {
                for l in level + 1..=state.level {
                    events.push(Event::Level {
                        level: l,
                        day: day_of(now),
                    });
                }
            }
            if state.plots.len() > plots {
                events.push(Event::Plot {
                    count: state.plots.len(),
                    day: day_of(now),
                });
            }
            if state.market.len() > slots {
                events.push(Event::MarketSlot {
                    count: state.market.len(),
                    day: day_of(now),
                });
            }
            let now_vases = vase_ids(&state, config);
            for id in now_vases.iter().filter(|id| !vases.contains(id)) {
                events.push(Event::Vase {
                    id: id.clone(),
                    day: day_of(now),
                });
            }
            vases = now_vases;
            let now_plantable = plantable_ids(&state, config, now);
            for id in now_plantable.iter().filter(|id| !plantable.contains(id)) {
                push_flower(&mut events, config, id, day_of(now));
            }
            plantable = now_plantable;
        }
        today.coins_end = state.coins;
        today.flower_coins_end = state.flower_coins;
        today.level_end = state.level;
        today.plots_end = state.plots.len();
        today.slots_end = state.market.len();
        total.day = day_of(now);
        timeline.push(total);
    }

    Run {
        player: player.clone(),
        seed,
        start_slots,
        events,
        days: stats,
        timeline,
        state,
    }
}

fn plantable_ids(state: &PlayerState, config: &Config, now: Millis) -> Vec<String> {
    config
        .available_flowers(now)
        .filter(|f| state.flower_status(config, &f.id, now) == engine::FlowerStatus::Ok)
        .map(|f| f.id.clone())
        .collect()
}

fn vase_ids(state: &PlayerState, config: &Config) -> Vec<String> {
    config
        .vases()
        .iter()
        .filter(|v| state.has_vase(config, &v.id))
        .map(|v| v.id.clone())
        .collect()
}

fn push_flower(events: &mut Vec<Event>, config: &Config, id: &str, day: f64) {
    if let Some(f) = config.flower(id) {
        events.push(Event::Flower {
            id: f.id.clone(),
            grade: f.grade,
            cost: f.unlock_cost,
            day,
        });
    }
}

/// 一步挣到的东西
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Gain {
    pub coins: i64,
    pub flower_coins: i64,
    pub xp: i64,
    /// 给花升级时得了一颗星
    pub star: bool,
}

/// 在 engine 上执行一步
pub fn apply(
    state: &mut PlayerState,
    config: &Config,
    now: Millis,
    action: &Action,
    rng: &mut SeededRng,
) -> Result<Gain, engine::ActionError> {
    let nothing = |_| Gain::default();
    match action {
        Action::Harvest { plot } => state.harvest(config, *plot, now).map(|y| Gain {
            coins: y.coins,
            xp: y.xp,
            ..Gain::default()
        }),
        Action::ResolveReroll { replace } => state.resolve_reroll(*replace).map(nothing),
        Action::MarketCollect { slot } => state.market_collect(config, *slot, now).map(|s| Gain {
            coins: s.coins,
            xp: s.xp,
            ..Gain::default()
        }),
        Action::UnlockVase { vase_id } => state.unlock_vase(config, vase_id).map(nothing),
        Action::UnlockFlower { flower_id } => {
            state.unlock_flower(config, flower_id, now).map(nothing)
        }
        Action::RejectOrder { slot } => state.reject_order(config, *slot, now).map(nothing),
        Action::CompleteOrder { slot } => state.complete_order(config, *slot, now).map(|r| Gain {
            coins: r.coins,
            flower_coins: r.flower_coins,
            xp: r.xp,
            ..Gain::default()
        }),
        Action::MarketList { slot, arrangement } => state
            .market_list(config, *slot, arrangement, now)
            .map(|_| Gain::default()),
        Action::Arrange { arrangement, qty } => {
            state.arrange(config, arrangement, *qty).map(nothing)
        }
        Action::LevelUp { flower_id } => state.level_up(config, flower_id, rng).map(|up| Gain {
            star: up.buff.is_some(),
            ..Gain::default()
        }),
        Action::BuyMarketSlot => state.buy_market_slot(config).map(nothing),
        Action::BuyPlot => state.buy_plot(config).map(nothing),
        Action::Reroll { flower_id, slot } => state
            .reroll(config, flower_id, *slot, rng)
            .map(|_| Gain::default()),
        Action::Water { plot } => state.water_plot(config, *plot, now).map(nothing),
        Action::Plant { plot, flower_id } => {
            state.plant(config, *plot, flower_id, now).map(nothing)
        }
    }
}
