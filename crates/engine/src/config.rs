//! 配置：每种花和每个花瓶的数值、全局规则、每级经验、每块地的价格。
//! 全部由 garden-admin 导入数据库，服务端启动时读出来，用 [`Config::new`] 校验后再用。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::state::{BuffType, MAX_STARS, TIERS};
use crate::{Arrangement, Millis};

/// 一个花瓶有几个槽位
pub const VASE_SLOTS: usize = 3;
/// 每个槽位能插几种花
pub const VASE_OPTIONS: usize = 3;

/// 花的等级，从低到高。特等留给以后付费购买的花。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grade {
    /// 丁
    Ding,
    /// 丙
    Bing,
    /// 乙
    Yi,
    /// 甲
    Jia,
    /// 特等
    Te,
}

impl Grade {
    pub const ALL: [Grade; 5] = [Grade::Ding, Grade::Bing, Grade::Yi, Grade::Jia, Grade::Te];

    /// 和数据库、yaml 里写的一样
    pub fn as_str(self) -> &'static str {
        match self {
            Grade::Ding => "ding",
            Grade::Bing => "bing",
            Grade::Yi => "yi",
            Grade::Jia => "jia",
            Grade::Te => "te",
        }
    }
}

impl std::str::FromStr for Grade {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Grade::ALL
            .into_iter()
            .find(|g| g.as_str() == s)
            .ok_or_else(|| format!("unknown grade {s:?}"))
    }
}

/// 花升一级要多少本花精华和金币
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelCost {
    pub essence: i64,
    pub coins: i64,
}

/// 1 到 5 级 buff 的数值
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuffValues {
    /// 每次收获多掉几个本花精华
    pub essence: [i64; TIERS],
    /// 每次收获多拿几个金币
    pub coins: [i64; TIERS],
    /// 成熟时间缩短百分之几
    pub grow: [i64; TIERS],
}

impl BuffValues {
    pub fn of(&self, kind: BuffType) -> &[i64; TIERS] {
        match kind {
            BuffType::Essence => &self.essence,
            BuffType::Coins => &self.coins,
            BuffType::Grow => &self.grow,
        }
    }
}

/// 一种花
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flower {
    pub id: String,
    pub name: String,
    pub description: String,
    pub grade: Grade,
    /// 几级才能种（或才能用花币解锁）
    pub unlock_level: i64,
    /// 到了等级之后还要花多少花币解锁；0 表示到等级就能种
    pub unlock_cost: i64,
    /// 浇水后多久成熟（秒，没算时间 buff）
    pub grow_seconds: i64,
    /// 每次收获几朵，进仓库（没算升级多收的）
    pub harvest_qty: i64,
    /// 每次收获给的少量金币（没算金币 buff）
    pub harvest_coins: i64,
    /// 每朵值多少金币；花艺的单价按三朵花的价值算
    pub value: i64,
    /// 每次收获给的经验
    pub xp: i64,
    /// 每次收获掉几个本花精华（没算精华 buff）
    pub essence: i64,
    /// 图片路径，客户端从 CDN 加载
    pub asset: String,
    /// 什么时候上线
    pub available_from: Millis,
    /// 什么时候下架；不填就一直在
    pub available_until: Option<Millis>,
    /// 这种花从 1 级升到 2 级、2 级升到 3 级……各要多少；
    /// 项数要正好是 rules.flower_max_level - 1
    pub level_costs: Vec<LevelCost>,
    /// 刷新一个 buff 要多少金币
    pub reroll_cost: i64,
    pub buffs: BuffValues,
}

impl Flower {
    /// 在 now 这一刻已上线、还没下架
    pub fn is_available(&self, now: Millis) -> bool {
        self.available_from <= now && self.available_until.is_none_or(|until| now < until)
    }

    /// 这朵花自身的问题，每条是「字段: 说明」
    fn problems(&self) -> Vec<String> {
        let mut p = Problems::default();
        p.check(is_id(&self.id), "id", "must be lower_snake_case");
        p.check(!self.name.is_empty(), "name", "must not be empty");
        p.check(self.unlock_level >= 1, "unlock_level", "must be at least 1");
        p.check(self.unlock_cost >= 0, "unlock_cost", "must not be negative");
        p.check(self.grow_seconds > 0, "grow_seconds", "must be positive");
        p.check(self.harvest_qty > 0, "harvest_qty", "must be positive");
        p.check(
            self.harvest_coins >= 0,
            "harvest_coins",
            "must not be negative",
        );
        p.check(self.value > 0, "value", "must be positive");
        p.check(self.xp >= 0, "xp", "must not be negative");
        p.check(self.essence > 0, "essence", "must be positive");
        p.check(!self.asset.is_empty(), "asset", "must not be empty");
        if let Some(until) = self.available_until {
            p.check(
                until > self.available_from,
                "available_until",
                "must be after available_from",
            );
        }
        for (i, cost) in self.level_costs.iter().enumerate() {
            p.check(
                cost.essence > 0 && cost.coins >= 0,
                &format!("level_costs.{i}"),
                "essence must be positive and coins must not be negative",
            );
        }
        p.check(self.reroll_cost > 0, "reroll_cost", "must be positive");

        let b = &self.buffs;
        p.check(
            b.essence.iter().all(|&v| v > 0),
            "buffs.essence",
            "must be positive",
        );
        p.check(
            b.coins.iter().all(|&v| v > 0),
            "buffs.coins",
            "must be positive",
        );
        p.check(
            b.grow.iter().all(|&v| (1..=99).contains(&v)),
            "buffs.grow",
            "must be between 1 and 99",
        );
        for (name, tiers) in [
            ("buffs.essence", &b.essence),
            ("buffs.coins", &b.coins),
            ("buffs.grow", &b.grow),
        ] {
            p.check(
                tiers.windows(2).all(|w| w[0] <= w[1]),
                name,
                "must not go down from one level to the next",
            );
        }
        // 三个星位都是 5 级时间 buff 时，成熟时间最多缩短 90%
        p.check(
            MAX_STARS as i64 * b.grow[TIERS - 1] <= 90,
            "buffs.grow",
            "three level-5 grow buffs must add up to at most 90",
        );
        p.0
    }
}

/// 一个花瓶：三个槽位，每个槽位只能插固定的三种花。解锁后不限次数使用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vase {
    pub id: String,
    pub name: String,
    pub description: String,
    pub grade: Grade,
    /// 几级才能拿到（或才能用花币买）
    pub unlock_level: i64,
    /// 到了等级之后还要花多少花币买；0 表示到等级就送
    pub unlock_cost: i64,
    /// 花瓶系数（百分比）：花艺单价 = 三朵花的价值之和 × 这个百分比
    pub price_pct: i64,
    /// 三个槽位各能插哪三种花（花的 id）。每个槽位的第一种必须拿到花瓶就能种，
    /// 这样花瓶一到手就能用
    pub slots: [[String; VASE_OPTIONS]; VASE_SLOTS],
    /// 图片路径，客户端从 CDN 加载
    pub asset: String,
}

impl Vase {
    /// 这种花能插在第几个槽位（从 0 数）；不是这个花瓶的花为 None
    pub fn slot_of(&self, flower_id: &str) -> Option<usize> {
        self.slots
            .iter()
            .position(|slot| slot.iter().any(|id| id == flower_id))
    }

    /// 这个花瓶自身的问题，每条是「字段: 说明」；和花有关的在 [`Config::new`] 里查
    fn problems(&self) -> Vec<String> {
        let mut p = Problems::default();
        p.check(is_id(&self.id), "id", "must be lower_snake_case");
        p.check(!self.name.is_empty(), "name", "must not be empty");
        p.check(self.unlock_level >= 1, "unlock_level", "must be at least 1");
        p.check(self.unlock_cost >= 0, "unlock_cost", "must not be negative");
        p.check(self.price_pct > 0, "price_pct", "must be positive");
        p.check(!self.asset.is_empty(), "asset", "must not be empty");
        let mut seen = HashSet::new();
        for id in self.slots.iter().flatten() {
            if !seen.insert(id.as_str()) {
                p.check(false, "slots", &format!("{id} appears more than once"));
            }
        }
        p.0
    }
}

fn is_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// 全局数值，数据库 game_rules 表里的一行 JSON
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    /// 新玩家的金币
    pub start_coins: i64,
    /// 新玩家的花币
    pub start_flower_coins: i64,
    /// 开局送几块地
    pub start_plots: usize,
    /// 最多几块地
    pub max_plots: usize,
    /// 水最多存多少滴；新玩家是满的
    pub water_max: i64,
    /// 每隔几秒恢复 1 滴水
    pub water_regen_seconds: i64,
    /// 浇一块地耗几滴水
    pub water_per_plot: i64,
    /// 玩家几级开放给花升级和刷新 buff
    pub flower_upgrade_level: i64,
    /// 花最高几级（新得到的花是 1 级）
    pub flower_max_level: i64,
    /// 花升到这几级时各得一颗星：开一个 buff 位，随机一个 buff
    pub flower_star_levels: [i64; MAX_STARS],
    /// 花升到这几级时，每次收获各多收 1 朵
    pub flower_bonus_levels: Vec<i64>,
    /// buff 1 到 5 级的出现权重
    pub tier_weights: [u32; TIERS],
    /// 交单或拒绝后，这个订单位冷却几秒再来新订单
    pub order_cooldown_seconds: i64,
    /// 一张订单要 1、2……种花艺的权重，有几项就最多要几种
    pub order_kind_weights: Vec<u32>,
    /// 每种花艺要几个，在这个范围里随机
    pub order_qty_min: i64,
    pub order_qty_max: i64,
    /// 订单给的金币 = 订单里花艺的总价 × 这个百分比，向上取整
    pub order_coins_pct: i64,
    /// 订单给的花币 = 订单里花艺的总价 × 这个百分比，向上取整
    pub order_flower_coins_pct: i64,
    /// 订单给的经验 = 订单里花艺的总价 × 这个百分比，向上取整
    pub order_xp_pct: i64,
    /// 百分之几的订单会要一朵还没解锁的花（等级已到、能用花币解锁的），推动玩家去解锁
    pub order_locked_pct: i64,
    /// 市场上一组是几个一样的花艺
    pub market_group_size: i64,
    /// 一组上架后多少秒卖出
    pub market_sale_seconds: i64,
    /// 开局送几个市场位
    pub market_start_slots: usize,
    /// 之后每个市场位要多少金币，按顺序；有几项就还能买几个
    pub market_slot_costs: Vec<i64>,
    /// 市场卖出一组给的经验 = 售价 × 这个百分比，向上取整
    pub market_xp_pct: i64,
}

impl Rules {
    fn problems(&self) -> Vec<String> {
        let mut p = Problems::default();
        p.check(self.start_coins >= 0, "start_coins", "must not be negative");
        p.check(
            self.start_flower_coins >= 0,
            "start_flower_coins",
            "must not be negative",
        );
        p.check(self.start_plots >= 1, "start_plots", "must be at least 1");
        p.check(
            self.max_plots >= self.start_plots,
            "max_plots",
            "must not be less than start_plots",
        );
        p.check(self.water_max >= 1, "water_max", "must be at least 1");
        p.check(
            self.water_regen_seconds >= 1,
            "water_regen_seconds",
            "must be at least 1",
        );
        p.check(
            (1..=self.water_max).contains(&self.water_per_plot),
            "water_per_plot",
            "must be between 1 and water_max",
        );
        p.check(
            self.flower_upgrade_level >= 1,
            "flower_upgrade_level",
            "must be at least 1",
        );
        p.check(
            self.flower_max_level >= 1,
            "flower_max_level",
            "must be at least 1",
        );
        for (levels, field) in [
            (&self.flower_star_levels[..], "flower_star_levels"),
            (&self.flower_bonus_levels[..], "flower_bonus_levels"),
        ] {
            p.check(
                levels
                    .iter()
                    .all(|l| (2..=self.flower_max_level).contains(l)),
                field,
                "must be between 2 and flower_max_level",
            );
            p.check(
                levels.windows(2).all(|w| w[0] < w[1]),
                field,
                "must go up from one to the next",
            );
        }
        p.check(
            self.tier_weights.iter().any(|&w| w > 0),
            "tier_weights",
            "must not all be 0",
        );
        p.check(
            self.order_cooldown_seconds >= 0,
            "order_cooldown_seconds",
            "must not be negative",
        );
        p.check(
            self.order_kind_weights.iter().any(|&w| w > 0),
            "order_kind_weights",
            "must not all be 0",
        );
        p.check(
            self.order_qty_min >= 1,
            "order_qty_min",
            "must be at least 1",
        );
        p.check(
            self.order_qty_max >= self.order_qty_min,
            "order_qty_max",
            "must not be less than order_qty_min",
        );
        for (value, field) in [
            (self.order_coins_pct, "order_coins_pct"),
            (self.order_flower_coins_pct, "order_flower_coins_pct"),
            (self.order_xp_pct, "order_xp_pct"),
            (self.market_xp_pct, "market_xp_pct"),
        ] {
            p.check(value >= 0, field, "must not be negative");
        }
        p.check(
            (0..=100).contains(&self.order_locked_pct),
            "order_locked_pct",
            "must be between 0 and 100",
        );
        p.check(
            self.market_group_size >= 1,
            "market_group_size",
            "must be at least 1",
        );
        p.check(
            self.market_sale_seconds >= 0,
            "market_sale_seconds",
            "must not be negative",
        );
        p.check(
            self.market_start_slots >= 1,
            "market_start_slots",
            "must be at least 1",
        );
        p.check(
            self.market_slot_costs.iter().all(|&c| c >= 0),
            "market_slot_costs",
            "must not be negative",
        );
        p.0
    }
}

/// 校验过的整套配置
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Config {
    rules: Rules,
    /// 按解锁等级、成熟时间、id 排好
    flowers: Vec<Flower>,
    /// 按解锁等级、花币、id 排好
    vases: Vec<Vase>,
    /// 第 i 项是从 i+1 级升到 i+2 级要多少经验；表的最后一级就是最高级
    level_xp: Vec<i64>,
    /// 第几块地（从 1 数）要多少金币；开局送的地没有价格
    plot_costs: BTreeMap<usize, i64>,
    #[serde(skip)]
    index: HashMap<String, usize>,
    #[serde(skip)]
    vase_index: HashMap<String, usize>,
}

impl Config {
    /// 校验全部配置；有任何问题就把所有问题一起返回
    pub fn new(
        rules: Rules,
        flowers: Vec<Flower>,
        vases: Vec<Vase>,
        level_xp: Vec<i64>,
        plot_costs: BTreeMap<usize, i64>,
    ) -> Result<Self, ConfigError> {
        let mut problems = Vec::new();

        problems.extend(rules.problems().into_iter().map(|p| format!("rules: {p}")));

        if flowers.is_empty() {
            problems.push("flowers: there must be at least one flower".to_owned());
        }
        let mut seen = HashSet::new();
        for f in &flowers {
            if !seen.insert(f.id.as_str()) {
                problems.push(format!("flower {}: id: appears more than once", f.id));
            }
            problems.extend(
                f.problems()
                    .into_iter()
                    .map(|p| format!("flower {}: {p}", f.id)),
            );
            let steps = usize::try_from(rules.flower_max_level - 1).unwrap_or(0);
            if f.level_costs.len() != steps {
                problems.push(format!(
                    "flower {}: level_costs: must list exactly {steps} level-ups (up to level {})",
                    f.id, rules.flower_max_level
                ));
            }
        }

        if vases.is_empty() {
            problems.push("vases: there must be at least one vase".to_owned());
        } else if !vases
            .iter()
            .any(|v| v.unlock_level == 1 && v.unlock_cost == 0)
        {
            problems.push(
                "vases: one vase must be free at level 1, or new players cannot make anything"
                    .to_owned(),
            );
        }
        let by_id: HashMap<&str, &Flower> = flowers.iter().map(|f| (f.id.as_str(), f)).collect();
        let mut seen_vases = HashSet::new();
        for v in &vases {
            if !seen_vases.insert(v.id.as_str()) {
                problems.push(format!("vase {}: id: appears more than once", v.id));
            }
            problems.extend(
                v.problems()
                    .into_iter()
                    .map(|p| format!("vase {}: {p}", v.id)),
            );
            for (i, slot) in v.slots.iter().enumerate() {
                for id in slot {
                    if !by_id.contains_key(id.as_str()) {
                        problems.push(format!("vase {}: slots.{i}: there is no flower {id}", v.id));
                    }
                }
                if let Some(first) = by_id.get(slot[0].as_str())
                    && (first.unlock_cost > 0 || first.unlock_level > v.unlock_level)
                {
                    problems.push(format!(
                        "vase {}: slots.{i}: the first flower {} must need no flower coins and no higher level than the vase",
                        v.id, first.id
                    ));
                }
            }
        }
        if level_xp.is_empty() {
            problems.push("level_xp: there must be at least one level".to_owned());
        }
        for (i, &xp) in level_xp.iter().enumerate() {
            if xp <= 0 {
                problems.push(format!("level_xp: level {}: must be positive", i + 1));
            }
        }

        let buyable = rules.start_plots + 1..=rules.max_plots;
        for n in buyable.clone() {
            if !plot_costs.contains_key(&n) {
                problems.push(format!("plot_costs: plot {n}: missing price"));
            }
        }
        for (&n, &cost) in &plot_costs {
            if !buyable.contains(&n) {
                problems.push(format!(
                    "plot_costs: plot {n}: only plots {} to {} are bought",
                    buyable.start(),
                    buyable.end()
                ));
            } else if cost < 0 {
                problems.push(format!("plot_costs: plot {n}: must not be negative"));
            }
        }

        if !problems.is_empty() {
            return Err(ConfigError { problems });
        }

        let mut flowers = flowers;
        flowers.sort_by(|a, b| {
            (a.unlock_level, a.grow_seconds, &a.id).cmp(&(b.unlock_level, b.grow_seconds, &b.id))
        });
        let index = flowers
            .iter()
            .enumerate()
            .map(|(i, f)| (f.id.clone(), i))
            .collect();
        let mut vases = vases;
        vases.sort_by(|a, b| {
            (a.unlock_level, a.unlock_cost, &a.id).cmp(&(b.unlock_level, b.unlock_cost, &b.id))
        });
        let vase_index = vases
            .iter()
            .enumerate()
            .map(|(i, v)| (v.id.clone(), i))
            .collect();
        Ok(Config {
            rules,
            flowers,
            vases,
            level_xp,
            plot_costs,
            index,
            vase_index,
        })
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    pub fn flower(&self, id: &str) -> Option<&Flower> {
        self.index.get(id).map(|&i| &self.flowers[i])
    }

    /// 全部花，按解锁等级、成熟时间、id 排好
    pub fn flowers(&self) -> &[Flower] {
        &self.flowers
    }

    /// 在 now 这一刻已上线、还没下架的花，顺序同 [`Config::flowers`]
    pub fn available_flowers(&self, now: Millis) -> impl Iterator<Item = &Flower> {
        self.flowers.iter().filter(move |f| f.is_available(now))
    }

    pub fn vase(&self, id: &str) -> Option<&Vase> {
        self.vase_index.get(id).map(|&i| &self.vases[i])
    }

    /// 全部花瓶，按解锁等级、花币、id 排好
    pub fn vases(&self) -> &[Vase] {
        &self.vases
    }

    /// 能插这种花的花瓶
    pub fn vases_with<'a>(&'a self, flower_id: &'a str) -> impl Iterator<Item = &'a Vase> {
        self.vases
            .iter()
            .filter(move |v| v.slot_of(flower_id).is_some())
    }

    /// 一个花艺值多少金币：三朵花的价值之和 × 花瓶系数，四舍五入。
    /// 花瓶或花不在配置里、花不属于对应的槽位时为 None
    pub fn arrangement_price(&self, a: &Arrangement) -> Option<i64> {
        let vase = self.vase(&a.vase_id)?;
        let mut sum = 0;
        for (slot, id) in vase.slots.iter().zip(&a.flowers) {
            if !slot.contains(id) {
                return None;
            }
            sum += self.flower(id)?.value;
        }
        Some((sum * vase.price_pct + 50) / 100)
    }

    /// 市场上一组的售价
    pub fn group_price(&self, a: &Arrangement) -> Option<i64> {
        Some(self.arrangement_price(a)? * self.rules.market_group_size)
    }

    /// 最多能有几个市场位
    pub fn market_max_slots(&self) -> usize {
        self.rules.market_start_slots + self.rules.market_slot_costs.len()
    }

    /// 第 n 个市场位（从 1 数）的价格；开局送的或超过上限的为 None
    pub fn market_slot_cost(&self, slot_number: usize) -> Option<i64> {
        let i = slot_number.checked_sub(self.rules.market_start_slots + 1)?;
        self.rules.market_slot_costs.get(i).copied()
    }

    /// 从 level 级升到下一级要多少经验；已经是最高级时为 None
    pub fn xp_to_next(&self, level: i64) -> Option<i64> {
        let i = usize::try_from(level.checked_sub(1)?).ok()?;
        self.level_xp.get(i).copied()
    }

    /// 第 n 块地（从 1 数）的价格；开局送的或超过上限的地为 None
    pub fn plot_cost(&self, plot_number: usize) -> Option<i64> {
        self.plot_costs.get(&plot_number).copied()
    }

    /// 第 i 项是从 i+1 级升到 i+2 级要多少经验
    pub fn level_xp(&self) -> &[i64] {
        &self.level_xp
    }

    /// 要买的每块地（从 1 数）的价格
    pub fn plot_costs(&self) -> &BTreeMap<usize, i64> {
        &self.plot_costs
    }
}

/// 配置有问题；problems 里每条是「哪里: 什么问题」
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub problems: Vec<String>,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "config has {} problem(s):", self.problems.len())?;
        for p in &self.problems {
            writeln!(f, "  - {p}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ConfigError {}

#[derive(Default)]
struct Problems(Vec<String>);

impl Problems {
    fn check(&mut self, ok: bool, field: &str, message: &str) {
        if !ok {
            self.0.push(format!("{field}: {message}"));
        }
    }
}
