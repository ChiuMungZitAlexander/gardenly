//! 端到端：起一个真的服务端（开着开发工具），机器人用测试账号从新号开始，
//! 通过 WebSocket 一路玩到 20 级、给花升出第一颗星，中途故意断线、被挤下线。

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use bot::{Goal, Options};
use server::clock::{Clock, ShiftedClock, SystemClock};
use server::config_store::{self, ImportOptions};
use server::{AppState, app};
use sim::run::Player;
use sqlx::PgPool;

const PHONE: &str = "+15550100100";
const CODE: &str = "246810";

/// 导入仓库里的花和数值，建测试账号，在随便一个端口上起服务端
async fn serve(db: PgPool, dev_tools: bool) -> SocketAddr {
    let clock = Arc::new(ShiftedClock::new(Arc::new(SystemClock), 0));
    let state = AppState {
        clock: clock.clone(),
        dev_clock: dev_tools.then(|| clock.clone()),
        ..AppState::new(db.clone())
    };
    let content = content::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content"))
        .unwrap_or_else(|e| panic!("{e}"));
    let options = ImportOptions {
        dry_run: false,
        allow_change: false,
    };
    config_store::import(&db, &content, options).await.unwrap();
    state.live.reload(&db).await.unwrap();
    server::auth::set_test_account(&db, clock.now(), PHONE, CODE, Some("机器人"))
        .await
        .unwrap();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let service = app(state).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    addr
}

fn options(addr: SocketAddr) -> Options {
    Options {
        server: format!("http://{addr}"),
        phone: PHONE.to_owned(),
        code: CODE.to_owned(),
        client_version: "1.0.0".to_owned(),
        player: Player::always_online(),
        goal: Goal::FirstStar,
        max_days: 10.0,
        drop_every: None,
        relogin_every: None,
        verbose: false,
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn one_visit_needs_no_dev_tools(db: PgPool) {
    let addr = serve(db, false).await;
    let opts = Options {
        goal: Goal::OneVisit,
        ..options(addr)
    };
    let s = bot::run(&opts).await.unwrap_or_else(|e| panic!("{e:#}"));
    assert!(s.refused.is_empty(), "{:?}", s.refused);
    // 开局的地都种上、浇了水
    assert!(
        s.state.plots.iter().all(|p| p.ready_at().is_some()),
        "{:?}",
        s.state.plots
    );
    // 没有快进：只过了真实的几秒
    assert!(s.days < 0.001, "{} days", s.days);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn plays_from_a_new_account_to_the_first_star(db: PgPool) {
    let addr = serve(db, true).await;
    let opts = Options {
        drop_every: Some(997),
        relogin_every: Some(1999),
        ..options(addr)
    };
    let s = bot::run(&opts).await.unwrap_or_else(|e| panic!("{e:#}"));
    assert!(s.refused.is_empty(), "{:?}", s.refused);
    assert!(s.state.level >= 20, "{}", s.state.level);
    let stars: usize = s.state.flowers.values().map(|f| f.buffs.len()).sum();
    assert!(stars >= 1);
    // 一路上花瓶都买了，花艺在市场上卖过，市场位也多买了
    let config = content::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content"))
        .unwrap_or_else(|e| panic!("{e}"));
    for v in config.vases() {
        assert!(s.state.has_vase(&config, &v.id), "{}", v.id);
    }
    assert!(
        s.state.market.len() > config.rules().market_start_slots,
        "{} 个市场位",
        s.state.market.len()
    );
    assert!(s.reconnects >= 3, "{} reconnects", s.reconnects);
    assert!(s.kicks >= 2, "{} kicks", s.kicks);
    println!("{s:?}");
}
