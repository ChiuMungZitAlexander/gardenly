//! 把几次模拟的结果汇总成 Markdown 表格，和方案里的节奏目标对比。
//! 同一种玩家跑多个随机种子，里程碑取中位数。

use std::fmt::Write;

use engine::{Config, Grade};

use crate::run::{Day, Event, Kind, Run};

const MINUTES: f64 = 1.0 / (24.0 * 60.0);

/// 节奏目标：三种玩家各自的范围（天），没有目标的是 None
struct Target {
    what: fn(&Config) -> String,
    day: fn(&Run, &Config) -> Option<f64>,
    always: Option<(f64, f64)>,
    every2h: Option<(f64, f64)>,
    two_hours: Option<(f64, f64)>,
}

impl Target {
    fn range(&self, kind: Kind) -> Option<(f64, f64)> {
        match kind {
            Kind::AlwaysOnline => self.always,
            Kind::EveryTwoHours => self.every2h,
            Kind::TwoHoursADay => self.two_hours,
        }
    }
}

/// 配置里的第 n 个花瓶（从 1 数，按解锁等级排）
fn nth_vase(config: &Config, n: usize) -> Option<&engine::Vase> {
    let mut vases: Vec<&engine::Vase> = config.vases().iter().collect();
    vases.sort_by_key(|v| (v.unlock_level, v.unlock_cost));
    vases.get(n - 1).copied()
}

fn vase_target(config: &Config, n: usize) -> String {
    match nth_vase(config, n) {
        Some(v) => format!("第 {n} 个花瓶（{}）", v.name),
        None => format!("第 {n} 个花瓶"),
    }
}

fn nth_vase_day(run: &Run, config: &Config, n: usize) -> Option<f64> {
    run.vase_day(&nth_vase(config, n)?.id)
}

const TARGETS: [Target; 6] = [
    // 随便玩十几二十分钟就该买得起第 2 个花瓶
    Target {
        what: |c| vase_target(c, 2),
        day: |r, c| nth_vase_day(r, c, 2),
        always: None,
        every2h: None,
        two_hours: Some((10.0 * MINUTES, 20.0 * MINUTES)),
    },
    Target {
        what: |c| vase_target(c, 3),
        day: |r, c| nth_vase_day(r, c, 3),
        always: None,
        every2h: None,
        two_hours: Some((1.5, 3.5)),
    },
    // 每天玩 2 小时，一周左右该有第 3、第 4 个市场位
    Target {
        what: |_| "第 3 个市场位".to_owned(),
        day: |r, _| r.slot_day(3),
        always: None,
        every2h: None,
        two_hours: Some((2.0, 5.0)),
    },
    Target {
        what: |_| "第 4 个市场位".to_owned(),
        day: |r, _| r.slot_day(4),
        always: None,
        every2h: None,
        two_hours: Some((5.5, 8.5)),
    },
    Target {
        what: |_| "到 20 级".to_owned(),
        day: |r, _| r.level_day(20),
        always: Some((2.5, 3.5)),
        every2h: Some((7.0, 10.0)),
        two_hours: None,
    },
    Target {
        what: |_| "买齐所有地".to_owned(),
        day: |r, c| r.plot_day(c.rules().max_plots),
        always: Some((15.0, 20.0)),
        every2h: Some((22.0, 32.0)),
        two_hours: None,
    },
];

/// 中位数；一半以上的种子没到就是 None
fn median(values: impl IntoIterator<Item = Option<f64>>) -> Option<f64> {
    let mut v: Vec<f64> = values
        .into_iter()
        .map(|x| x.unwrap_or(f64::INFINITY))
        .collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let m = v[(v.len() - 1) / 2];
    m.is_finite().then_some(m)
}

/// 天数写成好读的时间：不到 1 小时写分钟，不到 1 天写小时
fn span(d: f64) -> String {
    if d < 60.0 * MINUTES {
        format!("{:.0} 分钟", d / MINUTES)
    } else if d < 1.0 {
        format!("{:.1} 小时", d * 24.0)
    } else {
        format!("{d:.1} 天")
    }
}

fn days(d: Option<f64>) -> String {
    match d {
        Some(d) if d <= 0.0 => "开局".to_owned(),
        Some(d) => span(d),
        None => "没到".to_owned(),
    }
}

fn verdict(d: Option<f64>, (lo, hi): (f64, f64)) -> &'static str {
    match d {
        Some(d) if d < lo => "偏快",
        Some(d) if d > hi => "偏慢",
        Some(_) => "✓",
        None => "偏慢",
    }
}

fn grade_name(g: Grade) -> &'static str {
    match g {
        Grade::Ding => "丁",
        Grade::Bing => "丙",
        Grade::Yi => "乙",
        Grade::Jia => "甲",
        Grade::Te => "特",
    }
}

/// 攒花币用了几天：从到了解锁等级（或者解锁上一朵花之后）到解锁这朵
fn saving_days(run: &Run, config: &Config, id: &str) -> Option<f64> {
    let f = config.flower(id)?;
    if f.unlock_cost == 0 {
        return None;
    }
    let bought = run.flower_day(id)?;
    let level = run.level_day(f.unlock_level).unwrap_or(0.0);
    let previous = run
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Flower { cost, day, .. } if *cost > 0 && *day < bought => Some(*day),
            _ => None,
        })
        .fold(0.0, f64::max);
    Some(bought - level.max(previous))
}

/// 一行里程碑：每种玩家的中位数
fn milestone(out: &mut String, what: &str, groups: &[Vec<Run>], day: impl Fn(&Run) -> Option<f64>) {
    let cells: Vec<String> = groups
        .iter()
        .map(|g| days(median(g.iter().map(&day))))
        .collect();
    let _ = writeln!(out, "| {what} | {} |", cells.join(" | "));
}

/// 汇总：groups 里每组是同一种玩家的几次模拟
pub fn render(config: &Config, groups: &[Vec<Run>], days_simulated: usize) -> String {
    let mut out = String::new();
    let names: Vec<&str> = groups.iter().map(|g| g[0].player.name).collect();
    let seeds = groups.first().map_or(0, Vec::len);
    let _ = writeln!(
        out,
        "# 数值模拟\n\n每种玩家跑 {seeds} 个随机种子、{days_simulated} 天，下面的时间是中位数，从第一次上线算起。\n"
    );

    // 节奏目标
    let _ = writeln!(out, "## 和节奏目标比\n");
    let _ = writeln!(out, "| 目标 | {} |", names.join(" | "));
    let _ = writeln!(out, "|---|{}", "---|".repeat(names.len()));
    for t in &TARGETS {
        let mut row = format!("| {} |", (t.what)(config));
        for g in groups {
            let d = median(g.iter().map(|r| (t.day)(r, config)));
            match t.range(g[0].player.kind) {
                Some(range) => {
                    let _ = write!(
                        row,
                        " {}（目标 {}–{}）{} |",
                        days(d),
                        span(range.0),
                        span(range.1),
                        verdict(d, range)
                    );
                }
                None => {
                    let _ = write!(row, " {} |", days(d));
                }
            }
        }
        let _ = writeln!(out, "{row}");
    }

    // 里程碑
    let _ = writeln!(out, "\n## 里程碑\n");
    let _ = writeln!(out, "| | {} |", names.join(" | "));
    let _ = writeln!(out, "|---|{}", "---|".repeat(names.len()));
    let max_level = config.level_xp().len() as i64 + 1;
    for level in (5..=max_level).step_by(5) {
        milestone(&mut out, &format!("{level} 级"), groups, |r| {
            r.level_day(level)
        });
    }
    for plots in [8, 16, 24, 32, 48, config.rules().max_plots] {
        milestone(&mut out, &format!("{plots} 块地"), groups, |r| {
            r.plot_day(plots)
        });
    }
    for slots in config.rules().market_start_slots + 1..=config.market_max_slots() {
        milestone(&mut out, &format!("{slots} 个市场位"), groups, |r| {
            r.slot_day(slots)
        });
    }
    for v in config.vases() {
        milestone(&mut out, &v.name, groups, |r| r.vase_day(&v.id));
    }
    milestone(&mut out, "第一颗星", groups, Run::first_star_day);
    let total = |what: &str, unit: &str, f: &dyn Fn(&Run) -> f64| {
        let cells: Vec<String> = groups
            .iter()
            .map(|g| {
                let n = median(g.iter().map(|r| Some(f(r)))).unwrap_or(0.0);
                format!("{n:.0} {unit}")
            })
            .collect();
        format!("| 第 {days_simulated} 天{what} | {} |\n", cells.join(" | "))
    };
    out += &total("一共几颗星", "颗", &|r| r.stars() as f64);
    out += &total("所有花一共升了几级", "级", &|r| {
        r.flower_levels() as f64
    });

    // 每天
    let _ = writeln!(out, "\n## 每天做了多少（几个种子的平均）");
    for g in groups {
        let _ = writeln!(out, "\n### {}\n", g[0].player.name);
        let _ = writeln!(
            out,
            "| 第几天 | 收获 | 交订单 | 卖出几组 | 挣的金币 | 其中市场 | 挣的花币 | 等级 | 地 | 市场位 |"
        );
        let _ = writeln!(out, "|---|---|---|---|---|---|---|---|---|---|");
        for d in [1, 2, 3, 4, 5, 6, 7, 10, 14, 21, 30, 40] {
            if d > days_simulated {
                continue;
            }
            let n = g.len() as f64;
            let avg =
                |f: &dyn Fn(&Day) -> f64| g.iter().map(|r| f(&r.days[d - 1])).sum::<f64>() / n;
            let _ = writeln!(
                out,
                "| {d} | {:.0} | {:.0} | {:.1} | {:.0} | {:.0} | {:.0} | {:.0} | {:.0} | {:.1} |",
                avg(&|x| x.harvests as f64),
                avg(&|x| x.orders as f64),
                avg(&|x| x.groups as f64),
                avg(&|x| x.coins_earned as f64),
                avg(&|x| x.market_coins as f64),
                avg(&|x| x.flower_coins_earned as f64),
                avg(&|x| x.level_end as f64),
                avg(&|x| x.plots_end as f64),
                avg(&|x| x.slots_end as f64),
            );
        }
    }

    // 每朵花
    let _ = writeln!(out, "\n## 每朵花什么时候能种（括号里是攒花币用了多久）\n");
    let _ = writeln!(
        out,
        "| 花 | 等级 | 解锁等级 | 花币 | 成熟 | {} |",
        names.join(" | ")
    );
    let _ = writeln!(out, "|---|---|---|---|---|{}", "---|".repeat(names.len()));
    for f in config.flowers() {
        let cells: Vec<String> = groups
            .iter()
            .map(|g| {
                let day = median(g.iter().map(|r| r.flower_day(&f.id)));
                match median(g.iter().map(|r| saving_days(r, config, &f.id))) {
                    Some(s) if day.is_some() => format!("{}（{}）", days(day), span(s)),
                    _ => days(day),
                }
            })
            .collect();
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} |",
            f.name,
            grade_name(f.grade),
            f.unlock_level,
            f.unlock_cost,
            duration(f.grow_seconds),
            cells.join(" | ")
        );
    }
    out
}

/// 给调数值的脚本用的 JSON：每种玩家每个里程碑的中位天数
pub fn json(config: &Config, groups: &[Vec<Run>]) -> String {
    let num = |d: Option<f64>| d.map_or("null".to_owned(), |d| format!("{d:.4}"));
    let max_level = config.level_xp().len() as i64 + 1;
    let mut players = Vec::new();
    for g in groups {
        let levels: Vec<String> = (2..=max_level)
            .map(|l| num(median(g.iter().map(|r| r.level_day(l)))))
            .collect();
        let plots: Vec<String> = (config.rules().start_plots + 1..=config.rules().max_plots)
            .map(|p| num(median(g.iter().map(|r| r.plot_day(p)))))
            .collect();
        let slots: Vec<String> = (config.rules().market_start_slots + 1
            ..=config.market_max_slots())
            .map(|s| num(median(g.iter().map(|r| r.slot_day(s)))))
            .collect();
        let vases: Vec<String> = config
            .vases()
            .iter()
            .map(|v| {
                format!(
                    "\"{}\": {}",
                    v.id,
                    num(median(g.iter().map(|r| r.vase_day(&v.id))))
                )
            })
            .collect();
        let flowers: Vec<String> = config
            .flowers()
            .iter()
            .map(|f| {
                format!(
                    "\"{}\": [{}, {}]",
                    f.id,
                    num(median(g.iter().map(|r| r.flower_day(&f.id)))),
                    num(median(g.iter().map(|r| saving_days(r, config, &f.id))))
                )
            })
            .collect();
        let n = g.len() as f64;
        let daily: Vec<String> = (0..g[0].days.len())
            .map(|d| {
                let avg = |f: fn(&Day) -> f64| g.iter().map(|r| f(&r.days[d])).sum::<f64>() / n;
                format!(
                    "{{\"harvests\": {:.1}, \"orders\": {:.1}, \"groups\": {:.1}, \"waterings\": {:.1}, \"coins\": {:.1}, \"market_coins\": {:.1}, \"flower_coins\": {:.1}, \"xp\": {:.1}, \"flower_levels\": {:.1}, \"spent_on_plots\": {:.1}, \"spent_on_slots\": {:.1}, \"spent_on_flowers\": {:.1}, \"coins_end\": {:.1}, \"flower_coins_end\": {:.1}, \"level\": {:.1}, \"plots\": {:.1}, \"slots\": {:.1}}}",
                    avg(|x| x.harvests as f64),
                    avg(|x| x.orders as f64),
                    avg(|x| x.groups as f64),
                    avg(|x| x.waterings as f64),
                    avg(|x| x.coins_earned as f64),
                    avg(|x| x.market_coins as f64),
                    avg(|x| x.flower_coins_earned as f64),
                    avg(|x| x.xp_earned as f64),
                    avg(|x| x.flower_levels as f64),
                    avg(|x| x.spent_on_plots as f64),
                    avg(|x| x.spent_on_slots as f64),
                    avg(|x| x.spent_on_flowers as f64),
                    avg(|x| x.coins_end as f64),
                    avg(|x| x.flower_coins_end as f64),
                    avg(|x| x.level_end as f64),
                    avg(|x| x.plots_end as f64),
                    avg(|x| x.slots_end as f64),
                )
            })
            .collect();
        // 每次上线结束时的累计数：[第几天, 经验, 能拿去买地的金币]，几个种子取平均
        let timeline: Vec<String> = (0..g[0].timeline.len())
            .map(|i| {
                let avg = |f: fn(&crate::run::Point) -> f64| {
                    g.iter().map(|r| f(&r.timeline[i])).sum::<f64>() / n
                };
                format!(
                    "[{:.4}, {:.1}, {:.1}]",
                    avg(|p| p.day),
                    avg(|p| p.xp as f64),
                    avg(|p| (p.coins - p.spent_elsewhere) as f64),
                )
            })
            .collect();
        players.push(format!(
            "\"{}\": {{\"levels\": [{}], \"plots\": [{}], \"slots\": [{}], \"vases\": {{{}}}, \"first_star\": {}, \"stars\": {}, \"flower_levels\": {}, \"flowers\": {{{}}}, \"daily\": [{}], \"timeline\": [{}]}}",
            g[0].player.name,
            levels.join(", "),
            plots.join(", "),
            slots.join(", "),
            vases.join(", "),
            num(median(g.iter().map(Run::first_star_day))),
            num(median(g.iter().map(|r| Some(r.stars() as f64)))),
            num(median(g.iter().map(|r| Some(r.flower_levels() as f64)))),
            flowers.join(", "),
            daily.join(", "),
            timeline.join(", ")
        ));
    }
    format!("{{{}}}\n", players.join(", "))
}

/// 秒数写成好读的时长
fn duration(seconds: i64) -> String {
    match seconds {
        s if s < 60 => format!("{s} 秒"),
        s if s < 3600 => format!("{} 分", s / 60),
        s if s % 3600 == 0 => format!("{} 小时", s / 3600),
        s => format!("{:.1} 小时", s as f64 / 3600.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_needs_most_runs_to_get_there() {
        assert_eq!(median([Some(3.0), Some(1.0), Some(2.0)]), Some(2.0));
        assert_eq!(median([Some(1.0), None, Some(2.0)]), Some(2.0));
        assert_eq!(median([Some(1.0), None, None]), None);
        assert_eq!(median([Some(1.0), Some(2.0), None, None]), Some(2.0));
    }

    #[test]
    fn durations_read_well() {
        assert_eq!(duration(10), "10 秒");
        assert_eq!(duration(300), "5 分");
        assert_eq!(duration(7200), "2 小时");
        assert_eq!(duration(5400), "1.5 小时");
    }

    #[test]
    fn spans_read_well() {
        assert_eq!(span(15.0 * MINUTES), "15 分钟");
        assert_eq!(span(0.25), "6.0 小时");
        assert_eq!(span(2.54), "2.5 天");
        assert_eq!(days(Some(0.0)), "开局");
        assert_eq!(days(None), "没到");
    }
}
