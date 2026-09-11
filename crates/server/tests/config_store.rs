//! 花和全局数值的导入和读取。用仓库里真正的 content/ 做底，再按需改一点。

use std::path::Path;
use std::time::Duration;

use engine::{Config, Flower};
use server::config_store::{self, CONFIG_CHANNEL, FlowerChange, ImportOptions, ImportResult};
use sqlx::PgPool;
use sqlx::postgres::PgListener;

fn content() -> Config {
    content::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content"))
        .unwrap_or_else(|e| panic!("{e}"))
}

/// 在真正的 content 上改一改
fn content_with(edit: impl FnOnce(&mut Vec<Flower>, &mut engine::Rules)) -> Config {
    let c = content();
    let mut flowers = c.flowers().to_vec();
    let mut rules = c.rules().clone();
    edit(&mut flowers, &mut rules);
    Config::new(
        rules,
        flowers,
        c.level_xp().to_vec(),
        c.plot_costs().clone(),
    )
    .unwrap()
}

fn flower<'a>(flowers: &'a mut [Flower], id: &str) -> &'a mut Flower {
    flowers.iter_mut().find(|f| f.id == id).unwrap()
}

const WRITE: ImportOptions = ImportOptions {
    dry_run: false,
    allow_change: false,
};
const ALLOW_CHANGE: ImportOptions = ImportOptions {
    dry_run: false,
    allow_change: true,
};
const DRY_RUN: ImportOptions = ImportOptions {
    dry_run: true,
    allow_change: false,
};

async fn version(db: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT config_version FROM server_meta")
        .fetch_one(db)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_empty_database_has_no_config(db: PgPool) {
    assert!(config_store::load(&db).await.unwrap().is_none());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn the_first_import_writes_everything_and_reads_back_the_same(db: PgPool) {
    let c = content();
    let report = config_store::import(&db, &c, WRITE).await.unwrap();
    assert_eq!(report.result, ImportResult::Imported { version: 1 });
    assert_eq!(report.plan.added.len(), c.flowers().len());
    assert!(
        report.plan.rules_changed && report.plan.level_xp_changed && report.plan.plot_costs_changed
    );

    let stored = config_store::load(&db).await.unwrap().unwrap();
    assert_eq!(stored.version, 1);
    assert_eq!(stored.config, c);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn importing_the_same_content_again_changes_nothing(db: PgPool) {
    config_store::import(&db, &content(), WRITE).await.unwrap();
    let report = config_store::import(&db, &content(), WRITE).await.unwrap();
    assert_eq!(report.result, ImportResult::NoChanges);
    assert!(!report.plan.has_changes());
    assert_eq!(version(&db).await, 1);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_dry_run_reports_without_writing(db: PgPool) {
    let report = config_store::import(&db, &content(), DRY_RUN)
        .await
        .unwrap();
    assert_eq!(report.result, ImportResult::DryRun);
    assert_eq!(report.plan.added.len(), content().flowers().len());
    assert!(config_store::load(&db).await.unwrap().is_none());
    assert_eq!(version(&db).await, 0);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn new_flowers_and_rule_changes_go_in_without_asking(db: PgPool) {
    config_store::import(&db, &content(), WRITE).await.unwrap();
    let mut rose = None;
    let c = content_with(|flowers, rules| {
        let mut f = flower(flowers, "daisy").clone();
        f.id = "rose".to_owned();
        rose = Some(f.clone());
        flowers.push(f);
        rules.water_max = 150;
    });
    let report = config_store::import(&db, &c, WRITE).await.unwrap();
    assert_eq!(report.result, ImportResult::Imported { version: 2 });
    assert_eq!(report.plan.added, ["rose"]);
    assert!(report.plan.rules_changed);
    assert!(!report.plan.level_xp_changed && !report.plan.plot_costs_changed);

    let stored = config_store::load(&db).await.unwrap().unwrap().config;
    assert_eq!(stored.flower("rose"), rose.as_ref());
    assert_eq!(stored.rules().water_max, 150);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn changing_an_existing_flower_needs_allow_change(db: PgPool) {
    config_store::import(&db, &content(), WRITE).await.unwrap();
    let c = content_with(|flowers, _| {
        let daisy = flower(flowers, "daisy");
        daisy.grow_seconds = 600;
        daisy.order_price = 4;
    });

    let report = config_store::import(&db, &c, WRITE).await.unwrap();
    assert_eq!(report.result, ImportResult::NeedsAllowChange);
    assert_eq!(
        report.plan.changed,
        [FlowerChange {
            id: "daisy".to_owned(),
            fields: vec!["grow_seconds".to_owned(), "order_price".to_owned()],
        }]
    );
    let stored = config_store::load(&db).await.unwrap().unwrap();
    assert_eq!(
        (
            stored.version,
            stored.config.flower("daisy").unwrap().grow_seconds
        ),
        (1, 10)
    );

    let report = config_store::import(&db, &c, ALLOW_CHANGE).await.unwrap();
    assert_eq!(report.result, ImportResult::Imported { version: 2 });
    let stored = config_store::load(&db).await.unwrap().unwrap();
    assert_eq!(stored.config.flower("daisy").unwrap().grow_seconds, 600);
    assert_eq!(stored.config, c);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn flowers_missing_from_the_files_are_reported_but_never_deleted(db: PgPool) {
    config_store::import(&db, &content(), WRITE).await.unwrap();
    let c = content_with(|flowers, rules| {
        flowers.retain(|f| f.id != "tulip");
        rules.start_coins = 30;
    });
    let report = config_store::import(&db, &c, WRITE).await.unwrap();
    assert_eq!(report.plan.not_in_files, ["tulip"]);
    assert_eq!(report.result, ImportResult::Imported { version: 2 });
    let stored = config_store::load(&db).await.unwrap().unwrap().config;
    assert!(stored.flower("tulip").is_some());
    assert_eq!(stored.flowers().len(), content().flowers().len());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn only_missing_flowers_is_not_a_change(db: PgPool) {
    config_store::import(&db, &content(), WRITE).await.unwrap();
    let c = content_with(|flowers, _| flowers.retain(|f| f.id != "tulip"));
    let report = config_store::import(&db, &c, WRITE).await.unwrap();
    assert_eq!(report.result, ImportResult::NoChanges);
    assert_eq!(report.plan.not_in_files, ["tulip"]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn shorter_tables_replace_the_old_rows(db: PgPool) {
    config_store::import(&db, &content(), WRITE).await.unwrap();
    let base = content();
    let mut rules = base.rules().clone();
    rules.max_plots = 10;
    let plot_costs = base
        .plot_costs()
        .iter()
        .filter(|(n, _)| **n <= 10)
        .map(|(n, c)| (*n, *c))
        .collect();
    let c = Config::new(
        rules,
        base.flowers().to_vec(),
        base.level_xp()[..20].to_vec(),
        plot_costs,
    )
    .unwrap();
    config_store::import(&db, &c, WRITE).await.unwrap();
    assert_eq!(config_store::load(&db).await.unwrap().unwrap().config, c);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn importing_notifies_running_servers_with_the_new_version(db: PgPool) {
    let mut listener = PgListener::connect_with(&db).await.unwrap();
    listener.listen(CONFIG_CHANNEL).await.unwrap();

    config_store::import(&db, &content(), DRY_RUN)
        .await
        .unwrap();
    config_store::import(&db, &content(), WRITE).await.unwrap();

    let n = tokio::time::timeout(Duration::from_secs(5), listener.recv())
        .await
        .expect("a notification arrives")
        .unwrap();
    assert_eq!(n.payload(), "1");
    // dry run 不发通知：第一条就是真正导入的那条，之后也没有别的
    assert!(
        tokio::time::timeout(Duration::from_millis(200), listener.recv())
            .await
            .is_err()
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn times_survive_the_round_trip_to_the_millisecond(db: PgPool) {
    let c = content_with(|flowers, _| {
        let daisy = flower(flowers, "daisy");
        daisy.available_from += 123;
        daisy.available_until = Some(daisy.available_from + 86_400_000 + 7);
    });
    config_store::import(&db, &c, WRITE).await.unwrap();
    let stored = config_store::load(&db).await.unwrap().unwrap().config;
    assert_eq!(stored.flower("daisy"), c.flower("daisy"));
}
