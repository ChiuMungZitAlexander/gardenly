//! 花、花瓶和全局数值的导入和读取。用仓库里真正的 content/ 做底，再按需改一点。

use std::path::Path;
use std::time::Duration;

use engine::{Config, Flower, Vase};
use server::config_store::{self, CONFIG_CHANNEL, FlowerChange, ImportOptions, ImportResult};
use sqlx::PgPool;
use sqlx::postgres::PgListener;

fn content() -> Config {
    content::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content"))
        .unwrap_or_else(|e| panic!("{e}"))
}

/// 在真正的 content 上改一改
fn content_with(edit: impl FnOnce(&mut Vec<Flower>, &mut engine::Rules)) -> Config {
    content_with_vases(|flowers, _, rules| edit(flowers, rules))
}

fn content_with_vases(
    edit: impl FnOnce(&mut Vec<Flower>, &mut Vec<Vase>, &mut engine::Rules),
) -> Config {
    let c = content();
    let mut flowers = c.flowers().to_vec();
    let mut vases = c.vases().to_vec();
    let mut rules = c.rules().clone();
    edit(&mut flowers, &mut vases, &mut rules);
    Config::new(
        rules,
        flowers,
        vases,
        c.level_xp().to_vec(),
        c.plot_costs().clone(),
    )
    .unwrap()
}

/// 多一朵哪个花瓶都不收的 rose：服务端容得下这样的旧花
fn with_rose(flowers: &mut Vec<Flower>) {
    let mut f = flower(flowers, "daisy_white").clone();
    f.id = "rose".to_owned();
    flowers.push(f);
}

/// 多一个花瓶 jar：槽位和 clay 一样
fn with_jar(vases: &mut Vec<Vase>) {
    let mut v = vases.iter().find(|v| v.id == "clay").unwrap().clone();
    v.id = "jar".to_owned();
    v.unlock_cost = 40;
    vases.push(v);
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
    assert_eq!(report.plan.vases_added, ["celadon", "clay", "glaze"]);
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
    let c = content_with_vases(|flowers, vases, rules| {
        with_rose(flowers);
        with_jar(vases);
        rules.water_max = 150;
    });
    let report = config_store::import(&db, &c, WRITE).await.unwrap();
    assert_eq!(report.result, ImportResult::Imported { version: 2 });
    assert_eq!(report.plan.added, ["rose"]);
    assert_eq!(report.plan.vases_added, ["jar"]);
    assert!(report.plan.rules_changed);
    assert!(!report.plan.level_xp_changed && !report.plan.plot_costs_changed);

    let stored = config_store::load(&db).await.unwrap().unwrap().config;
    assert_eq!(stored, c);
    assert_eq!(stored.flower("rose"), c.flower("rose"));
    assert_eq!(stored.vase("jar").unwrap().unlock_cost, 40);
    assert_eq!(stored.rules().water_max, 150);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn changing_an_existing_flower_needs_allow_change(db: PgPool) {
    config_store::import(&db, &content(), WRITE).await.unwrap();
    let c = content_with(|flowers, _| {
        let daisy = flower(flowers, "daisy_white");
        daisy.grow_seconds = 600;
        daisy.value = 9;
    });

    let report = config_store::import(&db, &c, WRITE).await.unwrap();
    assert_eq!(report.result, ImportResult::NeedsAllowChange);
    assert_eq!(
        report.plan.changed,
        [FlowerChange {
            id: "daisy_white".to_owned(),
            fields: vec!["grow_seconds".to_owned(), "value".to_owned()],
        }]
    );
    let stored = config_store::load(&db).await.unwrap().unwrap();
    assert_eq!(stored.version, 1);
    assert_eq!(stored.config, content());

    let report = config_store::import(&db, &c, ALLOW_CHANGE).await.unwrap();
    assert_eq!(report.result, ImportResult::Imported { version: 2 });
    let stored = config_store::load(&db).await.unwrap().unwrap();
    assert_eq!(
        stored.config.flower("daisy_white").unwrap().grow_seconds,
        600
    );
    assert_eq!(stored.config, c);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn changing_an_existing_vase_needs_allow_change(db: PgPool) {
    config_store::import(&db, &content(), WRITE).await.unwrap();
    let c = content_with_vases(|_, vases, _| {
        let celadon = vases.iter_mut().find(|v| v.id == "celadon").unwrap();
        celadon.price_pct += 5;
        celadon.slots[1].swap(1, 2);
    });

    let report = config_store::import(&db, &c, WRITE).await.unwrap();
    assert_eq!(report.result, ImportResult::NeedsAllowChange);
    assert!(report.plan.changed.is_empty());
    assert_eq!(
        report.plan.vases_changed,
        [FlowerChange {
            id: "celadon".to_owned(),
            fields: vec!["price_pct".to_owned(), "slots".to_owned()],
        }]
    );
    assert_eq!(
        config_store::load(&db).await.unwrap().unwrap().config,
        content()
    );

    let report = config_store::import(&db, &c, ALLOW_CHANGE).await.unwrap();
    assert_eq!(report.result, ImportResult::Imported { version: 2 });
    assert_eq!(config_store::load(&db).await.unwrap().unwrap().config, c);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn flowers_and_vases_missing_from_the_files_are_reported_but_never_deleted(db: PgPool) {
    let with_extras = content_with_vases(|flowers, vases, _| {
        with_rose(flowers);
        with_jar(vases);
    });
    config_store::import(&db, &with_extras, WRITE)
        .await
        .unwrap();
    let c = content_with(|_, rules| rules.start_coins = 30);
    let report = config_store::import(&db, &c, WRITE).await.unwrap();
    assert_eq!(report.plan.not_in_files, ["rose"]);
    assert_eq!(report.plan.vases_not_in_files, ["jar"]);
    assert_eq!(report.result, ImportResult::Imported { version: 2 });
    let stored = config_store::load(&db).await.unwrap().unwrap().config;
    assert!(stored.flower("rose").is_some());
    assert!(stored.vase("jar").is_some());
    assert_eq!(stored.flowers().len(), content().flowers().len() + 1);
    assert_eq!(stored.rules().start_coins, 30);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn only_missing_flowers_is_not_a_change(db: PgPool) {
    let with_extras = content_with_vases(|flowers, vases, _| {
        with_rose(flowers);
        with_jar(vases);
    });
    config_store::import(&db, &with_extras, WRITE)
        .await
        .unwrap();
    let report = config_store::import(&db, &content(), WRITE).await.unwrap();
    assert_eq!(report.result, ImportResult::NoChanges);
    assert_eq!(report.plan.not_in_files, ["rose"]);
    assert_eq!(report.plan.vases_not_in_files, ["jar"]);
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
        base.vases().to_vec(),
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
        let daisy = flower(flowers, "daisy_white");
        daisy.available_from += 123;
        daisy.available_until = Some(daisy.available_from + 86_400_000 + 7);
    });
    config_store::import(&db, &c, WRITE).await.unwrap();
    let stored = config_store::load(&db).await.unwrap().unwrap().config;
    assert_eq!(stored.flower("daisy_white"), c.flower("daisy_white"));
}
