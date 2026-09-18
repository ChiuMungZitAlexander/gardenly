//! WebSocket 游戏会话：`GET /ws?token=<登录令牌>&client_version=<主.次.修订>`
//!
//! 连上后服务端先推一条 `hello`（账号、完整状态、服务器时间），之后：
//!
//! ```text
//! → {"id": 17, "op": "water", "plot": 2}
//! ← {"re": 17, "ok": true, "server_now": 1765270000000, "result": null, "state": {…}}
//! ← {"re": 18, "ok": false, "code": "not_enough_water", "msg": "水不够", "server_now": …, "state": {…}}
//! ← {"push": "config_changed", "config_version": 3, "server_now": …, "state": {…}}
//! ← {"push": "plot_ready", "plots": [2, 5], "server_now": …}
//! ← {"push": "order_arrived", "slots": [1], "server_now": …, "state": {…}}
//! ← {"push": "market_sold", "slots": [0], "server_now": …}
//! ```
//!
//! 每个操作都返回完整状态，客户端直接替换。断线重连后先看 `hello` 里的状态，
//! 不要自动重发没收到回复的操作，免得重复扣钱。
//!
//! 花熟了推 `plot_ready`，市场上的一组卖出了推 `market_sold`（存档没变，所以都不带状态），
//! 订单位冷却完补上新订单推 `order_arrived`。
//! 同一件事只推一次；客户端收到状态时已经过了的时间点不再推。
//!
//! 设了 `DEV_TOOLS=true` 时还能发 `{"op": "dev_advance", "ms": 3600000}` 让服务端时间快进，见 [`crate::dev`]，
//! 而且不限频。
//!
//! 服务端关连接之前会先推一条说明（`kicked` 或 `update_required`），再用下面的关闭码关掉：
//! 4400 请求不对、4401 令牌无效、4408 太久没动静、4409 在别处登录或已退出、
//! 4426 客户端要更新、4503 服务器还没准备好。

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::Response;
use engine::{MarketSlot, Millis, OrderSlot, PlayerState, Plot};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::auth::{self, Account, AuthError};
use crate::config_store::StoredConfig;
use crate::dev::{self, DevOp};
use crate::game::{self, Op, Outcome, StateView};
use crate::live::ClientVersion;
use crate::sessions::Kick;

/// 多久发一次 ping
const PING_EVERY: Duration = Duration::from_secs(30);
/// 这么久没收到客户端任何消息（包括 pong）就断开
const IDLE_LIMIT: Duration = Duration::from_secs(90);
/// 客户端关连接时，最多等这么久把回复的关闭帧发完
const CLOSE_GRACE: Duration = Duration::from_secs(1);
/// 每条连接每秒最多几个操作，可以短暂攒到这么多
const OPS_PER_SECOND: f64 = 10.0;

#[derive(Debug, Deserialize)]
pub struct Params {
    token: Option<String>,
    client_version: Option<String>,
}

pub async fn handler(
    ws: WebSocketUpgrade,
    Query(params): Query<Params>,
    State(state): State<AppState>,
) -> Response {
    // 先升级再检查：浏览器读不到升级失败时的 HTTP 内容，升级后才能告诉客户端为什么
    ws.on_upgrade(move |socket| async move {
        if let Err(err) = run(state, params, socket).await {
            tracing::warn!("会话出错断开：{err:#}");
        }
    })
}

async fn run(state: AppState, params: Params, mut socket: WebSocket) -> anyhow::Result<()> {
    let snapshot = state.live.get();
    let Some(version) = params
        .client_version
        .as_deref()
        .and_then(|v| v.parse::<ClientVersion>().ok())
    else {
        let msg = "缺少 client_version，或者格式不对（比如 1.2.0）";
        return close(&mut socket, 4400, kicked("bad_request", msg)).await;
    };
    if version < snapshot.min_client_version {
        return close(
            &mut socket,
            4426,
            update_required(snapshot.min_client_version),
        )
        .await;
    }
    let now = state.clock.now();
    let token = params.token.as_deref().unwrap_or_default();
    let account = match auth::authenticate(&state.db, now, token).await {
        Ok(account) => account,
        Err(AuthError::Unauthorized) => {
            let e = AuthError::Unauthorized;
            return close(&mut socket, 4401, kicked(e.code(), &e.to_string())).await;
        }
        Err(e) => return Err(anyhow::anyhow!("{e}: {e:?}")),
    };
    let Some(config) = snapshot.config.clone() else {
        let push = kicked("not_ready", "服务器还没准备好，请稍后再试");
        return close(&mut socket, 4503, push).await;
    };

    let (conn_id, kicks) = state.sessions.register(account.id);
    let mut session = Session {
        state: &state,
        socket,
        account,
        version,
        config,
        tokens: OPS_PER_SECOND,
        refilled: Instant::now(),
        shown: None,
        told_until: now,
    };
    let result = session.serve(kicks).await;
    state.sessions.unregister(session.account.id, conn_id);
    result
}

struct Session<'a> {
    state: &'a AppState,
    socket: WebSocket,
    account: Account,
    version: ClientVersion,
    config: Arc<StoredConfig>,
    /// 限频：令牌桶里还剩几个
    tokens: f64,
    refilled: Instant,
    /// 最后一次发给客户端的存档
    shown: Option<PlayerState>,
    /// 这个时间点之前熟的花、到的订单、卖出的花艺，客户端都已经知道了
    told_until: Millis,
}

impl Session<'_> {
    async fn serve(
        &mut self,
        mut kicks: tokio::sync::mpsc::UnboundedReceiver<Kick>,
    ) -> anyhow::Result<()> {
        let mut live = self.state.live.subscribe();
        live.mark_unchanged();

        let (now, outcome) = self.act(&Op::Sync).await?;
        let hello = json!({
            "push": "hello",
            "server_now": now,
            "config_version": self.config.version,
            "account": self.account,
            "state": self.view(&outcome, now),
        });
        self.send(hello).await?;

        let mut ping = tokio::time::interval(PING_EVERY);
        ping.tick().await;
        let mut last_heard = Instant::now();
        let state: &AppState = self.state;
        loop {
            let next = self.next_event();
            let timer = async {
                match next {
                    Some(at) => state.clock.sleep_until(at).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                msg = self.socket.recv() => {
                    let Some(Ok(msg)) = msg else { return Ok(()) };
                    last_heard = Instant::now();
                    match msg {
                        Message::Text(text) => self.handle(text.as_str()).await?,
                        Message::Close(_) => {
                            // 再读一次，让回给客户端的关闭帧发出去，客户端那边才算正常关闭
                            let _ = tokio::time::timeout(CLOSE_GRACE, self.socket.recv()).await;
                            return Ok(());
                        }
                        _ => {}
                    }
                }
                Some(why) = kicks.recv() => {
                    return self.close(4409, kicked(why.code(), why.msg())).await;
                }
                changed = live.changed() => {
                    if changed.is_err() {
                        return Ok(());
                    }
                    let snapshot = live.borrow_and_update().clone();
                    if self.version < snapshot.min_client_version {
                        let push = update_required(snapshot.min_client_version);
                        return self.close(4426, push).await;
                    }
                    if let Some(config) = &snapshot.config
                        && config.version != self.config.version
                    {
                        self.config = config.clone();
                        let (now, outcome) = self.act(&Op::Sync).await?;
                        let push = json!({
                            "push": "config_changed",
                            "config_version": config.version,
                            "server_now": now,
                            "state": self.view(&outcome, now),
                        });
                        self.send(push).await?;
                    }
                }
                () = timer => self.on_timer().await?,
                _ = ping.tick() => {
                    if last_heard.elapsed() > IDLE_LIMIT {
                        return self.close(4408, kicked("idle", "太久没有动静，连接断开了")).await;
                    }
                    self.socket.send(Message::Ping(Default::default())).await?;
                }
            }
        }
    }

    /// 处理客户端发来的一条消息
    async fn handle(&mut self, text: &str) -> anyhow::Result<()> {
        let mut request: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        let id = request
            .as_object_mut()
            .and_then(|o| o.remove("id"))
            .unwrap_or(Value::Null);
        if !self.take_token() {
            let reply = json!({ "re": id, "ok": false, "code": "rate_limited", "msg": "操作太快了，请慢一点" });
            return self.send(reply).await;
        }
        if request["op"]
            .as_str()
            .is_some_and(|op| op.starts_with("dev_"))
        {
            return self.handle_dev(id, request).await;
        }
        let op = match serde_json::from_value::<Op>(request) {
            Ok(op) if id.is_u64() => op,
            Ok(_) => return self.bad_request(id, "缺少 id，或者 id 不是非负整数").await,
            Err(e) => return self.bad_request(id, &e.to_string()).await,
        };
        let (now, outcome) = match self.act(&op).await {
            Ok(done) => done,
            Err(err) => return self.internal(id, op.name(), err).await,
        };
        self.reply(id, now, outcome).await
    }

    /// 开发工具的操作；没打开时拒绝
    async fn handle_dev(&mut self, id: Value, request: Value) -> anyhow::Result<()> {
        let op = match serde_json::from_value::<DevOp>(request) {
            Ok(op) if id.is_u64() => op,
            Ok(_) => return self.bad_request(id, "缺少 id，或者 id 不是非负整数").await,
            Err(e) => return self.bad_request(id, &e.to_string()).await,
        };
        let Some(clock) = self.state.dev_clock.clone() else {
            let reply = json!({
                "re": id, "ok": false, "code": "dev_tools_off", "msg": "服务端没有打开开发工具（DEV_TOOLS）",
            });
            return self.send(reply).await;
        };
        let DevOp::DevAdvance { ms } = op;
        if !(1..=dev::MAX_ADVANCE_MS).contains(&ms) {
            let detail = format!("ms 要在 1 到 {} 之间", dev::MAX_ADVANCE_MS);
            return self.bad_request(id, &detail).await;
        }
        let offset = match dev::advance(&self.state.db, &clock, ms).await {
            Ok(offset) => offset,
            Err(err) => return self.internal(id, "dev_advance", err).await,
        };
        let (now, mut outcome) = match self.act(&Op::Sync).await {
            Ok(done) => done,
            Err(err) => return self.internal(id, "dev_advance", err).await,
        };
        tracing::info!(account = self.account.id, ms, offset, "开发工具：时间快进");
        outcome.result = Ok(json!({ "clock_offset_ms": offset }));
        self.reply(id, now, outcome).await
    }

    /// 操作的回复：成功或者被规则拒绝，都带上最新状态
    async fn reply(&mut self, id: Value, now: Millis, outcome: Outcome) -> anyhow::Result<()> {
        let state = self.view(&outcome, now);
        let reply = match outcome.result {
            Ok(result) => json!({
                "re": id, "ok": true, "server_now": now, "result": result, "state": state,
            }),
            Err(e) => json!({
                "re": id, "ok": false, "code": e.code(), "msg": e.to_string(),
                "server_now": now, "state": state,
            }),
        };
        self.send(reply).await
    }

    /// 服务端出错：记日志，告诉客户端稍后再试
    async fn internal(&mut self, id: Value, op: &str, err: anyhow::Error) -> anyhow::Result<()> {
        tracing::error!(account = self.account.id, op, "操作失败：{err:#}");
        let reply =
            json!({ "re": id, "ok": false, "code": "internal", "msg": "服务器出错了，请稍后再试" });
        self.send(reply).await
    }

    async fn act(&mut self, op: &Op) -> anyhow::Result<(Millis, Outcome)> {
        let now = self.state.clock.now();
        let outcome = game::act(
            &self.state.db,
            &self.config.config,
            self.account.id,
            now,
            op,
        )
        .await?;
        Ok((now, outcome))
    }

    /// 要发给客户端的状态；记下客户端看到了什么
    fn view(&mut self, outcome: &Outcome, now: Millis) -> Value {
        let view = StateView::new(&outcome.state, &self.config.config, now);
        let value = serde_json::to_value(view).unwrap_or(Value::Null);
        self.shown = Some(outcome.state.clone());
        self.told_until = self.told_until.max(now);
        value
    }

    /// 下一次要推送的时间：客户端还不知道的、最早熟的花、冷却完的订单位或卖出的一组花艺
    fn next_event(&self) -> Option<Millis> {
        let shown = self.shown.as_ref()?;
        let plots = shown.plots.iter().filter_map(Plot::ready_at);
        let orders = shown.orders.iter().filter_map(cooling_until);
        let market = shown.market.iter().filter_map(MarketSlot::ready_at);
        plots
            .chain(orders)
            .chain(market)
            .filter(|&at| at > self.told_until)
            .min()
    }

    /// 到点了：推熟了的花和卖出的花艺，补订单
    async fn on_timer(&mut self) -> anyhow::Result<()> {
        let now = self.state.clock.now();
        let Some(shown) = &self.shown else {
            return Ok(());
        };
        let due = |at: Millis| at > self.told_until && at <= now;
        let ready: Vec<usize> = (0..shown.plots.len())
            .filter(|&i| shown.plots[i].ready_at().is_some_and(due))
            .collect();
        let sold: Vec<usize> = (0..shown.market.len())
            .filter(|&i| shown.market[i].ready_at().is_some_and(due))
            .collect();
        let orders_due = shown.orders.iter().filter_map(cooling_until).any(due);
        if !ready.is_empty() {
            let push = json!({ "push": "plot_ready", "plots": ready, "server_now": now });
            self.send(push).await?;
        }
        if !sold.is_empty() {
            let push = json!({ "push": "market_sold", "slots": sold, "server_now": now });
            self.send(push).await?;
        }
        if orders_due {
            let (now, outcome) = self.act(&Op::Sync).await?;
            if !outcome.new_orders.is_empty() {
                let push = json!({
                    "push": "order_arrived",
                    "slots": outcome.new_orders,
                    "server_now": now,
                    "state": self.view(&outcome, now),
                });
                self.send(push).await?;
            }
        }
        self.told_until = self.told_until.max(now);
        Ok(())
    }

    /// 限频：每秒补 OPS_PER_SECOND 个令牌，最多攒这么多；没有令牌就拒绝。
    /// 开了开发工具时不限，机器人要一口气玩很多天
    fn take_token(&mut self) -> bool {
        if self.state.dev_clock.is_some() {
            return true;
        }
        let elapsed = self.refilled.elapsed().as_secs_f64();
        self.refilled = Instant::now();
        self.tokens = (self.tokens + elapsed * OPS_PER_SECOND).min(OPS_PER_SECOND);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }

    async fn bad_request(&mut self, id: Value, detail: &str) -> anyhow::Result<()> {
        let reply = json!({
            "re": id, "ok": false, "code": "bad_request", "msg": "看不懂这个请求", "detail": detail,
        });
        self.send(reply).await
    }

    async fn send(&mut self, value: Value) -> anyhow::Result<()> {
        send(&mut self.socket, value).await
    }

    async fn close(&mut self, code: u16, push: Value) -> anyhow::Result<()> {
        close(&mut self.socket, code, push).await
    }
}

/// 订单位冷却到什么时候；有订单的位置为 None
fn cooling_until(slot: &OrderSlot) -> Option<Millis> {
    match slot {
        OrderSlot::Cooling { ready_at } => Some(*ready_at),
        OrderSlot::Open(_) => None,
    }
}

fn kicked(code: &str, msg: &str) -> Value {
    json!({ "push": "kicked", "code": code, "msg": msg })
}

fn update_required(min: ClientVersion) -> Value {
    json!({
        "push": "update_required",
        "code": "update_required",
        "msg": "游戏有新版本，请更新后再进",
        "min_client_version": min.to_string(),
    })
}

async fn send(socket: &mut WebSocket, value: Value) -> anyhow::Result<()> {
    socket.send(Message::Text(value.to_string().into())).await?;
    Ok(())
}

/// 先推一条说明，再用关闭码关掉连接
async fn close(socket: &mut WebSocket, code: u16, push: Value) -> anyhow::Result<()> {
    let reason = push["code"].as_str().unwrap_or_default().to_owned();
    send(socket, push).await?;
    let frame = CloseFrame {
        code,
        reason: reason.into(),
    };
    socket.send(Message::Close(Some(frame))).await?;
    Ok(())
}
