//! 把几次模拟的结果汇总成 Markdown 表格，和方案里的节奏目标对比。
//! 同一种玩家跑多个随机种子，里程碑取中位数。

use std::fmt::Write;

use engine::{Config, Grade};

use crate::run::{Event, Kind, Run};

/// 节奏目标：一直在线、每 2 小时两种玩家各自的天数范围
struct Target {
    what: &'static str,
    day: fn(&Run, &Config) -> Option<f64>,
    always: (f64, f64),
    every2h: (f64, f64),
}

const TARGETS: [Target; 2] = [
    Target {
        what: "到 20 级",
        day: |r, _| r.level_day(20),
        always: (2.5, 3.5),
        every2h: (7.0, 10.0),
    },
    Target {
        what: "买齐所有地",
        day: |r, c| r.plot_day(c.rules().max_plots),
        always: (15.0, 20.0),
        every2h: (31.0, 39.0),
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

fn days(d: Option<f64>) -> String {
    match d {
        Some(d) => format!("{d:.1}"),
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

/// 第一天新开放了几朵花（开局就能种的不算）
fn first_day_flowers(run: &Run) -> f64 {
    run.events
        .iter()
        .filter(|e| matches!(e, Event::Flower { day, .. } if *day > 0.0 && *day < 1.0))
        .count() as f64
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

/// 汇总：groups 里每组是同一种玩家的几次模拟
pub fn render(config: &Config, groups: &[Vec<Run>], days_simulated: usize) -> String {
    let mut out = String::new();
    let names: Vec<&str> = groups.iter().map(|g| g[0].player.name).collect();
    let seeds = groups.first().map_or(0, Vec::len);
    let _ = writeln!(
        out,
        "# 数值模拟\n\n每种玩家跑 {seeds} 个随机种子、{days_simulated} 天，下面的天数是中位数，从第一次上线算起。\n"
    );

    // 节奏目标
    let _ = writeln!(out, "## 和节奏目标比\n");
    let _ = writeln!(out, "| 目标 | {} |", names.join(" | "));
    let _ = writeln!(out, "|---|{}", "---|".repeat(names.len()));
    for t in &TARGETS {
        let mut row = format!("| {} |", t.what);
        for g in groups {
            let d = median(g.iter().map(|r| (t.day)(r, config)));
            let range = match g[0].player.kind {
                Kind::AlwaysOnline => t.always,
                Kind::EveryTwoHours => t.every2h,
            };
            let got = d.map_or("没到".to_owned(), |d| format!("{d:.1} 天"));
            let _ = write!(
                row,
                " {got}（目标 {}–{} 天）{} |",
                range.0,
                range.1,
                verdict(d, range)
            );
        }
        let _ = writeln!(out, "{row}");
    }
    let mut row = "| 第一天新开放的花（目标 2–3 朵） |".to_owned();
    for g in groups {
        let n = median(g.iter().map(|r| Some(first_day_flowers(r)))).unwrap_or(0.0);
        let ok = if (2.0..=3.0).contains(&n) {
            "✓"
        } else if n < 2.0 {
            "偏少"
        } else {
            "偏多"
        };
        let _ = write!(row, " {n:.0} 朵 {ok} |");
    }
    let _ = writeln!(out, "{row}");

    // 里程碑
    let _ = writeln!(out, "\n## 里程碑（天）\n");
    let _ = writeln!(out, "| | {} |", names.join(" | "));
    let _ = writeln!(out, "|---|{}", "---|".repeat(names.len()));
    let max_level = config.level_xp().len() as i64 + 1;
    for level in (5..=max_level).step_by(5) {
        let cells: Vec<String> = groups
            .iter()
            .map(|g| days(median(g.iter().map(|r| r.level_day(level)))))
            .collect();
        let _ = writeln!(out, "| {level} 级 | {} |", cells.join(" | "));
    }
    for plots in [8, 16, 24, 32, 48, config.rules().max_plots] {
        let cells: Vec<String> = groups
            .iter()
            .map(|g| days(median(g.iter().map(|r| r.plot_day(plots)))))
            .collect();
        let _ = writeln!(out, "| {plots} 块地 | {} |", cells.join(" | "));
    }
    let cells: Vec<String> = groups
        .iter()
        .map(|g| days(median(g.iter().map(Run::first_star_day))))
        .collect();
    let _ = writeln!(out, "| 第一颗星 | {} |", cells.join(" | "));
    let cells: Vec<String> = groups
        .iter()
        .map(|g| {
            let n = median(g.iter().map(|r| Some(r.stars() as f64))).unwrap_or(0.0);
            format!("{n:.0} 颗")
        })
        .collect();
    let _ = writeln!(
        out,
        "| 第 {days_simulated} 天一共几颗星 | {} |",
        cells.join(" | ")
    );

    // 每天
    let _ = writeln!(out, "\n## 每天做了多少（几个种子的平均）\n");
    let _ = writeln!(
        out,
        "| 第几天 | {} |",
        names
            .iter()
            .map(|n| format!("{n}：订单 / 收获 / 浇水 / 等级 / 地"))
            .collect::<Vec<_>>()
            .join(" | ")
    );
    let _ = writeln!(out, "|---|{}", "---|".repeat(names.len()));
    for d in [1, 2, 3, 5, 7, 10, 14, 21, 30, 40] {
        if d > days_simulated {
            continue;
        }
        let cells: Vec<String> = groups
            .iter()
            .map(|g| {
                let n = g.len() as f64;
                let avg = |f: &dyn Fn(&crate::run::Day) -> f64| {
                    g.iter().map(|r| f(&r.days[d - 1])).sum::<f64>() / n
                };
                format!(
                    "{:.0} / {:.0} / {:.0} / {:.0} / {:.0}",
                    avg(&|x| x.orders as f64),
                    avg(&|x| x.harvests as f64),
                    avg(&|x| x.waterings as f64),
                    avg(&|x| x.level_end as f64),
                    avg(&|x| x.plots_end as f64),
                )
            })
            .collect();
        let _ = writeln!(out, "| {d} | {} |", cells.join(" | "));
    }

    // 每朵花
    let _ = writeln!(out, "\n## 每朵花第几天能种（括号里是攒花币用了几天）\n");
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
                    Some(s) if day.is_some() => format!("{}（{s:.1}）", days(day)),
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
    let num = |d: Option<f64>| d.map_or("null".to_owned(), |d| format!("{d:.2}"));
    let max_level = config.level_xp().len() as i64 + 1;
    let mut players = Vec::new();
    for g in groups {
        let levels: Vec<String> = (2..=max_level)
            .map(|l| num(median(g.iter().map(|r| r.level_day(l)))))
            .collect();
        let plots: Vec<String> = (config.rules().start_plots + 1..=config.rules().max_plots)
            .map(|p| num(median(g.iter().map(|r| r.plot_day(p)))))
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
                let avg = |f: fn(&crate::run::Day) -> f64| {
                    g.iter().map(|r| f(&r.days[d])).sum::<f64>() / n
                };
                format!(
                    "[{:.1}, {:.1}, {:.1}, {:.1}, {:.1}, {:.1}, {:.1}, {:.1}, {:.1}, {:.1}]",
                    avg(|x| x.orders as f64),
                    avg(|x| x.harvests as f64),
                    avg(|x| x.waterings as f64),
                    avg(|x| x.coins_end as f64),
                    avg(|x| x.flower_coins_end as f64),
                    avg(|x| x.level_end as f64),
                    avg(|x| x.plots_end as f64),
                    avg(|x| x.coins_earned as f64),
                    avg(|x| x.flower_coins_earned as f64),
                    avg(|x| x.xp_earned as f64),
                )
            })
            .collect();
        players.push(format!(
            "\"{}\": {{\"levels\": [{}], \"plots\": [{}], \"first_star\": {}, \"stars\": {}, \"flowers\": {{{}}}, \"daily\": [{}]}}",
            g[0].player.name,
            levels.join(", "),
            plots.join(", "),
            num(median(g.iter().map(Run::first_star_day))),
            num(median(g.iter().map(|r| Some(r.stars() as f64)))),
            flowers.join(", "),
            daily.join(", ")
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
}
