//! 玩家存档在数据库里的读写。存档分几张表放（见 `migrations/0001_init.sql`），
//! 读出来就是 engine 的 [`PlayerState`]。
//!
//! 写的时候只写有变化的行：[`save`] 拿操作前后的两份状态对比，
//! 一次普通操作通常只改一两行。调用方负责事务和加锁（见 [`lock`]）。

use std::collections::BTreeMap;

use anyhow::{Context, Result, anyhow, bail};
use engine::{
    Buff, BuffType, Millis, ORDER_SLOTS, Order, OrderItem, OrderSlot, PendingReroll, PlayerFlower,
    PlayerState, Plot, Reward, Water,
};
use sqlx::PgConnection;
use sqlx::types::Json;
use time::OffsetDateTime;

use crate::config_store::{to_millis, to_time};

/// 锁住这个玩家的存档，直到事务结束；同一个玩家的操作因此一个接一个执行。
/// 还没有存档时返回 false。
pub async fn lock(conn: &mut PgConnection, account_id: i64) -> Result<bool> {
    let row: Option<i32> =
        sqlx::query_scalar("SELECT 1 FROM players WHERE account_id = $1 FOR UPDATE")
            .bind(account_id)
            .fetch_optional(conn)
            .await?;
    Ok(row.is_some())
}

/// 建新存档。已经有存档时什么也不做，返回 false（两个连接同时建也没关系）。
pub async fn create(
    conn: &mut PgConnection,
    account_id: i64,
    state: &PlayerState,
    now: Millis,
) -> Result<bool> {
    let inserted = sqlx::query(
        "INSERT INTO players (account_id, coins, flower_coins, water, water_at, level, xp,
                              created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8)
         ON CONFLICT (account_id) DO NOTHING",
    )
    .bind(account_id)
    .bind(state.coins)
    .bind(state.flower_coins)
    .bind(int(state.water.amount, "water")?)
    .bind(to_time(state.water.at)?)
    .bind(int(state.level, "level")?)
    .bind(state.xp)
    .bind(to_time(now)?)
    .execute(&mut *conn)
    .await?
    .rows_affected()
        == 1;
    if inserted {
        write_rows(conn, account_id, None, state).await?;
    }
    Ok(inserted)
}

/// 读整个存档；还没有存档时为 None
pub async fn load(conn: &mut PgConnection, account_id: i64) -> Result<Option<PlayerState>> {
    let row: Option<(i64, i64, i32, OffsetDateTime, i32, i64)> = sqlx::query_as(
        "SELECT coins, flower_coins, water, water_at, level, xp FROM players WHERE account_id = $1",
    )
    .bind(account_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((coins, flower_coins, water, water_at, level, xp)) = row else {
        return Ok(None);
    };

    let plot_rows: Vec<PlotRow> = sqlx::query_as(
        "SELECT idx, stage, flower_id, planted_at, watered_at, grow_ms
         FROM plots WHERE account_id = $1 ORDER BY idx",
    )
    .bind(account_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut plots = Vec::with_capacity(plot_rows.len());
    for (i, row) in plot_rows.into_iter().enumerate() {
        if usize::try_from(row.idx) != Ok(i) {
            bail!("player {account_id}: plot {i} is missing");
        }
        plots.push(row.into_plot().with_context(|| format!("plot {i}"))?);
    }

    let flower_rows: Vec<(String, bool, i32, i64, i64)> = sqlx::query_as(
        "SELECT flower_id, unlocked, harvested, essence, stock
         FROM player_flowers WHERE account_id = $1",
    )
    .bind(account_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut flowers: BTreeMap<String, PlayerFlower> = flower_rows
        .into_iter()
        .map(|(id, unlocked, harvested, essence, stock)| {
            let pf = PlayerFlower {
                unlocked,
                harvested: harvested.into(),
                essence,
                stock,
                buffs: Vec::new(),
            };
            (id, pf)
        })
        .collect();
    let buff_rows: Vec<(String, i16, String, i16)> = sqlx::query_as(
        "SELECT flower_id, slot, buff_type, tier
         FROM player_buffs WHERE account_id = $1 ORDER BY flower_id, slot",
    )
    .bind(account_id)
    .fetch_all(&mut *conn)
    .await?;
    for (flower_id, slot, kind, tier) in buff_rows {
        let pf = flowers
            .get_mut(&flower_id)
            .ok_or_else(|| anyhow!("buff for {flower_id} without a player_flowers row"))?;
        if usize::try_from(slot) != Ok(pf.buffs.len()) {
            bail!("{flower_id}: star {} is missing", pf.buffs.len());
        }
        pf.buffs.push(buff(&kind, tier)?);
    }

    let pending: Option<(String, i16, String, i16)> = sqlx::query_as(
        "SELECT flower_id, slot, buff_type, tier FROM pending_rerolls WHERE account_id = $1",
    )
    .bind(account_id)
    .fetch_optional(&mut *conn)
    .await?;
    let pending_reroll = pending
        .map(|(flower_id, slot, kind, tier)| -> Result<_> {
            Ok(PendingReroll {
                flower_id,
                slot: usize::try_from(slot)?,
                buff: buff(&kind, tier)?,
            })
        })
        .transpose()?;

    let order_rows: Vec<OrderRow> = sqlx::query_as(
        "SELECT slot, items, reward_coins, reward_flower_coins, reward_xp, created_at, ready_at
         FROM orders WHERE account_id = $1 ORDER BY slot",
    )
    .bind(account_id)
    .fetch_all(&mut *conn)
    .await?;
    if order_rows.len() != ORDER_SLOTS {
        bail!(
            "player {account_id}: expected {ORDER_SLOTS} order slots, found {}",
            order_rows.len()
        );
    }
    let mut orders = Vec::with_capacity(ORDER_SLOTS);
    for (i, row) in order_rows.into_iter().enumerate() {
        if usize::try_from(row.slot) != Ok(i) {
            bail!("player {account_id}: order slot {i} is missing");
        }
        orders.push(row.into_slot().with_context(|| format!("order slot {i}"))?);
    }
    let orders = orders
        .try_into()
        .map_err(|_| anyhow!("wrong number of order slots"))?;

    Ok(Some(PlayerState {
        coins,
        flower_coins,
        water: Water {
            amount: water.into(),
            at: to_millis(water_at),
        },
        level: level.into(),
        xp,
        plots,
        flowers,
        pending_reroll,
        orders,
    }))
}

/// 把 `before` 到 `after` 的变化写进库里。`before` 必须是库里现在的样子。
pub async fn save(
    conn: &mut PgConnection,
    account_id: i64,
    before: &PlayerState,
    after: &PlayerState,
    now: Millis,
) -> Result<()> {
    if before == after {
        return Ok(());
    }
    let basics = |s: &PlayerState| (s.coins, s.flower_coins, s.water, s.level, s.xp);
    if basics(before) != basics(after) {
        sqlx::query(
            "UPDATE players
             SET coins = $2, flower_coins = $3, water = $4, water_at = $5, level = $6, xp = $7,
                 updated_at = $8
             WHERE account_id = $1",
        )
        .bind(account_id)
        .bind(after.coins)
        .bind(after.flower_coins)
        .bind(int(after.water.amount, "water")?)
        .bind(to_time(after.water.at)?)
        .bind(int(after.level, "level")?)
        .bind(after.xp)
        .bind(to_time(now)?)
        .execute(&mut *conn)
        .await?;
    }
    write_rows(conn, account_id, Some(before), after).await
}

/// 写地块、花、星位、待选刷新和订单里有变化的行；`before` 为 None 时全部写
async fn write_rows(
    conn: &mut PgConnection,
    account_id: i64,
    before: Option<&PlayerState>,
    after: &PlayerState,
) -> Result<()> {
    if before.is_some_and(|b| b.plots.len() > after.plots.len()) {
        bail!("plots can only be added");
    }
    for (idx, plot) in after.plots.iter().enumerate() {
        if before.and_then(|b| b.plots.get(idx)) != Some(plot) {
            write_plot(conn, account_id, idx, plot).await?;
        }
    }

    let no_buffs = Vec::new();
    for (flower_id, pf) in &after.flowers {
        let old = before.and_then(|b| b.flowers.get(flower_id));
        if old == Some(pf) {
            continue;
        }
        sqlx::query(
            "INSERT INTO player_flowers (account_id, flower_id, unlocked, harvested, essence, stock)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (account_id, flower_id) DO UPDATE
             SET unlocked = EXCLUDED.unlocked, harvested = EXCLUDED.harvested,
                 essence = EXCLUDED.essence, stock = EXCLUDED.stock",
        )
        .bind(account_id)
        .bind(flower_id)
        .bind(pf.unlocked)
        .bind(int(pf.harvested, "harvested")?)
        .bind(pf.essence)
        .bind(pf.stock)
        .execute(&mut *conn)
        .await?;

        // 星位逐个改，不先删再插：待选刷新外键指着星位，删了会把它一起删掉
        let old_buffs = old.map_or(&no_buffs, |o| &o.buffs);
        for (slot, b) in pf.buffs.iter().enumerate() {
            if old_buffs.get(slot) == Some(b) {
                continue;
            }
            sqlx::query(
                "INSERT INTO player_buffs (account_id, flower_id, slot, buff_type, tier)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (account_id, flower_id, slot) DO UPDATE
                 SET buff_type = EXCLUDED.buff_type, tier = EXCLUDED.tier",
            )
            .bind(account_id)
            .bind(flower_id)
            .bind(small(slot)?)
            .bind(b.kind.as_str())
            .bind(i16::from(b.tier))
            .execute(&mut *conn)
            .await?;
        }
        if old_buffs.len() > pf.buffs.len() {
            sqlx::query(
                "DELETE FROM player_buffs WHERE account_id = $1 AND flower_id = $2 AND slot >= $3",
            )
            .bind(account_id)
            .bind(flower_id)
            .bind(small(pf.buffs.len())?)
            .execute(&mut *conn)
            .await?;
        }
    }

    let old_pending = before.and_then(|b| b.pending_reroll.as_ref());
    if old_pending != after.pending_reroll.as_ref() {
        match &after.pending_reroll {
            None => {
                sqlx::query("DELETE FROM pending_rerolls WHERE account_id = $1")
                    .bind(account_id)
                    .execute(&mut *conn)
                    .await?;
            }
            Some(p) => {
                sqlx::query(
                    "INSERT INTO pending_rerolls (account_id, flower_id, slot, buff_type, tier)
                     VALUES ($1, $2, $3, $4, $5)
                     ON CONFLICT (account_id) DO UPDATE
                     SET flower_id = EXCLUDED.flower_id, slot = EXCLUDED.slot,
                         buff_type = EXCLUDED.buff_type, tier = EXCLUDED.tier",
                )
                .bind(account_id)
                .bind(&p.flower_id)
                .bind(small(p.slot)?)
                .bind(p.buff.kind.as_str())
                .bind(i16::from(p.buff.tier))
                .execute(&mut *conn)
                .await?;
            }
        }
    }

    for (slot, order) in after.orders.iter().enumerate() {
        if before.map(|b| &b.orders[slot]) != Some(order) {
            write_order(conn, account_id, slot, order).await?;
        }
    }
    Ok(())
}

async fn write_plot(
    conn: &mut PgConnection,
    account_id: i64,
    idx: usize,
    plot: &Plot,
) -> Result<()> {
    let (stage, flower_id, planted_at, watered_at, grow_ms) = match plot {
        Plot::Empty => ("empty", None, None, None, None),
        Plot::Planted {
            flower_id,
            planted_at,
        } => ("planted", Some(flower_id), Some(*planted_at), None, None),
        Plot::Growing {
            flower_id,
            planted_at,
            watered_at,
            grow_ms,
        } => (
            "growing",
            Some(flower_id),
            Some(*planted_at),
            Some(*watered_at),
            Some(int(*grow_ms, "grow_ms")?),
        ),
    };
    sqlx::query(
        "INSERT INTO plots (account_id, idx, stage, flower_id, planted_at, watered_at, grow_ms)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (account_id, idx) DO UPDATE
         SET stage = EXCLUDED.stage, flower_id = EXCLUDED.flower_id,
             planted_at = EXCLUDED.planted_at, watered_at = EXCLUDED.watered_at,
             grow_ms = EXCLUDED.grow_ms",
    )
    .bind(account_id)
    .bind(small(idx)?)
    .bind(stage)
    .bind(flower_id)
    .bind(planted_at.map(to_time).transpose()?)
    .bind(watered_at.map(to_time).transpose()?)
    .bind(grow_ms)
    .execute(conn)
    .await?;
    Ok(())
}

async fn write_order(
    conn: &mut PgConnection,
    account_id: i64,
    slot: usize,
    order: &OrderSlot,
) -> Result<()> {
    let query = sqlx::query(
        "INSERT INTO orders (account_id, slot, items, reward_coins, reward_flower_coins,
                             reward_xp, created_at, ready_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (account_id, slot) DO UPDATE
         SET items = EXCLUDED.items, reward_coins = EXCLUDED.reward_coins,
             reward_flower_coins = EXCLUDED.reward_flower_coins, reward_xp = EXCLUDED.reward_xp,
             created_at = EXCLUDED.created_at, ready_at = EXCLUDED.ready_at",
    )
    .bind(account_id)
    .bind(small(slot)?);
    let query = match order {
        OrderSlot::Open(o) => query
            .bind(Some(Json(&o.items)))
            .bind(Some(o.reward.coins))
            .bind(Some(o.reward.flower_coins))
            .bind(Some(o.reward.xp))
            .bind(Some(to_time(o.created_at)?))
            .bind(None::<OffsetDateTime>),
        OrderSlot::Cooling { ready_at } => query
            .bind(None::<Json<&Vec<OrderItem>>>)
            .bind(None::<i64>)
            .bind(None::<i64>)
            .bind(None::<i64>)
            .bind(None::<OffsetDateTime>)
            .bind(Some(to_time(*ready_at)?)),
    };
    query.execute(conn).await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct PlotRow {
    idx: i16,
    stage: String,
    flower_id: Option<String>,
    planted_at: Option<OffsetDateTime>,
    watered_at: Option<OffsetDateTime>,
    grow_ms: Option<i32>,
}

impl PlotRow {
    fn into_plot(self) -> Result<Plot> {
        let need = |what: &str| anyhow!("{} plot without {what}", self.stage);
        Ok(match self.stage.as_str() {
            "empty" => Plot::Empty,
            "planted" => Plot::Planted {
                flower_id: self.flower_id.clone().ok_or_else(|| need("flower_id"))?,
                planted_at: to_millis(self.planted_at.ok_or_else(|| need("planted_at"))?),
            },
            "growing" => Plot::Growing {
                flower_id: self.flower_id.clone().ok_or_else(|| need("flower_id"))?,
                planted_at: to_millis(self.planted_at.ok_or_else(|| need("planted_at"))?),
                watered_at: to_millis(self.watered_at.ok_or_else(|| need("watered_at"))?),
                grow_ms: self.grow_ms.ok_or_else(|| need("grow_ms"))?.into(),
            },
            other => bail!("unknown plot stage {other:?}"),
        })
    }
}

#[derive(sqlx::FromRow)]
struct OrderRow {
    slot: i16,
    items: Option<Json<Vec<OrderItem>>>,
    reward_coins: Option<i64>,
    reward_flower_coins: Option<i64>,
    reward_xp: Option<i64>,
    created_at: Option<OffsetDateTime>,
    ready_at: Option<OffsetDateTime>,
}

impl OrderRow {
    fn into_slot(self) -> Result<OrderSlot> {
        if let Some(ready_at) = self.ready_at {
            return Ok(OrderSlot::Cooling {
                ready_at: to_millis(ready_at),
            });
        }
        let missing = || anyhow!("open order with a missing field");
        Ok(OrderSlot::Open(Order {
            items: self.items.ok_or_else(missing)?.0,
            reward: Reward {
                coins: self.reward_coins.ok_or_else(missing)?,
                flower_coins: self.reward_flower_coins.ok_or_else(missing)?,
                xp: self.reward_xp.ok_or_else(missing)?,
            },
            created_at: to_millis(self.created_at.ok_or_else(missing)?),
        }))
    }
}

fn buff(kind: &str, tier: i16) -> Result<Buff> {
    let kind = match kind {
        "essence" => BuffType::Essence,
        "coins" => BuffType::Coins,
        "grow" => BuffType::Grow,
        other => bail!("unknown buff type {other:?}"),
    };
    Ok(Buff {
        kind,
        tier: u8::try_from(tier)?,
    })
}

fn int(value: i64, field: &str) -> Result<i32> {
    i32::try_from(value).map_err(|_| anyhow!("{field}: {value} is too large for the database"))
}

fn small(value: usize) -> Result<i16> {
    Ok(i16::try_from(value)?)
}
