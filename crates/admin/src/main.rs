//! garden-admin：梦幻花园的管理命令，在仓库根目录运行。
//!
//! ```text
//! garden-admin check                    只校验 content/，不连数据库
//! garden-admin import --dry-run         校验并和数据库对比，不写
//! garden-admin import                   写入数据库，配置版本加一
//! garden-admin import --allow-change    改已有的花或花瓶时要加这个
//! garden-admin test-account --phone "+1 555 010 0100" --code 246810 [--nickname 测试一号]
//!                                       建测试账号：不发短信，用固定验证码登录
//! garden-admin min-client-version       看最低客户端版本
//! garden-admin min-client-version 1.2.0 改最低客户端版本，旧客户端要更新才能进
//! ```
//!
//! 数据库地址读环境变量 `DATABASE_URL`（也可以写在 `.env` 里）。

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use server::auth;
use server::clock::{Clock, SystemClock};
use server::config_store::{self, ImportOptions, ImportPlan, ImportResult};
use server::live::{self, ClientVersion};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

#[derive(Debug, Parser)]
#[command(name = "garden-admin", about = "梦幻花园的管理命令")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// 只校验花、花瓶和全局数值，不连数据库
    Check {
        /// content 目录
        #[arg(long, default_value = "content")]
        content: PathBuf,
    },
    /// 校验后把花、花瓶和全局数值导入数据库
    Import {
        /// content 目录
        #[arg(long, default_value = "content")]
        content: PathBuf,
        /// 只和数据库对比，不写
        #[arg(long)]
        dry_run: bool,
        /// 允许改已有的花和花瓶
        #[arg(long)]
        allow_change: bool,
    },
    /// 建测试账号，或者把已有账号改成测试账号：不发短信，用固定验证码登录
    TestAccount {
        /// 手机号，带国家码，可以是虚构号码，比如 "+1 555 010 0100"
        #[arg(long)]
        phone: String,
        /// 固定的 6 位验证码
        #[arg(long)]
        code: String,
        /// 昵称；不填时新账号随机起名，已有账号不改
        #[arg(long)]
        nickname: Option<String>,
    },
    /// 看或改最低客户端版本：低于它的客户端连不上，在线的会被要求更新后断开
    MinClientVersion {
        /// 新的最低版本，比如 1.2.0；不填就只看
        version: Option<ClientVersion>,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    let _ = dotenvy::dotenv();
    match run(Cli::parse()).await {
        Ok(code) => code,
        Err(err) => {
            eprintln!("出错了：{err:#}");
            ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        Command::Check { content } => {
            let Some(config) = load_content(&content) else {
                return Ok(ExitCode::FAILURE);
            };
            println!(
                "content 没问题：{} 种花，{} 个花瓶，最多 {} 块地、{} 个市场位，最高 {} 级。",
                config.flowers().len(),
                config.vases().len(),
                config.rules().max_plots,
                config.market_max_slots(),
                config.level_xp().len() + 1
            );
            Ok(ExitCode::SUCCESS)
        }
        Command::Import {
            content,
            dry_run,
            allow_change,
        } => {
            let Some(config) = load_content(&content) else {
                return Ok(ExitCode::FAILURE);
            };
            let db = connect().await?;
            let options = ImportOptions {
                dry_run,
                allow_change,
            };
            let report = config_store::import(&db, &config, options).await?;
            for line in describe(&report.plan) {
                println!("{line}");
            }
            let (message, code) = outcome(&report.result);
            println!("{message}");
            Ok(code)
        }
        Command::TestAccount {
            phone,
            code,
            nickname,
        } => {
            let db = connect().await?;
            let now = SystemClock.now();
            let (account, created) =
                auth::set_test_account(&db, now, &phone, &code, nickname.as_deref()).await?;
            println!(
                "测试账号 {}（{}）{}，验证码固定是 {code}。",
                account.phone,
                account.nickname,
                if created { "建好了" } else { "已更新" }
            );
            Ok(ExitCode::SUCCESS)
        }
        Command::MinClientVersion { version } => {
            let db = connect().await?;
            let Some(version) = version else {
                let current = live::min_client_version(&db).await?;
                println!("最低客户端版本是 {current}。");
                return Ok(ExitCode::SUCCESS);
            };
            let old = live::set_min_client_version(&db, version).await?;
            if old == version {
                println!("最低客户端版本本来就是 {version}，没有变。");
            } else {
                println!(
                    "最低客户端版本 {old} → {version}。低于 {version} 的客户端要更新才能进，在线的会被断开。"
                );
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

/// 连 `DATABASE_URL` 的库，并跑完迁移
async fn connect() -> Result<PgPool> {
    let url =
        std::env::var("DATABASE_URL").context("DATABASE_URL is not set (see .env.example)")?;
    let db = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .context("connecting to the database")?;
    server::MIGRATOR
        .run(&db)
        .await
        .context("running migrations")?;
    Ok(db)
}

/// 读并校验 content 目录；有问题就打印出来，返回 None
fn load_content(dir: &Path) -> Option<engine::Config> {
    match content::load_dir(dir) {
        Ok(config) => Some(config),
        Err(e) => {
            eprintln!("{} 有 {} 个问题：", dir.display(), e.problems.len());
            for p in &e.problems {
                eprintln!("  - {p}");
            }
            None
        }
    }
}

/// 这次导入和库里相比的变化，一行一条
fn describe(plan: &ImportPlan) -> Vec<String> {
    let mut lines = Vec::new();
    for (what, added, changed, not_in_files) in [
        ("花", &plan.added, &plan.changed, &plan.not_in_files),
        (
            "花瓶",
            &plan.vases_added,
            &plan.vases_changed,
            &plan.vases_not_in_files,
        ),
    ] {
        if !added.is_empty() {
            lines.push(format!(
                "新增的{what}（{}）：{}",
                added.len(),
                added.join(", ")
            ));
        }
        if !changed.is_empty() {
            lines.push(format!("改了的{what}（{}）：", changed.len()));
            for c in changed {
                lines.push(format!("  {}：{}", c.id, c.fields.join(", ")));
            }
        }
        if !not_in_files.is_empty() {
            lines.push(format!(
                "库里有、文件里没有的{what}（不会删除）：{}",
                not_in_files.join(", ")
            ));
        }
    }
    for (changed, what) in [
        (plan.rules_changed, "全局数值"),
        (plan.level_xp_changed, "每级经验"),
        (plan.plot_costs_changed, "地价"),
    ] {
        if changed {
            lines.push(format!("{what}：有变化"));
        }
    }
    lines
}

fn outcome(result: &ImportResult) -> (String, ExitCode) {
    match result {
        ImportResult::NoChanges => (
            "和数据库里一样，没有要导入的。".to_owned(),
            ExitCode::SUCCESS,
        ),
        ImportResult::DryRun => (
            "这是 --dry-run，没有写入数据库。".to_owned(),
            ExitCode::SUCCESS,
        ),
        ImportResult::NeedsAllowChange => (
            "要改已有的花或花瓶：确认没问题后加 --allow-change 再运行一次。这次没有写入数据库。"
                .to_owned(),
            ExitCode::FAILURE,
        ),
        ImportResult::Imported { version } => (
            format!("导入完成，配置版本现在是 {version}。"),
            ExitCode::SUCCESS,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;
    use server::config_store::FlowerChange;

    #[test]
    fn the_command_line_is_well_formed() {
        Cli::command().debug_assert();
    }

    #[test]
    fn import_flags_parse() {
        let cli = Cli::parse_from(["garden-admin", "import", "--dry-run", "--content", "x"]);
        let Command::Import {
            content,
            dry_run,
            allow_change,
        } = cli.command
        else {
            panic!("expected import");
        };
        assert_eq!(content, PathBuf::from("x"));
        assert!(dry_run && !allow_change);
    }

    #[test]
    fn describes_every_kind_of_change() {
        let plan = ImportPlan {
            added: vec!["rose".into(), "tulip".into()],
            changed: vec![FlowerChange {
                id: "daisy".into(),
                fields: vec!["grow_seconds".into(), "xp".into()],
            }],
            not_in_files: vec!["old".into()],
            vases_added: vec!["jar".into()],
            vases_changed: vec![FlowerChange {
                id: "clay".into(),
                fields: vec!["price_pct".into()],
            }],
            vases_not_in_files: vec!["urn".into()],
            rules_changed: true,
            level_xp_changed: false,
            plot_costs_changed: true,
        };
        assert_eq!(
            describe(&plan),
            [
                "新增的花（2）：rose, tulip",
                "改了的花（1）：",
                "  daisy：grow_seconds, xp",
                "库里有、文件里没有的花（不会删除）：old",
                "新增的花瓶（1）：jar",
                "改了的花瓶（1）：",
                "  clay：price_pct",
                "库里有、文件里没有的花瓶（不会删除）：urn",
                "全局数值：有变化",
                "地价：有变化",
            ]
        );
        assert!(describe(&ImportPlan::default()).is_empty());
    }
}
