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
value: 30
xp: 5
asset: flowers/rose.png
available_from: 2026-12-01T00:00:00+08:00
essence: 1
upgrades:
  - { to_level: 10, essence: 90, coins: 20 }
  - { to_level: 13, essence: 30, coins: 30 }
  - { to_level: 16, essence: 60, coins: 60 }
  - { to_level: 20, essence: 80, coins: 100 }
reroll_cost: 3
buffs:
  essence: [1, 2, 3, 4, 5]
  coins: [1, 2, 3, 4, 5]
  grow: [10, 15, 20, 25, 30]
";

/// 一个完全合法的花瓶：rose 在第一个槽位的第二种，其余八种花见 [`fillers`]
const POT: &str = "\
id: pot
name: 花盆
description: test
grade: bing
unlock_level: 1
unlock_cost: 0
price_pct: 110
asset: vases/pot.png
slots:
  - [f1, rose, f2]
  - [f3, f4, f5]
  - [f6, f7, f8]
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

fn pot(edit: impl FnOnce(String) -> String) -> SourceFile {
    SourceFile::new("vases/pot.yaml", edit(POT.to_owned()))
}

/// 花瓶里另外八种花 f1 到 f8：和 rose 一样，只是 1 级就能种、不用花币
fn fillers() -> Vec<SourceFile> {
    (1..=8)
        .map(|n| {
            let text = ROSE
                .replace("id: rose", &format!("id: f{n}"))
                .replace("unlock_level: 3", "unlock_level: 1")
                .replace("unlock_cost: 50\n", "");
            SourceFile::new(format!("flowers/f{n}.yaml"), text)
        })
        .collect()
}

/// 八种陪衬的花加上给定的这些
fn with_fillers(flowers: impl IntoIterator<Item = SourceFile>) -> Vec<SourceFile> {
    let mut all = fillers();
    all.extend(flowers);
    all
}

fn problems(flowers: &[SourceFile], vases: &[SourceFile], rules: &SourceFile) -> Vec<String> {
    match parse(flowers, vases, rules) {
        Ok(_) => panic!("expected the content to be rejected"),
        Err(ContentError { problems }) => problems,
    }
}

fn flower_problems(edit: impl FnOnce(String) -> String) -> Vec<String> {
    problems(&with_fillers([rose(edit)]), &[pot(|s| s)], &rules())
}

fn vase_problems(edit: impl FnOnce(String) -> String) -> Vec<String> {
    problems(&with_fillers([rose(|s| s)]), &[pot(edit)], &rules())
}

/// rose 和花盆都合法时的整套配置
fn valid(rose_edit: impl FnOnce(String) -> String) -> engine::Config {
    parse(&with_fillers([rose(rose_edit)]), &[pot(|s| s)], &rules()).unwrap()
}

mod the_real_content {
    use super::*;

    fn yaml_files(sub: &str) -> usize {
        fs::read_dir(content_dir().join(sub))
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .path()
                    .extension()
                    .is_some_and(|x| x == "yaml")
            })
            .count()
    }

    #[test]
    fn loads_every_flower_every_vase_and_the_rules() {
        let c = load_dir(&content_dir()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(c.flowers().len(), yaml_files("flowers"));
        assert_eq!(c.vases().len(), yaml_files("vases"));
        assert_eq!(
            c.plot_costs().len(),
            c.rules().max_plots - c.rules().start_plots
        );
    }

    #[test]
    fn reads_fields_with_their_types() {
        let c = load_dir(&content_dir()).unwrap();
        let daisy = c.flower("daisy_white").unwrap();
        assert_eq!(daisy.name, "白雏菊");
        assert_eq!(daisy.grade, Grade::Ding);
        // 2026-12-01 00:00 北京时间
        assert_eq!(daisy.available_from, 1_796_054_400_000);
        assert_eq!(daisy.available_until, None);

        let clay = c.vase("clay").unwrap();
        assert_eq!(clay.name, "陶土瓶");
        assert_eq!((clay.unlock_level, clay.unlock_cost), (1, 0));
        assert_eq!(clay.slots[0], ["daisy_white", "daisy_pink", "daisy_yellow"]);
    }

    #[test]
    fn every_vase_holds_nine_flowers_of_its_own() {
        let c = load_dir(&content_dir()).unwrap();
        for f in c.flowers() {
            assert_eq!(c.vases_with(&f.id).count(), 1, "{}", f.id);
        }
        assert_eq!(c.flowers().len(), c.vases().len() * 9);
    }

    #[test]
    fn the_colours_of_one_flower_are_worth_the_same() {
        let c = load_dir(&content_dir()).unwrap();
        for v in c.vases() {
            for slot in &v.slots {
                let values: Vec<_> = slot.iter().map(|id| c.flower(id).unwrap().value).collect();
                assert!(
                    values.iter().all(|&x| x == values[0]),
                    "{slot:?} {values:?}"
                );
            }
        }
    }

    #[test]
    fn a_later_vase_sells_for_more() {
        let c = load_dir(&content_dir()).unwrap();
        let prices: Vec<i64> = c
            .vases()
            .iter()
            .map(|v| {
                let first = engine::Arrangement {
                    vase_id: v.id.clone(),
                    flowers: v.slots.clone().map(|slot| slot[0].clone()),
                };
                c.group_price(&first).unwrap()
            })
            .collect();
        assert!(prices.is_sorted_by(|a, b| a < b), "{prices:?}");
    }
}

mod flowers {
    use super::*;

    #[test]
    fn accepts_a_valid_file() {
        let c = valid(|s| s);
        let rose = c.flower("rose").unwrap();
        assert_eq!(rose.harvest_qty, 2);
        assert_eq!(rose.buffs.grow[4], 30);
    }

    #[test]
    fn unlock_cost_defaults_to_0() {
        let c = valid(|s| s.replace("unlock_cost: 50\n", ""));
        assert_eq!(c.flower("rose").unwrap().unlock_cost, 0);
    }

    #[test]
    fn reads_available_until() {
        let c = valid(|s| s + "available_until: 2026-12-10T00:00:00+08:00\n");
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
        let p = flower_problems(|s| s.replace("value: 30\n", ""));
        assert_eq!(p.len(), 1);
        assert!(p[0].ends_with("missing field `value`"), "{p:?}");
    }

    #[test]
    fn reports_malformed_yaml_with_the_file_name() {
        let p = problems(
            &[SourceFile::new("flowers/rose.yaml", "id: [unclosed")],
            &[pot(|s| s)],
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
        let p = problems(
            &[SourceFile::new("flowers/tulip.yaml", ROSE)],
            &[pot(|s| s)],
            &rules(),
        );
        assert_eq!(
            p,
            ["flowers/tulip.yaml: id: \"rose\" must match the file name \"tulip\""]
        );
    }

    #[test]
    fn spreads_each_upgrade_stage_evenly_over_its_levels() {
        let c = valid(|s| s);
        let costs = &c.flower("rose").unwrap().level_costs;
        assert_eq!(costs.len(), 19);
        let essence: Vec<i64> = costs.iter().map(|c| c.essence).collect();
        let coins: Vec<i64> = costs.iter().map(|c| c.coins).collect();
        // 2 到 10 级：90 精华摊成 9 级，每级 10；20 金币摊不匀，零头落在后面
        assert_eq!(essence[..9], [10; 9]);
        assert_eq!(coins[..9], [2, 2, 2, 2, 3, 2, 2, 2, 3]);
        // 11 到 13 级、14 到 16 级、17 到 20 级
        assert_eq!(essence[9..], [10, 10, 10, 20, 20, 20, 20, 20, 20, 20]);
        assert_eq!(coins[9..], [10, 10, 10, 20, 20, 20, 25, 25, 25, 25]);
        // 每一段的总数不变
        assert_eq!(coins[..9].iter().sum::<i64>(), 20);
        assert_eq!(essence.iter().sum::<i64>(), 90 + 30 + 60 + 80);
    }

    #[test]
    fn upgrade_stages_must_go_up_and_cover_every_level() {
        assert_eq!(
            flower_problems(|s| s.replace("to_level: 13,", "to_level: 10,")),
            [
                "flowers/rose.yaml: upgrades.1: to_level: must be above 10, where the stage before ends"
            ]
        );
        // 少了最后一段，只能升到 16 级
        assert_eq!(
            flower_problems(|s| s.replace("  - { to_level: 20, essence: 80, coins: 100 }\n", "")),
            ["flowers/rose.yaml: level_costs: must list exactly 19 level-ups (up to level 20)"]
        );
    }

    #[test]
    fn every_level_must_cost_some_essence() {
        assert_eq!(
            flower_problems(|s| s.replace("essence: 90, coins: 20", "essence: 8, coins: -1")),
            [
                "flowers/rose.yaml: upgrades.0: essence: must be at least 1 for each of the 9 levels",
                "flowers/rose.yaml: upgrades.0: coins: must not be negative",
            ]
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
            &[pot(|s| s.replace("price_pct: 110", "price_pct: lots"))],
            &rules(),
        );
        assert_eq!(p.len(), 3);
        assert!(p[0].starts_with("flowers/rose.yaml:"), "{p:?}");
        assert!(p[1].starts_with("flowers/tulip.yaml:"), "{p:?}");
        assert!(p[2].starts_with("vases/pot.yaml:"), "{p:?}");
    }

    #[test]
    fn needs_at_least_one_flower() {
        assert_eq!(
            problems(&[], &[], &rules()),
            [
                "flowers/: there must be at least one flower",
                "vases/: there must be at least one vase",
            ]
        );
    }

    #[test]
    fn a_flower_must_be_in_a_vase() {
        let lonely = SourceFile::new(
            "flowers/lonely.yaml",
            ROSE.replace("id: rose", "id: lonely"),
        );
        assert_eq!(
            problems(
                &with_fillers([rose(|s| s), lonely]),
                &[pot(|s| s)],
                &rules()
            ),
            ["flowers/lonely.yaml: is not in any vase, so it could not be used"]
        );
    }
}

mod vases {
    use super::*;

    #[test]
    fn accepts_a_valid_file() {
        let c = valid(|s| s);
        let pot = c.vase("pot").unwrap();
        assert_eq!(pot.grade, Grade::Bing);
        assert_eq!(pot.price_pct, 110);
        assert_eq!(pot.slots[0], ["f1", "rose", "f2"]);
        assert_eq!(pot.slot_of("f7"), Some(2));
    }

    #[test]
    fn unlock_cost_defaults_to_0() {
        let c = parse(
            &with_fillers([rose(|s| s)]),
            &[pot(|s| s.replace("unlock_cost: 0\n", ""))],
            &rules(),
        )
        .unwrap();
        assert_eq!(c.vase("pot").unwrap().unlock_cost, 0);
    }

    #[test]
    fn rejects_an_id_that_does_not_match_the_file_name() {
        let p = problems(
            &with_fillers([rose(|s| s)]),
            &[SourceFile::new("vases/jar.yaml", POT)],
            &rules(),
        );
        assert_eq!(
            p,
            ["vases/jar.yaml: id: \"pot\" must match the file name \"jar\""]
        );
    }

    #[test]
    fn rejects_unknown_fields_so_typos_do_not_pass_silently() {
        let p = vase_problems(|s| s.replace("price_pct:", "price_percent:"));
        assert_eq!(p.len(), 1);
        assert!(p[0].contains("unknown field `price_percent`"), "{p:?}");
    }

    #[test]
    fn needs_exactly_three_slots_of_three_flowers() {
        assert_eq!(
            vase_problems(|s| s.replace("  - [f6, f7, f8]\n", "")),
            ["vases/pot.yaml: slots: must list exactly 3 slots"]
        );
        assert_eq!(
            vase_problems(|s| s.replace("[f6, f7, f8]", "[f6, f7]")),
            ["vases/pot.yaml: slots.2: must list exactly 3 flowers"]
        );
    }

    #[test]
    fn engine_checks_are_reported_against_the_file() {
        assert_eq!(
            vase_problems(|s| s
                .replace("price_pct: 110", "price_pct: 0")
                .replace("[f6, f7, f8]", "[f6, f7, nope]")),
            [
                "vases/pot.yaml: price_pct: must be positive",
                "vases/pot.yaml: slots.2: there is no flower nope",
            ]
        );
    }

    #[test]
    fn the_first_flower_of_a_slot_must_come_with_the_vase() {
        // rose 要 3 级和 50 花币，不能排在槽位的第一个
        let p = vase_problems(|s| s.replace("[f1, rose, f2]", "[rose, f1, f2]"));
        assert_eq!(p.len(), 1);
        assert!(
            p[0].starts_with("vases/pot.yaml: slots.0: the first flower rose must"),
            "{p:?}"
        );
    }

    #[test]
    fn new_players_need_a_free_vase() {
        assert_eq!(
            vase_problems(|s| s.replace("unlock_cost: 0", "unlock_cost: 10")),
            ["vases/: one vase must be free at level 1, or new players cannot make anything"]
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
            problems(&with_fillers([rose(|s| s)]), &[pot(|s| s)], &r),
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
            problems(&with_fillers([rose(|s| s)]), &[pot(|s| s)], &r),
            ["rules.yaml: plot_costs: plot 64: missing price"]
        );
    }

    #[test]
    fn rejects_unknown_rules() {
        let r = rules_with(|s| s.replace("water_max:", "water_maximum:"));
        let p = problems(&with_fillers([rose(|s| s)]), &[pot(|s| s)], &r);
        assert_eq!(p.len(), 1);
        assert!(p[0].starts_with("rules.yaml: "), "{p:?}");
        assert!(p[0].contains("unknown field `water_maximum`"), "{p:?}");
    }

    #[test]
    fn reads_the_flower_level_rules() {
        let c = valid(|s| s);
        let r = c.rules();
        assert_eq!(r.flower_max_level, 20);
        assert_eq!(r.flower_star_levels, [10, 13, 16]);
        assert_eq!(r.flower_bonus_levels, [10, 16, 20]);
    }

    #[test]
    fn reads_the_market_rules() {
        let c = valid(|s| s);
        let r = c.rules();
        assert_eq!(r.market_group_size, 12);
        assert_eq!(r.market_sale_seconds, 7200);
        assert_eq!(r.market_start_slots, 2);
        assert_eq!(c.market_max_slots(), 6);
    }
}

#[test]
fn load_dir_reports_a_missing_directory() {
    let e = load_dir(Path::new("/no/such/content")).unwrap_err();
    // flowers/、vases/ 和 rules.yaml 都读不到
    assert_eq!(e.problems.len(), 3, "{e}");
}
