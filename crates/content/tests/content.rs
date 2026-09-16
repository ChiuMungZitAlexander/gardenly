use std::fs;
use std::path::{Path, PathBuf};

use content::{ContentError, SourceFile, load_dir, parse};
use engine::Grade;

fn content_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

/// 一朵完全合法的花，测试里按需改字段
const ROSE: &str = "\
id: rose
name: 玫瑰
description: test
grade: yi
unlock_level: 3
unlock_cost: 50
grow_seconds: 120
harvest_qty: 2
harvest_coins: 6
order_price: 30
xp: 5
asset: flowers/rose.png
available_from: 2026-12-01T00:00:00+08:00
essence: 1
stars:
  - { essence: 2, coins: 5 }
  - { essence: 4, coins: 10 }
  - { essence: 8, coins: 20 }
reroll_cost: 3
buffs:
  essence: [1, 2, 3, 4, 5]
  coins: [1, 2, 3, 4, 5]
  grow: [10, 15, 20, 25, 30]
";

fn rules() -> SourceFile {
    SourceFile::new(
        "rules.yaml",
        fs::read_to_string(content_dir().join("rules.yaml")).unwrap(),
    )
}

fn rose(edit: impl FnOnce(String) -> String) -> SourceFile {
    SourceFile::new("flowers/rose.yaml", edit(ROSE.to_owned()))
}

fn problems(flowers: &[SourceFile], rules: &SourceFile) -> Vec<String> {
    match parse(flowers, rules) {
        Ok(_) => panic!("expected the content to be rejected"),
        Err(ContentError { problems }) => problems,
    }
}

fn flower_problems(edit: impl FnOnce(String) -> String) -> Vec<String> {
    problems(&[rose(edit)], &rules())
}

mod the_real_content {
    use super::*;

    #[test]
    fn loads_every_flower_and_the_rules() {
        let c = load_dir(&content_dir()).unwrap_or_else(|e| panic!("{e}"));
        let files = fs::read_dir(content_dir().join("flowers"))
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .path()
                    .extension()
                    .is_some_and(|x| x == "yaml")
            })
            .count();
        assert_eq!(c.flowers().len(), files);
        assert_eq!(
            c.plot_costs().len(),
            c.rules().max_plots - c.rules().start_plots
        );
    }

    #[test]
    fn reads_fields_with_their_types() {
        let c = load_dir(&content_dir()).unwrap();
        let daisy = c.flower("daisy").unwrap();
        assert_eq!(daisy.name, "雏菊");
        assert_eq!(daisy.grade, Grade::Ding);
        // 2026-12-01 00:00 北京时间
        assert_eq!(daisy.available_from, 1_796_054_400_000);
        assert_eq!(daisy.available_until, None);
    }
}

mod flowers {
    use super::*;

    #[test]
    fn accepts_a_valid_file() {
        let c = parse(&[rose(|s| s)], &rules()).unwrap();
        let rose = c.flower("rose").unwrap();
        assert_eq!(rose.harvest_qty, 2);
        assert_eq!(rose.buffs.grow[4], 30);
    }

    #[test]
    fn unlock_cost_defaults_to_0() {
        let c = parse(&[rose(|s| s.replace("unlock_cost: 50\n", ""))], &rules()).unwrap();
        assert_eq!(c.flower("rose").unwrap().unlock_cost, 0);
    }

    #[test]
    fn reads_available_until() {
        let c = parse(
            &[rose(|s| s + "available_until: 2026-12-10T00:00:00+08:00\n")],
            &rules(),
        )
        .unwrap();
        assert_eq!(
            c.flower("rose").unwrap().available_until,
            Some(1_796_832_000_000)
        );
    }

    #[test]
    fn reports_the_file_and_line_of_a_bad_value() {
        assert_eq!(
            flower_problems(|s| s.replace("grade: yi", "grade: mythic")),
            [
                "flowers/rose.yaml: line 4 column 8: unknown variant `mythic`, \
                 expected one of `ding`, `bing`, `yi`, `jia`, `te`"
            ]
        );
    }

    #[test]
    fn rejects_unknown_fields_so_typos_do_not_pass_silently() {
        let p = flower_problems(|s| s.replace("grow_seconds:", "grow_second:"));
        assert_eq!(p.len(), 1);
        assert!(p[0].contains("unknown field `grow_second`"), "{p:?}");
    }

    #[test]
    fn reports_a_missing_field() {
        let p = flower_problems(|s| s.replace("order_price: 30\n", ""));
        assert_eq!(p.len(), 1);
        assert!(p[0].ends_with("missing field `order_price`"), "{p:?}");
    }

    #[test]
    fn reports_malformed_yaml_with_the_file_name() {
        let p = problems(
            &[SourceFile::new("flowers/rose.yaml", "id: [unclosed")],
            &rules(),
        );
        assert_eq!(p.len(), 1);
        assert!(p[0].starts_with("flowers/rose.yaml: "), "{p:?}");
    }

    #[test]
    fn rejects_a_time_without_a_timezone() {
        assert_eq!(
            flower_problems(|s| s.replace("+08:00", "")),
            [
                "flowers/rose.yaml: available_from: \"2026-12-01T00:00:00\" \
                 must be a time with a timezone, like 2026-12-01T00:00:00+08:00"
            ]
        );
    }

    #[test]
    fn rejects_an_id_that_does_not_match_the_file_name() {
        let p = problems(&[SourceFile::new("flowers/tulip.yaml", ROSE)], &rules());
        assert_eq!(
            p,
            ["flowers/tulip.yaml: id: \"rose\" must match the file name \"tulip\""]
        );
    }

    #[test]
    fn rejects_stars_that_are_not_exactly_3() {
        assert_eq!(
            flower_problems(|s| s.replace("  - { essence: 8, coins: 20 }\n", "")),
            ["flowers/rose.yaml: stars: must list exactly 3 stars"]
        );
    }

    #[test]
    fn rejects_buffs_that_are_not_exactly_5_levels() {
        let p = flower_problems(|s| s.replace("coins: [1, 2, 3, 4, 5]", "coins: [1, 2, 3, 4]"));
        assert_eq!(p.len(), 1);
        assert!(p[0].contains("expected an array of length 5"), "{p:?}");
    }

    #[test]
    fn engine_checks_are_reported_against_the_file() {
        assert_eq!(
            flower_problems(|s| s
                .replace("grow_seconds: 120", "grow_seconds: 0")
                .replace("coins: [1, 2, 3, 4, 5]", "coins: [1, 2, 1, 4, 5]")),
            [
                "flowers/rose.yaml: grow_seconds: must be positive",
                "flowers/rose.yaml: buffs.coins: must not go down from one level to the next",
            ]
        );
    }

    #[test]
    fn collects_problems_from_every_file() {
        let p = problems(
            &[
                rose(|s| s.replace("grade: yi", "grade: mythic")),
                SourceFile::new("flowers/tulip.yaml", ROSE),
            ],
            &rules(),
        );
        assert_eq!(p.len(), 2);
        assert!(p[0].starts_with("flowers/rose.yaml:"), "{p:?}");
        assert!(p[1].starts_with("flowers/tulip.yaml:"), "{p:?}");
    }

    #[test]
    fn needs_at_least_one_flower() {
        assert_eq!(
            problems(&[], &rules()),
            ["flowers/: there must be at least one flower"]
        );
    }
}

mod rules_file {
    use super::*;

    fn rules_with(edit: impl FnOnce(String) -> String) -> SourceFile {
        let mut r = rules();
        r.text = edit(r.text);
        r
    }

    #[test]
    fn reports_rule_problems_against_rules_yaml() {
        let r = rules_with(|s| s.replace("water_per_plot: 1 ", "water_per_plot: 0 "));
        assert_eq!(
            problems(&[rose(|s| s)], &r),
            ["rules.yaml: rules.water_per_plot: must be between 1 and water_max"]
        );
    }

    #[test]
    fn reports_a_missing_plot_price() {
        let r = rules_with(|s| {
            s.lines()
                .filter(|l| !l.starts_with("  64: "))
                .map(|l| format!("{l}\n"))
                .collect()
        });
        assert_eq!(
            problems(&[rose(|s| s)], &r),
            ["rules.yaml: plot_costs: plot 64: missing price"]
        );
    }

    #[test]
    fn rejects_unknown_rules() {
        let r = rules_with(|s| s.replace("water_max:", "water_maximum:"));
        let p = problems(&[rose(|s| s)], &r);
        assert_eq!(p.len(), 1);
        assert!(p[0].starts_with("rules.yaml: "), "{p:?}");
        assert!(p[0].contains("unknown field `water_maximum`"), "{p:?}");
    }
}

#[test]
fn load_dir_reports_a_missing_directory() {
    let e = load_dir(Path::new("/no/such/content")).unwrap_err();
    assert_eq!(e.problems.len(), 2, "{e}");
}
