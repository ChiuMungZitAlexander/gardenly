//! 读 `content/` 里的 yaml：每朵花一个 `flowers/<id>.yaml`，全局数值、每级经验和地价在 `rules.yaml`。
//!
//! 全部校验通过才得到 [`engine::Config`]；有问题就把所有问题带上文件名一起报出来，
//! 一次改完，不用改一个跑一次。

use std::collections::BTreeMap;
use std::path::Path;
use std::{fmt, fs};

use engine::{BuffValues, Config, Flower, Grade, MAX_STARS, Millis, Rules, StarCost};
use serde::Deserialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// 一个 yaml 文件
#[derive(Debug, Clone)]
pub struct SourceFile {
    /// 相对 content 目录的路径，如 `flowers/daisy.yaml`、`rules.yaml`；花的 id 要和文件名对上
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

/// 读一个 content 目录：`flowers/*.yaml` 和 `rules.yaml`
pub fn load_dir(dir: &Path) -> Result<Config, ContentError> {
    let mut problems = Vec::new();

    let mut flowers = Vec::new();
    let flower_dir = dir.join("flowers");
    match fs::read_dir(&flower_dir) {
        Err(e) => problems.push(format!("{}: {e}", flower_dir.display())),
        Ok(entries) => {
            for entry in entries {
                let path = match entry {
                    Ok(entry) => entry.path(),
                    Err(e) => {
                        problems.push(format!("{}: {e}", flower_dir.display()));
                        continue;
                    }
                };
                if path.extension().is_none_or(|ext| ext != "yaml") {
                    continue;
                }
                let name = format!("flowers/{}", path.file_name().unwrap().to_string_lossy());
                match fs::read_to_string(&path) {
                    Ok(text) => flowers.push(SourceFile::new(name, text)),
                    Err(e) => problems.push(format!("{name}: {e}")),
                }
            }
        }
    }

    let rules = match fs::read_to_string(dir.join("rules.yaml")) {
        Ok(text) => Some(SourceFile::new("rules.yaml", text)),
        Err(e) => {
            problems.push(format!("rules.yaml: {e}"));
            None
        }
    };

    match rules {
        Some(rules) if problems.is_empty() => parse(&flowers, &rules),
        // 读不到的文件先报出来，读到的花照样检查，一次把问题都列全
        _ => {
            problems.extend(parse_flowers(&flowers).1);
            Err(ContentError { problems })
        }
    }
}

/// 校验并组装整套配置
pub fn parse(flower_files: &[SourceFile], rules_file: &SourceFile) -> Result<Config, ContentError> {
    let (flowers, mut problems) = parse_flowers(flower_files);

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
    Config::new(rules.rules, flowers, rules.level_xp, rules.plot_costs).map_err(|e| ContentError {
        problems: e
            .problems
            .iter()
            .map(|p| locate(p, &rules_file.name))
            .collect(),
    })
}

/// 按文件名顺序读每朵花；返回读成功的花和所有问题
fn parse_flowers(files: &[SourceFile]) -> (Vec<Flower>, Vec<String>) {
    let mut files: Vec<_> = files.iter().collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    let mut flowers = Vec::new();
    let mut problems = Vec::new();
    for file in files {
        match parse_flower(file) {
            Ok(flower) => flowers.push(flower),
            Err(mut p) => problems.append(&mut p),
        }
    }
    (flowers, problems)
}

/// 一朵花的 yaml。和 [`engine::Flower`] 的区别：时间是带时区的文本，
/// unlock_cost 可以不写（就是 0），stars 的个数在这里检查以便报得清楚。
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
    order_price: i64,
    xp: i64,
    asset: String,
    available_from: String,
    #[serde(default)]
    available_until: Option<String>,
    essence: i64,
    stars: Vec<StarCost>,
    reroll_cost: i64,
    buffs: BuffValues,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RulesFile {
    rules: Rules,
    level_xp: Vec<i64>,
    plot_costs: BTreeMap<usize, i64>,
}

fn parse_flower(file: &SourceFile) -> Result<Flower, Vec<String>> {
    let name = &file.name;
    let raw: FlowerFile = serde_saphyr::from_str(&file.text)
        .map_err(|e| vec![format!("{name}: {}", one_line(&e))])?;

    let mut problems = Vec::new();
    let expected_id = Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if raw.id != expected_id {
        problems.push(format!(
            "{name}: id: {:?} must match the file name {expected_id:?}",
            raw.id
        ));
    }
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
    let stars: Option<[StarCost; MAX_STARS]> = raw.stars.try_into().ok();
    if stars.is_none() {
        problems.push(format!(
            "{name}: stars: must list exactly {MAX_STARS} stars"
        ));
    }

    match (available_from, available_until, stars) {
        (Some(available_from), Some(available_until), Some(stars)) if problems.is_empty() => {
            Ok(Flower {
                id: raw.id,
                name: raw.name,
                description: raw.description,
                grade: raw.grade,
                unlock_level: raw.unlock_level,
                unlock_cost: raw.unlock_cost,
                grow_seconds: raw.grow_seconds,
                harvest_qty: raw.harvest_qty,
                harvest_coins: raw.harvest_coins,
                order_price: raw.order_price,
                xp: raw.xp,
                essence: raw.essence,
                asset: raw.asset,
                available_from,
                available_until,
                stars,
                reroll_cost: raw.reroll_cost,
                buffs: raw.buffs,
            })
        }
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
/// 全局数值、经验表、地价 → `rules.yaml: ...`
fn locate(problem: &str, rules_file: &str) -> String {
    if let Some(rest) = problem.strip_prefix("flower ")
        && let Some((id, detail)) = rest.split_once(": ")
    {
        return format!("flowers/{id}.yaml: {detail}");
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
