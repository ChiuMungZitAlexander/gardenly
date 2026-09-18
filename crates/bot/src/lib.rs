//! 命令行机器人：像玩家一样通过 WebSocket 玩，用来做端到端测试。
//!
//! 玩法策略和数值模拟共用 [`sim::strategy`]，作息也和模拟玩家一样（[`sim::run::Player`]）。
//! 两次上线之间用开发工具 `dev_advance` 把服务端时间快进过去，所以服务端要开 `DEV_TOOLS`；
//! 只上线一次（[`Goal::OneVisit`]）时不快进，可以拿来检查线上。
//! 只能用测试账号（`garden-admin test-account`），因为要知道验证码。
//!
//! 可以故意断线（发完操作不等回复就断）和在「另一台设备」上登录把自己挤下线，
//! 检查重连以后按服务端的状态接着玩，不会重发操作。

pub mod client;

use anyhow::{Context, bail};
use engine::{Config, FlowerStatus, Millis, PlayerState};
use serde_json::{Value, json};
use sim::run::{DAY, Player, wait_for_order};
use sim::strategy::{Action, next_action};

use crate::client::{Closed, Conn, Http};

/// 玩到什么时候
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Goal {
    /// 到能给花升级的等级，并且把一种花升出了第一颗星
    FirstStar,
    /// 所有花都能种了（已经下架的不算）
    AllFlowers,
    /// 玩够这么多天（游戏里的时间）
    Days(f64),
    /// 只上线一次：做完手上能做的就停，不快进时间。服务端不用开开发工具，可以拿来检查线上
    OneVisit,
}

#[derive(Debug, Clone)]
pub struct Options {
    /// 服务端地址，比如 `http://localhost:8080`
    pub server: String,
    /// 测试账号的手机号和固定验证码
    pub phone: String,
    pub code: String,
    pub client_version: String,
    pub player: Player,
    pub goal: Goal,
    /// 最多玩这么多天（游戏里的时间），还没达成目标就算失败
    pub max_days: f64,
    /// 每发这么多个操作，就有一个发完不等回复直接断线，再连回来
    pub drop_every: Option<u64>,
    /// 每发这么多个操作，就在「另一台设备」上登录一次，把自己挤下线，再用新令牌连回来
    pub relogin_every: Option<u64>,
    /// 把升级、买地、买市场位、花瓶、解锁、升星打印出来
    pub verbose: bool,
}

/// 玩完的结果
#[derive(Debug, Clone)]
pub struct Summary {
    /// 发了多少个操作（包括快进）
    pub ops: u64,
    /// 被规则拒绝的操作，比如 `water: not_enough_water`；策略没问题时应该一个都没有
    pub refused: Vec<String>,
    /// 断线后重连了几次（不算被挤下线）
    pub reconnects: u64,
    /// 被挤下线几次
    pub kicks: u64,
    /// 玩了多少天（游戏里的时间）
    pub days: f64,
    pub state: PlayerState,
}

/// 同一个操作连续被拒绝这么多次就停下来，免得策略出错时一直重试
const MAX_SAME_REFUSAL: usize = 5;
/// 不是自己挤自己的「被挤下线」最多忍几次：多半是别人也在用这个账号
const MAX_FOREIGN_KICKS: u64 = 3;
/// 服务端还没导入配置（4503）时最多等几次
const MAX_NOT_READY: u32 = 10;
/// 被限速以后歇多久再发
const RATE_LIMIT_PAUSE: std::time::Duration = std::time::Duration::from_millis(500);

/// 照 `opts` 玩，直到达成目标
pub async fn run(opts: &Options) -> anyhow::Result<Summary> {
    let http = Http::new(&opts.server)?;
    let mut bot = Bot {
        token: http.log_in(&opts.phone, &opts.code).await?,
        config: http.config().await?,
        http,
        opts,
        fresh_token: false,
        foreign_kicks: 0,
        ops: 0,
        refused: Vec::new(),
        reconnects: 0,
        kicks: 0,
    };
    let (mut conn, hello) = bot.connect().await?;
    let mut game = Game::from_message(&hello)?;
    let start = game.now;
    let day = |t: Millis| (t - start) as f64 / DAY as f64;
    // 这次上线是什么时候开始的；连上就算一次上线
    let mut arrived = game.now;
    let mut last_refusal: Option<(String, usize)> = None;

    while !bot.reached(&game, start) {
        if day(game.now) > opts.max_days {
            bail!(
                "玩了 {:.1} 天还没达成目标：{} 级，{} 块地，{} 个市场位，{} 颗星",
                day(game.now),
                game.state.level,
                game.state.plots.len(),
                game.state.market.len(),
                stars(&game.state)
            );
        }
        if conn.config_changed {
            bot.config = bot.http.config().await?;
            conn.config_changed = false;
        }

        let config = &bot.config.1;
        let next_visit = opts.player.next_visit_after(arrived);
        let visit_at = |t| opts.player.visit_at(t);
        let op = match next_action(&game.state, config, game.now, &visit_at) {
            Some(action) => op_for(&action),
            None if opts.goal == Goal::OneVisit => break,
            None => {
                // 没事可做：等订单位冷却完接着交，或者下线到下次上线
                let until = wait_for_order(&game.state, arrived, game.now, next_visit)
                    .unwrap_or(next_visit);
                json!({ "op": "dev_advance", "ms": (until - game.now).max(1) })
            }
        };
        bot.ops += 1;
        let before = game.state.clone();

        if opts.drop_every.is_some_and(|k| bot.ops.is_multiple_of(k)) {
            // 发完就断，不知道服务端做没做；重连后以 hello 的状态为准，不重发
            let _ = conn.send(op).await;
            drop(conn);
            bot.reconnects += 1;
            let hello;
            (conn, hello) = bot.connect().await?;
            game = Game::from_message(&hello)?;
        } else {
            if opts
                .relogin_every
                .is_some_and(|k| bot.ops.is_multiple_of(k))
            {
                // 在另一台设备上登录：旧令牌作废，这条连接马上会被关掉
                bot.token = bot.http.log_in(&opts.phone, &opts.code).await?;
                bot.fresh_token = true;
            }
            match conn.call(op.clone()).await {
                // 发得太快被限速（没开开发工具的服务端每秒只收 10 个操作）：歇一下再接着来
                Ok(reply) if reply["code"] == "rate_limited" => {
                    tokio::time::sleep(RATE_LIMIT_PAUSE).await;
                    continue;
                }
                Ok(reply) => {
                    game = Game::from_message(&reply)?;
                    if reply["ok"] == true {
                        last_refusal = None;
                    } else {
                        let what =
                            format!("{}: {}", op["op"].as_str().unwrap_or("?"), reply["code"]);
                        let times = match &last_refusal {
                            Some((w, t)) if *w == what => t + 1,
                            _ => 1,
                        };
                        if times >= MAX_SAME_REFUSAL {
                            bail!(
                                "同一个操作连续被拒绝 {times} 次：{what}（{}）",
                                reply["msg"]
                            );
                        }
                        last_refusal = Some((what.clone(), times));
                        bot.refused.push(what);
                    }
                }
                Err(err) => {
                    let Some(closed) = err.downcast_ref::<Closed>() else {
                        return Err(err);
                    };
                    bot.on_closed(closed).await?;
                    let hello;
                    (conn, hello) = bot.connect().await?;
                    game = Game::from_message(&hello)?;
                }
            }
        }

        if opts.verbose {
            print_changes(&before, &game.state, &bot.config.1, game.now, day(game.now));
        }
        // 到了下次上线的时间，就是新的一次上线
        if game.now >= next_visit {
            arrived = game.now;
        }
    }

    Ok(Summary {
        ops: bot.ops,
        refused: bot.refused,
        reconnects: bot.reconnects,
        kicks: bot.kicks,
        days: day(game.now),
        state: game.state,
    })
}

struct Bot<'a> {
    http: Http,
    opts: &'a Options,
    token: String,
    /// 自己刚在「另一台设备」上登录过：接下来的 4409 是自己挤的
    fresh_token: bool,
    foreign_kicks: u64,
    config: (i64, Config),
    ops: u64,
    refused: Vec<String>,
    reconnects: u64,
    kicks: u64,
}

impl Bot<'_> {
    /// 连上；服务端还没准备好就等一等，令牌不对就重新登录
    async fn connect(&mut self) -> anyhow::Result<(Conn, Value)> {
        let mut not_ready = 0;
        let mut relogged = false;
        loop {
            match Conn::open(&self.http, &self.token, &self.opts.client_version).await {
                Ok((conn, hello)) => {
                    if hello["config_version"] != self.config.0 {
                        self.config = self.http.config().await?;
                    }
                    return Ok((conn, hello));
                }
                Err(err) => {
                    let Some(closed) = err.downcast_ref::<Closed>() else {
                        return Err(err);
                    };
                    match closed.code {
                        Some(4503) if not_ready < MAX_NOT_READY => {
                            not_ready += 1;
                            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                        }
                        Some(4401 | 4409) if !relogged => {
                            relogged = true;
                            self.token =
                                self.http.log_in(&self.opts.phone, &self.opts.code).await?;
                        }
                        Some(4426) => bail!(
                            "服务端要更新的客户端，现在报的版本是 {}",
                            self.opts.client_version
                        ),
                        _ => return Err(err).context("连不上服务端"),
                    }
                }
            }
        }
    }

    /// 连接被关掉了：被挤下线就换令牌，其他情况直接重连
    async fn on_closed(&mut self, closed: &Closed) -> anyhow::Result<()> {
        match closed.code {
            Some(4409) => {
                self.kicks += 1;
                if self.fresh_token {
                    self.fresh_token = false;
                } else {
                    self.foreign_kicks += 1;
                    if self.foreign_kicks > MAX_FOREIGN_KICKS {
                        bail!("一直被挤下线，可能别人也在用这个账号");
                    }
                    self.token = self.http.log_in(&self.opts.phone, &self.opts.code).await?;
                }
            }
            Some(4401) => {
                self.token = self.http.log_in(&self.opts.phone, &self.opts.code).await?;
            }
            Some(4426) => bail!("{closed}：客户端版本太旧"),
            _ => self.reconnects += 1,
        }
        Ok(())
    }

    fn reached(&self, game: &Game, start: Millis) -> bool {
        let config = &self.config.1;
        let state = &game.state;
        match self.opts.goal {
            Goal::FirstStar => {
                state.level >= config.rules().flower_upgrade_level && stars(state) > 0
            }
            Goal::AllFlowers => config.flowers().iter().all(|f| {
                matches!(
                    state.flower_status(config, &f.id, game.now),
                    FlowerStatus::Ok | FlowerStatus::Ended
                )
            }),
            Goal::Days(days) => (game.now - start) as f64 >= days * DAY as f64,
            Goal::OneVisit => false,
        }
    }
}

/// 从服务端消息里拿到的存档和服务端时间
struct Game {
    state: PlayerState,
    now: Millis,
}

impl Game {
    fn from_message(msg: &Value) -> anyhow::Result<Self> {
        let now = msg["server_now"]
            .as_i64()
            .with_context(|| format!("消息里没有 server_now：{msg}"))?;
        let state = serde_json::from_value(msg["state"].clone())
            .with_context(|| format!("看不懂消息里的 state：{msg}"))?;
        Ok(Self { state, now })
    }
}

/// 策略的一步对应的操作
pub fn op_for(action: &Action) -> Value {
    match action {
        Action::Harvest { plot } => json!({ "op": "harvest", "plot": plot }),
        Action::ResolveReroll { replace } => json!({ "op": "resolve_reroll", "replace": replace }),
        Action::MarketCollect { slot } => json!({ "op": "market_collect", "slot": slot }),
        Action::UnlockVase { vase_id } => json!({ "op": "unlock_vase", "vase_id": vase_id }),
        Action::UnlockFlower { flower_id } => {
            json!({ "op": "unlock_flower", "flower_id": flower_id })
        }
        Action::RejectOrder { slot } => json!({ "op": "order_reject", "slot": slot }),
        Action::CompleteOrder { slot } => json!({ "op": "order_complete", "slot": slot }),
        Action::MarketList { slot, arrangement } => json!({
            "op": "market_list",
            "slot": slot,
            "vase_id": arrangement.vase_id,
            "flowers": arrangement.flowers,
        }),
        Action::Arrange { arrangement, qty } => json!({
            "op": "arrange",
            "vase_id": arrangement.vase_id,
            "flowers": arrangement.flowers,
            "qty": qty,
        }),
        Action::LevelUp { flower_id } => json!({ "op": "level_up", "flower_id": flower_id }),
        Action::BuyMarketSlot => json!({ "op": "buy_market_slot" }),
        Action::BuyPlot => json!({ "op": "buy_plot" }),
        Action::Reroll { flower_id, slot } => {
            json!({ "op": "reroll", "flower_id": flower_id, "slot": slot })
        }
        Action::Water { plot } => json!({ "op": "water", "plot": plot }),
        Action::Plant { plot, flower_id } => {
            json!({ "op": "plant", "plot": plot, "flower_id": flower_id })
        }
    }
}

fn stars(state: &PlayerState) -> usize {
    state.flowers.values().map(|f| f.buffs.len()).sum()
}

/// 打印升级、买地、买市场位、花瓶、解锁、升星
fn print_changes(
    before: &PlayerState,
    after: &PlayerState,
    config: &Config,
    now: Millis,
    day: f64,
) {
    if after.level > before.level {
        println!("第 {day:.2} 天：升到 {} 级", after.level);
    }
    if after.plots.len() > before.plots.len() {
        println!("第 {day:.2} 天：有 {} 块地了", after.plots.len());
    }
    if after.market.len() > before.market.len() {
        println!("第 {day:.2} 天：有 {} 个市场位了", after.market.len());
    }
    for v in config.vases() {
        if after.has_vase(config, &v.id) && !before.has_vase(config, &v.id) {
            println!("第 {day:.2} 天：有{}了", v.name);
        }
    }
    for f in config.flowers() {
        let ok = |s: &PlayerState| s.flower_status(config, &f.id, now) == FlowerStatus::Ok;
        if ok(after) && !ok(before) {
            println!("第 {day:.2} 天：能种{}了", f.name);
        }
        let (was, is) = (before.buffs(&f.id).len(), after.buffs(&f.id).len());
        if is > was {
            println!("第 {day:.2} 天：{}升到 {is} 星", f.name);
        }
    }
}
