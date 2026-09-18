//! garden-sim：数值模拟，在仓库根目录运行。
//!
//! ```text
//! garden-sim                         三种玩家各跑 5 个种子、40 天，输出 Markdown 报告
//! garden-sim --days 60 --seeds 10
//! garden-sim --content 别的目录      用另一套花和数值
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use sim::report;
use sim::run::{Player, simulate, start_of_play};

#[derive(Debug, Parser)]
#[command(name = "garden-sim", about = "梦幻花园数值模拟")]
struct Cli {
    /// content 目录
    #[arg(long, default_value = "content")]
    content: PathBuf,
    /// 玩几天
    #[arg(long, default_value_t = 40)]
    days: usize,
    /// 每种玩家跑几个随机种子
    #[arg(long, default_value_t = 5)]
    seeds: u64,
    /// 输出 JSON（给调数值的脚本用），不输出报告
    #[arg(long)]
    json: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let config = match content::load_dir(&cli.content) {
        Ok(config) => config,
        Err(e) => {
            eprintln!("{} 有 {} 个问题：", cli.content.display(), e.problems.len());
            for p in &e.problems {
                eprintln!("  - {p}");
            }
            return ExitCode::FAILURE;
        }
    };
    let start = start_of_play(&config);
    // 每次模拟互不相干，各开一个线程
    let groups: Vec<Vec<_>> = std::thread::scope(|scope| {
        [
            Player::always_online(),
            Player::every_two_hours(),
            Player::two_hours_a_day(),
        ]
        .map(|player| {
            (1..=cli.seeds)
                .map(|seed| {
                    let (config, player) = (&config, player.clone());
                    scope.spawn(move || simulate(config, &player, start, cli.days, seed))
                })
                .collect::<Vec<_>>()
        })
        .into_iter()
        .map(|handles| handles.into_iter().map(|h| h.join().unwrap()).collect())
        .collect()
    });
    if cli.json {
        print!("{}", report::json(&config, &groups));
    } else {
        print!("{}", report::render(&config, &groups, cli.days));
    }
    ExitCode::SUCCESS
}
