//! 花、花瓶和全局数值在数据库里的读写。只有 garden-admin 写；服务端启动和热更新时读。
//!
//! 导入在一个事务里完成：对比库里现有的配置，写入变化，配置版本加一，
//! 再通过 `NOTIFY config_changed` 告诉在线的服务端重新加载。

use std::collections::BTreeMap;

use anyhow::{Context, Result, anyhow};
use engine::{
    BuffValues, Config, Flower, Grade, LevelCost, Millis, Rules, VASE_OPTIONS, VASE_SLOTS, Vase,
};
use serde::Serialize;
use sqlx::types::Json;
use sqlx::{FromRow, PgConnection, PgPool};
use time::OffsetDateTime;

/// 导入后发通知的频道；内容是新的配置版本
pub const CONFIG_CHANNEL: &str = "config_changed";

/// 库里的整套配置
#[derive(Debug, Clone)]
pub struct StoredConfig {
    /// 每导入一次加一
    pub version: i64,
    pub config: Config,
}

/// 从库里读出整套配置；还没导入过时为 None
pub async fn load(db: &PgPool) -> Result<Option<StoredConfig>> {
    let mut conn = db.acquire().await?;
    load_with(&mut conn).await
}

async fn load_with(conn: &mut PgConnection) -> Result<Option<StoredConfig>> {
    let (version,): (i64,) = sqlx::query_as("SELECT config_version FROM server_meta")
        .fetch_one(&mut *conn)
        .await?;
    let rules: Option<(Json<Rules>,)> = sqlx::query_as("SELECT rules FROM game_rules")
        .fetch_optional(&mut *conn)
        .await?;
    let Some((Json(rules),)) = rules else {
        return Ok(None);
    };

    let levels: Vec<(i32, i64)> =
        sqlx::query_as("SELECT level, xp_to_next FROM level_xp ORDER BY level")
            .fetch_all(&mut *conn)
            .await?;
    let mut level_xp = Vec::with_capacity(levels.len());
    for (i, (level, xp)) in levels.into_iter().enumerate() {
        if usize::try_from(level) != Ok(i + 1) {
            return Err(anyhow!("level_xp: level {} is missing", i + 1));
        }
        level_xp.push(xp);
    }

    let plots: Vec<(i32, i64)> = sqlx::query_as("SELECT plot_no, cost FROM plot_tiers")
        .fetch_all(&mut *conn)
        .await?;
    let plot_costs = plots
        .into_iter()
        .map(|(n, cost)| Ok((usize::try_from(n)?, cost)))
        .collect::<Result<BTreeMap<_, _>>>()?;

    let rows: Vec<FlowerRow> = sqlx::query_as("SELECT * FROM flowers ORDER BY id")
        .fetch_all(&mut *conn)
        .await?;
    let flowers = rows
        .into_iter()
        .map(FlowerRow::into_flower)
        .collect::<Result<Vec<_>>>()?;

    let rows: Vec<VaseRow> = sqlx::query_as("SELECT * FROM vases ORDER BY id")
        .fetch_all(&mut *conn)
        .await?;
    let vases = rows
        .into_iter()
        .map(VaseRow::into_vase)
        .collect::<Result<Vec<_>>>()?;

    let config = Config::new(rules, flowers, vases, level_xp, plot_costs)
        .map_err(|e| anyhow!("the config in the database is not valid: {e}"))?;
    Ok(Some(StoredConfig { version, config }))
}

/// 这次导入和库里相比有什么变化
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ImportPlan {
    /// 新的花
    pub added: Vec<String>,
    /// 改了的花，和改了哪些字段
    pub changed: Vec<FlowerChange>,
    /// 库里有、这次文件里没有的花；不会删除
    pub not_in_files: Vec<String>,
    /// 新的花瓶
    pub vases_added: Vec<String>,
    /// 改了的花瓶，和改了哪些字段
    pub vases_changed: Vec<FlowerChange>,
    /// 库里有、这次文件里没有的花瓶；不会删除
    pub vases_not_in_files: Vec<String>,
    pub rules_changed: bool,
    pub level_xp_changed: bool,
    pub plot_costs_changed: bool,
}

/// 一朵花或一个花瓶改了哪些字段
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FlowerChange {
    pub id: String,
    pub fields: Vec<String>,
}

impl ImportPlan {
    /// 有没有要写进库的东西（只是文件里少了花或花瓶不算）
    pub fn has_changes(&self) -> bool {
        !self.added.is_empty()
            || !self.changed.is_empty()
            || !self.vases_added.is_empty()
            || !self.vases_changed.is_empty()
            || self.rules_changed
            || self.level_xp_changed
            || self.plot_costs_changed
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ImportOptions {
    /// 只对比，不写
    pub dry_run: bool,
    /// 允许改已有的花和花瓶
    pub allow_change: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportResult {
    /// 和库里一样，什么也没写
    NoChanges,
    /// dry run，什么也没写
    DryRun,
    /// 要改已有的花或花瓶，但没有允许，什么也没写
    NeedsAllowChange,
    /// 写进去了，这是新的配置版本
    Imported { version: i64 },
}

#[derive(Debug, Clone)]
pub struct ImportReport {
    pub plan: ImportPlan,
    pub result: ImportResult,
}

/// 把一整套校验过的配置导入数据库
pub async fn import(db: &PgPool, new: &Config, options: ImportOptions) -> Result<ImportReport> {
    let mut tx = db.begin().await?;
    // 锁住版本这一行：同一时间只有一个导入，读到的现有配置也不会被别人改掉
    sqlx::query("SELECT 1 FROM server_meta FOR UPDATE")
        .execute(&mut *tx)
        .await?;
    let current = load_with(&mut tx)
        .await
        .context("reading the current config")?;
    let plan = plan(current.as_ref().map(|c| &c.config), new);

    let result = if !plan.has_changes() {
        ImportResult::NoChanges
    } else if options.dry_run {
        ImportResult::DryRun
    } else if !(plan.changed.is_empty() && plan.vases_changed.is_empty()) && !options.allow_change {
        ImportResult::NeedsAllowChange
    } else {
        write(&mut tx, new, &plan).await?;
        let (version,): (i64,) = sqlx::query_as(
            "UPDATE server_meta SET config_version = config_version + 1 RETURNING config_version",
        )
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query("SELECT pg_notify($1, $2)")
            .bind(CONFIG_CHANNEL)
            .bind(version.to_string())
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Ok(ImportReport {
            plan,
            result: ImportResult::Imported { version },
        });
    };
    tx.rollback().await?;
    Ok(ImportReport { plan, result })
}

fn plan(current: Option<&Config>, new: &Config) -> ImportPlan {
    let mut plan = ImportPlan::default();
    for f in new.flowers() {
        match current.and_then(|c| c.flower(&f.id)) {
            None => plan.added.push(f.id.clone()),
            Some(old) if old != f => plan.changed.push(FlowerChange {
                id: f.id.clone(),
                fields: changed_fields(old, f),
            }),
            Some(_) => {}
        }
    }
    for v in new.vases() {
        match current.and_then(|c| c.vase(&v.id)) {
            None => plan.vases_added.push(v.id.clone()),
            Some(old) if old != v => plan.vases_changed.push(FlowerChange {
                id: v.id.clone(),
                fields: changed_fields(old, v),
            }),
            Some(_) => {}
        }
    }
    if let Some(current) = current {
        plan.not_in_files = current
            .flowers()
            .iter()
            .filter(|f| new.flower(&f.id).is_none())
            .map(|f| f.id.clone())
            .collect();
        plan.vases_not_in_files = current
            .vases()
            .iter()
            .filter(|v| new.vase(&v.id).is_none())
            .map(|v| v.id.clone())
            .collect();
    }
    plan.added.sort();
    plan.changed.sort_by(|a, b| a.id.cmp(&b.id));
    plan.not_in_files.sort();
    plan.vases_added.sort();
    plan.vases_changed.sort_by(|a, b| a.id.cmp(&b.id));
    plan.vases_not_in_files.sort();
    plan.rules_changed = current.is_none_or(|c| c.rules() != new.rules());
    plan.level_xp_changed = current.is_none_or(|c| c.level_xp() != new.level_xp());
    plan.plot_costs_changed = current.is_none_or(|c| c.plot_costs() != new.plot_costs());
    plan
}

/// 两朵花（或两个花瓶）哪些字段不一样（按字段名排序）
fn changed_fields<T: Serialize>(old: &T, new: &T) -> Vec<String> {
    let old = serde_json::to_value(old).expect("config serializes");
    let new = serde_json::to_value(new).expect("config serializes");
    let (Some(old), Some(new)) = (old.as_object(), new.as_object()) else {
        unreachable!("a flower or a vase serializes to an object");
    };
    new.iter()
        .filter(|(k, v)| old.get(*k) != Some(v))
        .map(|(k, _)| k.clone())
        .collect()
}

async fn write(conn: &mut PgConnection, new: &Config, plan: &ImportPlan) -> Result<()> {
    if plan.rules_changed {
        sqlx::query(
            "INSERT INTO game_rules (id, rules) VALUES (TRUE, $1)
             ON CONFLICT (id) DO UPDATE SET rules = EXCLUDED.rules",
        )
        .bind(Json(new.rules()))
        .execute(&mut *conn)
        .await?;
    }

    if plan.level_xp_changed {
        let levels: Vec<i32> = (1..=new.level_xp().len())
            .map(i32::try_from)
            .collect::<Result<_, _>>()?;
        sqlx::query("DELETE FROM level_xp")
            .execute(&mut *conn)
            .await?;
        sqlx::query("INSERT INTO level_xp (level, xp_to_next) SELECT * FROM UNNEST($1::int[], $2::bigint[])")
            .bind(&levels)
            .bind(new.level_xp())
            .execute(&mut *conn)
            .await?;
    }

    if plan.plot_costs_changed {
        let numbers: Vec<i32> = new
            .plot_costs()
            .keys()
            .map(|&n| i32::try_from(n))
            .collect::<Result<_, _>>()?;
        let costs: Vec<i64> = new.plot_costs().values().copied().collect();
        sqlx::query("DELETE FROM plot_tiers")
            .execute(&mut *conn)
            .await?;
        sqlx::query(
            "INSERT INTO plot_tiers (plot_no, cost) SELECT * FROM UNNEST($1::int[], $2::bigint[])",
        )
        .bind(&numbers)
        .bind(&costs)
        .execute(&mut *conn)
        .await?;
    }

    let ids = plan.added.iter().chain(plan.changed.iter().map(|c| &c.id));
    for id in ids {
        let f = new.flower(id).expect("planned from this config");
        upsert_flower(conn, f)
            .await
            .with_context(|| format!("writing flower {id}"))?;
    }
    // 花瓶的槽位指着花，所以写在花后面
    let ids = plan
        .vases_added
        .iter()
        .chain(plan.vases_changed.iter().map(|c| &c.id));
    for id in ids {
        let v = new.vase(id).expect("planned from this config");
        upsert_vase(conn, v)
            .await
            .with_context(|| format!("writing vase {id}"))?;
    }
    Ok(())
}

async fn upsert_vase(conn: &mut PgConnection, v: &Vase) -> Result<()> {
    sqlx::query(
        "INSERT INTO vases (id, name, description, grade, unlock_level, unlock_cost, price_pct,
             slots, asset)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT (id) DO UPDATE SET
             name = EXCLUDED.name, description = EXCLUDED.description, grade = EXCLUDED.grade,
             unlock_level = EXCLUDED.unlock_level, unlock_cost = EXCLUDED.unlock_cost,
             price_pct = EXCLUDED.price_pct, slots = EXCLUDED.slots, asset = EXCLUDED.asset,
             updated_at = now()",
    )
    .bind(&v.id)
    .bind(&v.name)
    .bind(&v.description)
    .bind(v.grade.as_str())
    .bind(int(v.unlock_level, "unlock_level")?)
    .bind(v.unlock_cost)
    .bind(int(v.price_pct, "price_pct")?)
    .bind(Json(&v.slots))
    .bind(&v.asset)
    .execute(conn)
    .await?;
    Ok(())
}

async fn upsert_flower(conn: &mut PgConnection, f: &Flower) -> Result<()> {
    sqlx::query(
        "INSERT INTO flowers (id, name, description, grade, unlock_level, unlock_cost, grow_seconds,
             harvest_qty, harvest_coins, value, xp, essence, asset, available_from,
             available_until, level_costs, reroll_cost, buffs)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)
         ON CONFLICT (id) DO UPDATE SET
             name = EXCLUDED.name, description = EXCLUDED.description, grade = EXCLUDED.grade,
             unlock_level = EXCLUDED.unlock_level, unlock_cost = EXCLUDED.unlock_cost,
             grow_seconds = EXCLUDED.grow_seconds, harvest_qty = EXCLUDED.harvest_qty,
             harvest_coins = EXCLUDED.harvest_coins, value = EXCLUDED.value,
             xp = EXCLUDED.xp, essence = EXCLUDED.essence, asset = EXCLUDED.asset,
             available_from = EXCLUDED.available_from, available_until = EXCLUDED.available_until,
             level_costs = EXCLUDED.level_costs, reroll_cost = EXCLUDED.reroll_cost,
             buffs = EXCLUDED.buffs,
             updated_at = now()",
    )
    .bind(&f.id)
    .bind(&f.name)
    .bind(&f.description)
    .bind(f.grade.as_str())
    .bind(int(f.unlock_level, "unlock_level")?)
    .bind(f.unlock_cost)
    .bind(int(f.grow_seconds, "grow_seconds")?)
    .bind(int(f.harvest_qty, "harvest_qty")?)
    .bind(int(f.harvest_coins, "harvest_coins")?)
    .bind(int(f.value, "value")?)
    .bind(int(f.xp, "xp")?)
    .bind(int(f.essence, "essence")?)
    .bind(&f.asset)
    .bind(to_time(f.available_from)?)
    .bind(f.available_until.map(to_time).transpose()?)
    .bind(Json(&f.level_costs))
    .bind(f.reroll_cost)
    .bind(Json(&f.buffs))
    .execute(conn)
    .await?;
    Ok(())
}

/// 库里 flowers 表的一行
#[derive(FromRow)]
struct FlowerRow {
    id: String,
    name: String,
    description: String,
    grade: String,
    unlock_level: i32,
    unlock_cost: i64,
    grow_seconds: i32,
    harvest_qty: i32,
    harvest_coins: i32,
    value: i32,
    xp: i32,
    essence: i32,
    asset: String,
    available_from: OffsetDateTime,
    available_until: Option<OffsetDateTime>,
    level_costs: Json<Vec<LevelCost>>,
    reroll_cost: i64,
    buffs: Json<BuffValues>,
}

impl FlowerRow {
    fn into_flower(self) -> Result<Flower> {
        let id = self.id;
        let grade: Grade = self
            .grade
            .parse()
            .map_err(|e| anyhow!("flower {id}: {e}"))?;
        Ok(Flower {
            name: self.name,
            description: self.description,
            grade,
            unlock_level: self.unlock_level.into(),
            unlock_cost: self.unlock_cost,
            grow_seconds: self.grow_seconds.into(),
            harvest_qty: self.harvest_qty.into(),
            harvest_coins: self.harvest_coins.into(),
            value: self.value.into(),
            xp: self.xp.into(),
            essence: self.essence.into(),
            asset: self.asset,
            available_from: to_millis(self.available_from),
            available_until: self.available_until.map(to_millis),
            level_costs: self.level_costs.0,
            reroll_cost: self.reroll_cost,
            buffs: self.buffs.0,
            id,
        })
    }
}

/// 库里 vases 表的一行
#[derive(FromRow)]
struct VaseRow {
    id: String,
    name: String,
    description: String,
    grade: String,
    unlock_level: i32,
    unlock_cost: i64,
    price_pct: i32,
    slots: Json<Vec<Vec<String>>>,
    asset: String,
}

impl VaseRow {
    fn into_vase(self) -> Result<Vase> {
        let id = self.id;
        let grade: Grade = self.grade.parse().map_err(|e| anyhow!("vase {id}: {e}"))?;
        let slots: Vec<[String; VASE_OPTIONS]> = self
            .slots
            .0
            .into_iter()
            .map(|slot| slot.try_into())
            .collect::<Result<_, _>>()
            .map_err(|_| {
                anyhow!("vase {id}: each slot must list exactly {VASE_OPTIONS} flowers")
            })?;
        let slots: [[String; VASE_OPTIONS]; VASE_SLOTS] = slots
            .try_into()
            .map_err(|_| anyhow!("vase {id}: slots must list exactly {VASE_SLOTS} slots"))?;
        Ok(Vase {
            name: self.name,
            description: self.description,
            grade,
            unlock_level: self.unlock_level.into(),
            unlock_cost: self.unlock_cost,
            price_pct: self.price_pct.into(),
            slots,
            asset: self.asset,
            id,
        })
    }
}

/// 库里是 INT 的字段
fn int(value: i64, field: &str) -> Result<i32> {
    i32::try_from(value).map_err(|_| anyhow!("{field}: {value} is too large for the database"))
}

pub fn to_time(ms: Millis) -> Result<OffsetDateTime> {
    Ok(OffsetDateTime::from_unix_timestamp_nanos(
        i128::from(ms) * 1_000_000,
    )?)
}

pub fn to_millis(t: OffsetDateTime) -> Millis {
    (t.unix_timestamp_nanos() / 1_000_000) as Millis
}
