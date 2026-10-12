//! 玩家的一次操作：在一个数据库事务里锁住存档、读出来、交给 engine、把变化写回去、记一条流水。
//!
//! 存档不在内存里长期保存，每次操作都从库里读：同一个玩家就算同时有两个连接，
//! 也会因为行锁一个接一个执行，不会互相覆盖。

use engine::{
    ActionError, Arrangement, Config, Millis, NextMarketSlot, NextPlot, PlayerState, Rng,
    VASE_SLOTS,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::config_store::to_time;
use crate::player_store;

/// 客户端能发的操作，JSON 里用 `op` 区分，比如 `{"op": "water", "plot": 2}`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Op {
    /// 什么也不做，拿完整状态（顺便补上冷却完的订单）
    Sync,
    Plant {
        plot: usize,
        flower_id: String,
    },
    /// 铲掉还没成熟的花（没浇水的、正在长的都行）
    Clear {
        plot: usize,
    },
    Water {
        plot: usize,
    },
    Harvest {
        plot: usize,
    },
    UnlockFlower {
        flower_id: String,
    },
    BuyPlot,
    /// 用本花精华和金币给一种花升一级
    LevelUp {
        flower_id: String,
    },
    Reroll {
        flower_id: String,
        slot: usize,
    },
    /// 换上刷出来的 buff（replace 为 true）或者保留原来的
    ResolveReroll {
        replace: bool,
    },
    OrderComplete {
        slot: usize,
    },
    OrderReject {
        slot: usize,
    },
    /// 用花币买一个花瓶
    UnlockVase {
        vase_id: String,
    },
    /// 插花：flowers 是三个槽位各插哪朵花，qty 是插几个
    Arrange {
        vase_id: String,
        flowers: [String; VASE_SLOTS],
        qty: i64,
    },
    /// 把一组一样的花艺上架到第 slot 个市场位
    MarketList {
        slot: usize,
        vase_id: String,
        flowers: [String; VASE_SLOTS],
    },
    /// 收卖出的那一组的金币
    MarketCollect {
        slot: usize,
    },
    /// 下架还没卖出的一组：花艺作废，不给金币
    MarketCancel {
        slot: usize,
    },
    BuyMarketSlot,
}

impl Op {
    pub fn name(&self) -> &'static str {
        match self {
            Op::Sync => "sync",
            Op::Plant { .. } => "plant",
            Op::Clear { .. } => "clear",
            Op::Water { .. } => "water",
            Op::Harvest { .. } => "harvest",
            Op::UnlockFlower { .. } => "unlock_flower",
            Op::BuyPlot => "buy_plot",
            Op::LevelUp { .. } => "level_up",
            Op::Reroll { .. } => "reroll",
            Op::ResolveReroll { .. } => "resolve_reroll",
            Op::OrderComplete { .. } => "order_complete",
            Op::OrderReject { .. } => "order_reject",
            Op::UnlockVase { .. } => "unlock_vase",
            Op::Arrange { .. } => "arrange",
            Op::MarketList { .. } => "market_list",
            Op::MarketCollect { .. } => "market_collect",
            Op::MarketCancel { .. } => "market_cancel",
            Op::BuyMarketSlot => "buy_market_slot",
        }
    }
}

/// 一次操作的结果
#[derive(Debug)]
pub struct Outcome {
    /// 操作之后的存档；操作被拒绝时是操作之前的（订单照样会补）
    pub state: PlayerState,
    /// 成功时是这个操作的额外结果（收获得到什么、花升到几级和得到什么 buff、交单拿到什么、
    /// 上架卖多少、收到多少金币），没有就是 null
    pub result: Result<Value, ActionError>,
    /// 这次补上了新订单的订单位
    pub new_orders: Vec<usize>,
}

/// 执行一次操作。玩家还没有存档时先按开局数值建一个。
pub async fn act(
    db: &PgPool,
    config: &Config,
    account_id: i64,
    now: Millis,
    op: &Op,
) -> anyhow::Result<Outcome> {
    let mut tx = db.begin().await?;
    if !player_store::lock(&mut tx, account_id).await? {
        let fresh = PlayerState::new(config, now);
        player_store::create(&mut tx, account_id, &fresh, now).await?;
        player_store::lock(&mut tx, account_id).await?;
    }
    let before = player_store::load(&mut tx, account_id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("player {account_id} has no save"))?;

    let mut state = before.clone();
    let new_orders = state.refresh_orders(config, now, &mut OsRng);
    let refreshed = state.clone();
    let result = apply(&mut state, config, now, op);
    if result.is_err() {
        state = refreshed;
    }
    player_store::save(&mut tx, account_id, &before, &state, now).await?;

    if *op != Op::Sync {
        let logged = match &result {
            Ok(value) => json!({ "ok": true, "result": value }),
            Err(e) => json!({ "ok": false, "code": e.code() }),
        };
        sqlx::query(
            "INSERT INTO action_log (account_id, at, action, params, result)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(account_id)
        .bind(to_time(now)?)
        .bind(op.name())
        .bind(serde_json::to_value(op)?)
        .bind(logged)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    Ok(Outcome {
        state,
        result,
        new_orders,
    })
}

fn apply(
    state: &mut PlayerState,
    config: &Config,
    now: Millis,
    op: &Op,
) -> Result<Value, ActionError> {
    let rng = &mut OsRng;
    match op {
        Op::Sync => Ok(Value::Null),
        Op::Plant { plot, flower_id } => state.plant(config, *plot, flower_id, now).map(null),
        Op::Clear { plot } => state.clear_plot(*plot, now).map(null),
        Op::Water { plot } => state.water_plot(config, *plot, now).map(null),
        Op::Harvest { plot } => state.harvest(config, *plot, now).map(to_json),
        Op::UnlockFlower { flower_id } => state.unlock_flower(config, flower_id, now).map(null),
        Op::BuyPlot => state.buy_plot(config).map(null),
        Op::LevelUp { flower_id } => state.level_up(config, flower_id, rng).map(to_json),
        Op::Reroll { flower_id, slot } => state.reroll(config, flower_id, *slot, rng).map(to_json),
        Op::ResolveReroll { replace } => state.resolve_reroll(*replace).map(null),
        Op::OrderComplete { slot } => state.complete_order(config, *slot, now).map(to_json),
        Op::OrderReject { slot } => state.reject_order(config, *slot, now).map(null),
        Op::UnlockVase { vase_id } => state.unlock_vase(config, vase_id).map(null),
        Op::Arrange {
            vase_id,
            flowers,
            qty,
        } => state
            .arrange(config, &arrangement(vase_id, flowers), *qty)
            .map(null),
        Op::MarketList {
            slot,
            vase_id,
            flowers,
        } => state
            .market_list(config, *slot, &arrangement(vase_id, flowers), now)
            .map(|price| json!({ "price": price })),
        Op::MarketCollect { slot } => state.market_collect(config, *slot, now).map(to_json),
        Op::MarketCancel { slot } => state.market_cancel(*slot, now).map(null),
        Op::BuyMarketSlot => state.buy_market_slot(config).map(null),
    }
}

fn arrangement(vase_id: &str, flowers: &[String; VASE_SLOTS]) -> Arrangement {
    Arrangement {
        vase_id: vase_id.to_owned(),
        flowers: flowers.clone(),
    }
}

fn null<T>(_: T) -> Value {
    Value::Null
}

fn to_json<T: Serialize>(value: T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// 给客户端看的完整状态：存档本身，加上客户端不方便自己算的几项
#[derive(Debug, Serialize)]
pub struct StateView<'a> {
    #[serde(flatten)]
    pub state: &'a PlayerState,
    /// 现在有多少水（`water` 是上次结算时的水量）
    pub water_now: i64,
    /// 下一滴水什么时候到；水满时为 null
    pub next_water_at: Option<Millis>,
    /// 升到下一级还要攒到多少经验；最高级时为 null
    pub xp_to_next: Option<i64>,
    /// 下一块地的编号和价格；买满时为 null
    pub next_plot: Option<NextPlotView>,
    /// 下一个市场位的编号和价格；买满时为 null
    pub next_market_slot: Option<NextPlotView>,
}

/// 下一个能买的东西：第几个（从 1 数）、要多少金币
#[derive(Debug, Serialize)]
pub struct NextPlotView {
    pub number: usize,
    pub cost: i64,
}

impl<'a> StateView<'a> {
    pub fn new(state: &'a PlayerState, config: &Config, now: Millis) -> Self {
        Self {
            state,
            water_now: state.water_now(config, now),
            next_water_at: state.next_water_at(config, now),
            xp_to_next: config.xp_to_next(state.level),
            next_plot: state
                .next_plot(config)
                .map(|NextPlot { number, cost }| NextPlotView { number, cost }),
            next_market_slot: state
                .next_market_slot(config)
                .map(|NextMarketSlot { number, cost }| NextPlotView { number, cost }),
        }
    }
}

/// 操作系统的随机数，花升级得星、刷新 buff、出订单用
pub struct OsRng;

impl Rng for OsRng {
    fn next_f64(&mut self) -> f64 {
        let x = getrandom::u64().expect("the OS random number generator failed");
        // 取高 53 位，正好是 f64 的精度
        (x >> 11) as f64 / (1u64 << 53) as f64
    }
}
