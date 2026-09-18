//! garden-bot：像玩家一样通过 WebSocket 玩，从新号一路玩到目标。
//!
//! ```text
//! garden-admin test-account --phone "+1 555 010 0100" --code 246810
//! DEV_TOOLS=true cargo run -p server
//! cargo run --release -p bot -- --phone "+1 555 010 0100" --code 246810
//! ```

use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use sim::run::Player;

use bot::{Goal, Options};

#[derive(Parser)]
#[command(
    name = "garden-bot",
    about = "像玩家一样通过 WebSocket 玩，做端到端测试（服务端要开 DEV_TOOLS）"
)]
struct Cli {
    /// 服务端地址
    #[arg(long, default_value = "http://localhost:8080")]
    server: String,
    /// 测试账号的手机号（garden-admin test-account 建的）
    #[arg(long)]
    phone: String,
    /// 测试账号的固定验证码
    #[arg(long)]
    code: String,
    /// 按哪种玩家的作息玩
    #[arg(long, value_enum, default_value_t = Kind::Online)]
    player: Kind,
    /// 玩到什么时候
    #[arg(long, value_enum, default_value_t = Until::Star)]
    until: Until,
    /// --until days 时玩几天
    #[arg(long, default_value_t = 7.0)]
    days: f64,
    /// 最多玩几天（游戏里的时间），还没达成目标就算失败
    #[arg(long, default_value_t = 365.0)]
    max_days: f64,
    /// 每发这么多个操作故意断一次线
    #[arg(long)]
    drop_every: Option<u64>,
    /// 每发这么多个操作在「另一台设备」上登录一次，把自己挤下线
    #[arg(long)]
    relogin_every: Option<u64>,
    /// 报给服务端的客户端版本
    #[arg(long, default_value = "1.0.0")]
    client_version: String,
    /// 不打印升级、买地、买市场位、花瓶、解锁、升星
    #[arg(long, short)]
    quiet: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum Kind {
    /// 8 点到 24 点每 5 分钟上线一次
    Online,
    /// 8、10……22 点各上线一次
    #[value(name = "2h")]
    TwoHours,
    /// 每天玩 2 小时：8:00、12:30、18:30、22:00 各玩半小时
    #[value(name = "2h-a-day")]
    TwoHoursADay,
}

#[derive(Clone, Copy, ValueEnum)]
enum Until {
    /// 到能给花升级的等级，并且把一种花升出了第一颗星
    Star,
    /// 所有花都能种
    All,
    /// 玩够 --days 天
    Days,
    /// 只上线一次，做完能做的就停，不快进时间（服务端不用开开发工具，可以检查线上）
    Visit,
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let opts = Options {
        server: cli.server,
        phone: cli.phone,
        code: cli.code,
        client_version: cli.client_version,
        player: match cli.player {
            Kind::Online => Player::always_online(),
            Kind::TwoHours => Player::every_two_hours(),
            Kind::TwoHoursADay => Player::two_hours_a_day(),
        },
        goal: match cli.until {
            Until::Star => Goal::FirstStar,
            Until::All => Goal::AllFlowers,
            Until::Days => Goal::Days(cli.days),
            Until::Visit => Goal::OneVisit,
        },
        max_days: cli.max_days,
        drop_every: cli.drop_every,
        relogin_every: cli.relogin_every,
        verbose: !cli.quiet,
    };
    match bot::run(&opts).await {
        Ok(s) => {
            println!(
                "玩了 {:.2} 天：{} 级，{} 块地，{} 个市场位，{} 颗星；发了 {} 个操作，被拒绝 {} 个，断线重连 {} 次，被挤下线 {} 次",
                s.days,
                s.state.level,
                s.state.plots.len(),
                s.state.market.len(),
                s.state
                    .flowers
                    .values()
                    .map(|f| f.buffs.len())
                    .sum::<usize>(),
                s.ops,
                s.refused.len(),
                s.reconnects,
                s.kicks
            );
            for r in &s.refused {
                println!("  被拒绝：{r}");
            }
            if s.refused.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(e) => {
            eprintln!("garden-bot: {e:#}");
            ExitCode::FAILURE
        }
    }
}
