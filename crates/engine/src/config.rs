//! 配置：每种花的数值、全局规则、每级经验、每块地的价格。
//! 全部由 garden-admin 导入数据库，服务端启动时读出来，用 [`Config::new`] 校验后再用。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::Millis;
use crate::state::{BuffType, MAX_STARS, TIERS};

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

/// 升到某一星要多少本花精华和金币
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StarCost {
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
    /// 每次收获几朵，进仓库
    pub harvest_qty: i64,
    /// 每次收获给的少量金币（没算金币 buff）
    pub harvest_coins: i64,
    /// 订单里每朵值多少金币
    pub order_price: i64,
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
    /// 升到 1、2、3 星各要多少
    pub stars: [StarCost; MAX_STARS],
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
        let id_ok = self.id.starts_with(|c: char| c.is_ascii_lowercase())
            && self
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        p.check(id_ok, "id", "must be lower_snake_case");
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
        p.check(self.order_price > 0, "order_price", "must be positive");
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
        for (i, star) in self.stars.iter().enumerate() {
            p.check(
                star.essence > 0 && star.coins > 0,
                &format!("stars.{i}"),
                "essence and coins must be positive",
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
    /// 几级开放升星
    pub star_level: i64,
    /// buff 1 到 5 级的出现权重
    pub tier_weights: [u32; TIERS],
    /// 交单或拒绝后，这个订单位冷却几秒再来新订单
    pub order_cooldown_seconds: i64,
    /// 一张订单要 1、2、3 种花的权重
    pub order_kind_weights: [u32; 3],
    /// 每种花要几次收获的量，在这个范围里随机（实际朵数再乘这种花的 harvest_qty）
    pub order_harvests_min: i64,
    pub order_harvests_max: i64,
    /// 订单给的花币 = 订单金币 × 这个百分比，向上取整
    pub order_flower_coins_pct: i64,
    /// 订单给的经验 = 订单金币 × 这个百分比，向上取整
    pub order_xp_pct: i64,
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
        p.check(self.star_level >= 1, "star_level", "must be at least 1");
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
            self.order_harvests_min >= 1,
            "order_harvests_min",
            "must be at least 1",
        );
        p.check(
            self.order_harvests_max >= self.order_harvests_min,
            "order_harvests_max",
            "must not be less than order_harvests_min",
        );
        p.check(
            self.order_flower_coins_pct >= 0,
            "order_flower_coins_pct",
            "must not be negative",
        );
        p.check(
            self.order_xp_pct >= 0,
            "order_xp_pct",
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
    /// 第 i 项是从 i+1 级升到 i+2 级要多少经验；表的最后一级就是最高级
    level_xp: Vec<i64>,
    /// 第几块地（从 1 数）要多少金币；开局送的地没有价格
    plot_costs: BTreeMap<usize, i64>,
    #[serde(skip)]
    index: HashMap<String, usize>,
}

impl Config {
    /// 校验全部配置；有任何问题就把所有问题一起返回
    pub fn new(
        rules: Rules,
        flowers: Vec<Flower>,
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
        Ok(Config {
            rules,
            flowers,
            level_xp,
            plot_costs,
            index,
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
