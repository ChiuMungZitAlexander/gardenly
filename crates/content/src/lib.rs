//! 读 `content/` 里的 yaml：每朵花一个 `flowers/<id>.yaml`，每个花瓶一个 `vases/<id>.yaml`，
//! 全局数值、每级经验和地价在 `rules.yaml`。
//!
//! 全部校验通过才得到 [`engine::Config`]；有问题就把所有问题带上文件名一起报出来，
//! 一次改完，不用改一个跑一次。

use std::collections::BTreeMap;
use std::path::Path;
use std::{fmt, fs};

use engine::{
    BuffValues, Config, Flower, Grade, LevelCost, Millis, Rules, VASE_OPTIONS, VASE_SLOTS, Vase,
};
use serde::Deserialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// 一个 yaml 文件
#[derive(Debug, Clone)]
pub struct SourceFile {
    /// 相对 content 目录的路径，如 `flowers/daisy_white.yaml`、`vases/clay.yaml`、`rules.yaml`；
    /// 花和花瓶的 id 要和文件名对上
    pub name: String,
    pub text: String,
}

impl SourceFile {
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        SourceFile {
            name: name.into(),
            text: text.into(),
        }
    }
}

/// 内容有问题；problems 里每条是「文件: 字段: 说明」
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentError {
    pub problems: Vec<String>,
}

impl fmt::Display for ContentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "content has {} problem(s):", self.problems.len())?;
        for p in &self.problems {
            writeln!(f, "  - {p}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ContentError {}

/// 读一个 content 目录：`flowers/*.yaml`、`vases/*.yaml` 和 `rules.yaml`
pub fn load_dir(dir: &Path) -> Result<Config, ContentError> {
    let mut problems = Vec::new();
    let flowers = read_yaml_dir(dir, "flowers", &mut problems);
    let vases = read_yaml_dir(dir, "vases", &mut problems);
    let rules = match fs::read_to_string(dir.join("rules.yaml")) {
        Ok(text) => Some(SourceFile::new("rules.yaml", text)),
        Err(e) => {
            problems.push(format!("rules.yaml: {e}"));
            None
        }
    };

    match rules {
        Some(rules) if problems.is_empty() => parse(&flowers, &vases, &rules),
        // 读不到的文件先报出来，读到的花和花瓶照样检查，一次把问题都列全
        _ => {
            problems.extend(parse_each(&flowers, parse_flower).1);
            problems.extend(parse_each(&vases, parse_vase).1);
            Err(ContentError { problems })
        }
    }
}

/// 读 `dir/sub/*.yaml`；读不到的记进 problems
fn read_yaml_dir(dir: &Path, sub: &str, problems: &mut Vec<String>) -> Vec<SourceFile> {
    let mut files = Vec::new();
    let sub_dir = dir.join(sub);
    let entries = match fs::read_dir(&sub_dir) {
        Ok(entries) => entries,
        Err(e) => {
            problems.push(format!("{}: {e}", sub_dir.display()));
            return files;
        }
    };
    for entry in entries {
        let path = match entry {
            Ok(entry) => entry.path(),
            Err(e) => {
                problems.push(format!("{}: {e}", sub_dir.display()));
                continue;
            }
        };
        if path.extension().is_none_or(|ext| ext != "yaml") {
            continue;
        }
        let name = format!("{sub}/{}", path.file_name().unwrap().to_string_lossy());
        match fs::read_to_string(&path) {
            Ok(text) => files.push(SourceFile::new(name, text)),
            Err(e) => problems.push(format!("{name}: {e}")),
        }
    }
    files
}

/// 校验并组装整套配置
pub fn parse(
    flower_files: &[SourceFile],
    vase_files: &[SourceFile],
    rules_file: &SourceFile,
) -> Result<Config, ContentError> {
    let (flowers, mut problems) = parse_each(flower_files, parse_flower);
    let (vases, vase_problems) = parse_each(vase_files, parse_vase);
    problems.extend(vase_problems);

    let rules = match serde_saphyr::from_str::<RulesFile>(&rules_file.text) {
        Ok(rules) => Some(rules),
        Err(e) => {
            problems.push(format!("{}: {}", rules_file.name, one_line(&e)));
            None
        }
    };

    if !problems.is_empty() {
        return Err(ContentError { problems });
    }
    let rules = rules.expect("parsed above");
    let config = Config::new(
        rules.rules,
        flowers,
        vases,
        rules.level_xp,
        rules.plot_costs,
    )
    .map_err(|e| ContentError {
        problems: e
            .problems
            .iter()
            .map(|p| locate(p, &rules_file.name))
            .collect(),
    })?;

    // 服务端容得下没有花瓶收的花（库里留下的旧花），但文件里出现这种花多半是忘了写进花瓶
    let problems: Vec<String> = config
        .flowers()
        .iter()
        .filter(|f| config.vases_with(&f.id).next().is_none())
        .map(|f| {
            format!(
                "flowers/{}.yaml: is not in any vase, so it could not be used",
                f.id
            )
        })
        .collect();
    if problems.is_empty() {
        Ok(config)
    } else {
        Err(ContentError { problems })
    }
}

/// 按文件名顺序读每个文件；返回读成功的和所有问题
fn parse_each<T>(
    files: &[SourceFile],
    parse_one: fn(&SourceFile) -> Result<T, Vec<String>>,
) -> (Vec<T>, Vec<String>) {
    let mut files: Vec<_> = files.iter().collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    let mut parsed = Vec::new();
    let mut problems = Vec::new();
    for file in files {
        match parse_one(file) {
            Ok(one) => parsed.push(one),
            Err(mut p) => problems.append(&mut p),
        }
    }
    (parsed, problems)
}

/// 一朵花的 yaml。和 [`engine::Flower`] 的区别：时间是带时区的文本，
/// unlock_cost 可以不写（就是 0），升级的花费按段写（见 [`UpgradeStage`]）。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FlowerFile {
    id: String,
    name: String,
    description: String,
    grade: Grade,
    unlock_level: i64,
    #[serde(default)]
    unlock_cost: i64,
    grow_seconds: i64,
    harvest_qty: i64,
    harvest_coins: i64,
    value: i64,
    xp: i64,
    asset: String,
    available_from: String,
    #[serde(default)]
    available_until: Option<String>,
    essence: i64,
    upgrades: Vec<UpgradeStage>,
    reroll_cost: i64,
    buffs: BuffValues,
}

/// 升级花费的一段：从上一段的 to_level（第一段从 1 级）升到这一段的 to_level，
/// 一共要这么多本花精华和金币，段里每一级平摊。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpgradeStage {
    to_level: i64,
    essence: i64,
    coins: i64,
}

/// 把按段写的花费摊成每一级的花费；每一段的总数不变，除不尽的零头落在后面几级
fn level_costs(name: &str, stages: &[UpgradeStage], problems: &mut Vec<String>) -> Vec<LevelCost> {
    let mut costs = Vec::new();
    let mut level = 1;
    for (i, stage) in stages.iter().enumerate() {
        let steps = stage.to_level - level;
        if steps < 1 {
            problems.push(format!(
                "{name}: upgrades.{i}: to_level: must be above {level}, where the stage before ends"
            ));
            continue;
        }
        if stage.essence < steps {
            problems.push(format!(
                "{name}: upgrades.{i}: essence: must be at least 1 for each of the {steps} levels"
            ));
        }
        if stage.coins < 0 {
            problems.push(format!("{name}: upgrades.{i}: coins: must not be negative"));
        }
        for k in 1..=steps {
            let share = |total: i64| total * k / steps - total * (k - 1) / steps;
            costs.push(LevelCost {
                essence: share(stage.essence),
                coins: share(stage.coins),
            });
        }
        level = stage.to_level;
    }
    costs
}

/// 一个花瓶的 yaml。和 [`engine::Vase`] 的区别：unlock_cost 可以不写（就是 0），
/// 槽位和每个槽位里花的个数在这里检查以便报得清楚。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VaseFile {
    id: String,
    name: String,
    description: String,
    grade: Grade,
    unlock_level: i64,
    #[serde(default)]
    unlock_cost: i64,
    price_pct: i64,
    asset: String,
    slots: Vec<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RulesFile {
    rules: Rules,
    level_xp: Vec<i64>,
    plot_costs: BTreeMap<usize, i64>,
}

/// id 要和文件名（去掉 .yaml）一样
fn check_id(name: &str, id: &str, problems: &mut Vec<String>) {
    let expected = Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if id != expected {
        problems.push(format!(
            "{name}: id: {id:?} must match the file name {expected:?}"
        ));
    }
}

fn parse_vase(file: &SourceFile) -> Result<Vase, Vec<String>> {
    let name = &file.name;
    let raw: VaseFile = serde_saphyr::from_str(&file.text)
        .map_err(|e| vec![format!("{name}: {}", one_line(&e))])?;

    let mut problems = Vec::new();
    check_id(name, &raw.id, &mut problems);
    if raw.slots.len() != VASE_SLOTS {
        problems.push(format!(
            "{name}: slots: must list exactly {VASE_SLOTS} slots"
        ));
    }
    let mut slots = Vec::new();
    for (i, slot) in raw.slots.into_iter().enumerate() {
        match <[String; VASE_OPTIONS]>::try_from(slot) {
            Ok(slot) => slots.push(slot),
            Err(_) => problems.push(format!(
                "{name}: slots.{i}: must list exactly {VASE_OPTIONS} flowers"
            )),
        }
    }
    match <[[String; VASE_OPTIONS]; VASE_SLOTS]>::try_from(slots) {
        Ok(slots) if problems.is_empty() => Ok(Vase {
            id: raw.id,
            name: raw.name,
            description: raw.description,
            grade: raw.grade,
            unlock_level: raw.unlock_level,
            unlock_cost: raw.unlock_cost,
            price_pct: raw.price_pct,
            slots,
            asset: raw.asset,
        }),
        _ => Err(problems),
    }
}

fn parse_flower(file: &SourceFile) -> Result<Flower, Vec<String>> {
    let name = &file.name;
    let raw: FlowerFile = serde_saphyr::from_str(&file.text)
        .map_err(|e| vec![format!("{name}: {}", one_line(&e))])?;

    let mut problems = Vec::new();
    check_id(name, &raw.id, &mut problems);
    let available_from = parse_time(&raw.available_from)
        .map_err(|e| problems.push(format!("{name}: available_from: {e}")))
        .ok();
    let available_until = match &raw.available_until {
        None => Some(None),
        Some(text) => parse_time(text)
            .map(Some)
            .map_err(|e| problems.push(format!("{name}: available_until: {e}")))
            .ok(),
    };
    let level_costs = level_costs(name, &raw.upgrades, &mut problems);

    match (available_from, available_until) {
        (Some(available_from), Some(available_until)) if problems.is_empty() => Ok(Flower {
            id: raw.id,
            name: raw.name,
            description: raw.description,
            grade: raw.grade,
            unlock_level: raw.unlock_level,
            unlock_cost: raw.unlock_cost,
            grow_seconds: raw.grow_seconds,
            harvest_qty: raw.harvest_qty,
            harvest_coins: raw.harvest_coins,
            value: raw.value,
            xp: raw.xp,
            essence: raw.essence,
            asset: raw.asset,
            available_from,
            available_until,
            level_costs,
            reroll_cost: raw.reroll_cost,
            buffs: raw.buffs,
        }),
        _ => Err(problems),
    }
}

/// 带时区的时间，如 `2026-12-01T00:00:00+08:00`。不带时区的不收，
/// 免得服务器和本地时区不同导致上新时间错位。
fn parse_time(text: &str) -> Result<Millis, String> {
    let t = OffsetDateTime::parse(text, &Rfc3339).map_err(|_| {
        format!("{text:?} must be a time with a timezone, like 2026-12-01T00:00:00+08:00")
    })?;
    Ok((t.unix_timestamp_nanos() / 1_000_000) as Millis)
}

/// engine 的问题前面换成文件名：`flower daisy: x` → `flowers/daisy.yaml: x`，
/// `vase clay: x` → `vases/clay.yaml: x`，全局数值、经验表、地价 → `rules.yaml: ...`
fn locate(problem: &str, rules_file: &str) -> String {
    for (prefix, dir) in [("flower ", "flowers"), ("vase ", "vases")] {
        if let Some(rest) = problem.strip_prefix(prefix)
            && let Some((id, detail)) = rest.split_once(": ")
        {
            return format!("{dir}/{id}.yaml: {detail}");
        }
    }
    if let Some(rest) = problem.strip_prefix("vases: ") {
        return format!("vases/: {rest}");
    }
    if let Some(rest) = problem.strip_prefix("rules: ") {
        return format!("{rules_file}: rules.{rest}");
    }
    if let Some(rest) = problem.strip_prefix("flowers: ") {
        return format!("flowers/: {rest}");
    }
    format!("{rules_file}: {problem}")
}

/// yaml 库的报错可能有好几行，只留第一行，去掉开头的 `error: `
fn one_line(e: &impl fmt::Display) -> String {
    let text = e.to_string();
    let line = text.lines().next().unwrap_or_default();
    line.strip_prefix("error: ").unwrap_or(line).to_owned()
}
