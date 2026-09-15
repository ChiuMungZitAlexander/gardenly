//! 玩家存档的读写：写进去再读出来要一模一样，只改有变化的行。

use std::path::Path;

use engine::{
    Buff, BuffType, Config, Order, OrderItem, OrderSlot, PendingReroll, PlayerFlower, PlayerState,
    Plot, Reward, Water,
};
use server::config_store::{self, ImportOptions};
use server::player_store;
use sqlx::PgPool;

const NOW: i64 = 1_796_616_000_000;

fn content() -> Config {
    content::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content"))
        .unwrap_or_else(|e| panic!("{e}"))
}

/// 导入真正的花（存档里的花有外键指着它们），再建一个账号
async fn setup(db: &PgPool) -> (Config, i64) {
    let config = content();
    let options = ImportOptions {
        dry_run: false,
        allow_change: false,
    };
    config_store::import(db, &config, options).await.unwrap();
    let id = sqlx::query_scalar(
        "INSERT INTO accounts (phone, nickname) VALUES ('+85291234567', 'a') RETURNING id",
    )
    .fetch_one(db)
    .await
    .unwrap();
    (config, id)
}

/// 每张表、每种状态都用上的存档
fn rich_state(config: &Config) -> PlayerState {
    let mut s = PlayerState::new(config, NOW);
    s.coins = 1234;
    s.flower_coins = 56;
    s.water = Water {
        amount: 77,
        at: NOW - 30_000,
    };
    s.level = 21;
    s.xp = 9;
    s.plots.push(Plot::Empty);
    s.plots[0] = Plot::Planted {
        flower_id: "daisy".into(),
        planted_at: NOW - 5_000,
    };
    s.plots[1] = Plot::Growing {
        flower_id: "pansy".into(),
        planted_at: NOW - 9_000,
        watered_at: NOW - 8_000,
        grow_ms: 27_000,
    };
    let grow = Buff {
        kind: BuffType::Grow,
        tier: 2,
    };
    let coins = Buff {
        kind: BuffType::Coins,
        tier: 5,
    };
    s.flowers.insert(
        "daisy".into(),
        PlayerFlower {
            unlocked: false,
            harvested: 12,
            essence: 30,
            stock: 7,
            buffs: vec![grow, coins],
        },
    );
    s.flowers.insert(
        "tulip".into(),
        PlayerFlower {
            unlocked: true,
            ..PlayerFlower::default()
        },
    );
    s.pending_reroll = Some(PendingReroll {
        flower_id: "daisy".into(),
        slot: 1,
        buff: Buff {
            kind: BuffType::Essence,
            tier: 5,
        },
    });
    s.orders[1] = OrderSlot::Open(Order {
        items: vec![
            OrderItem {
                flower_id: "daisy".into(),
                qty: 3,
            },
            OrderItem {
                flower_id: "pansy".into(),
                qty: 2,
            },
        ],
        reward: Reward {
            coins: 40,
            flower_coins: 4,
            xp: 4,
        },
        created_at: NOW - 1_000,
    });
    s.orders[2] = OrderSlot::Cooling {
        ready_at: NOW + 10_000,
    };
    s
}

async fn load(db: &PgPool, id: i64) -> Option<PlayerState> {
    let mut conn = db.acquire().await.unwrap();
    player_store::load(&mut conn, id).await.unwrap()
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_new_player_round_trips(db: PgPool) {
    let (config, id) = setup(&db).await;
    assert_eq!(load(&db, id).await, None);
    let fresh = PlayerState::new(&config, NOW);
    let mut conn = db.acquire().await.unwrap();
    assert!(
        player_store::create(&mut conn, id, &fresh, NOW)
            .await
            .unwrap()
    );
    assert_eq!(load(&db, id).await, Some(fresh));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn creating_twice_keeps_the_first_save(db: PgPool) {
    let (config, id) = setup(&db).await;
    let mut conn = db.acquire().await.unwrap();
    let rich = rich_state(&config);
    assert!(
        player_store::create(&mut conn, id, &rich, NOW)
            .await
            .unwrap()
    );
    let fresh = PlayerState::new(&config, NOW);
    assert!(
        !player_store::create(&mut conn, id, &fresh, NOW)
            .await
            .unwrap()
    );
    assert_eq!(load(&db, id).await, Some(rich));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn every_part_of_a_save_round_trips(db: PgPool) {
    let (config, id) = setup(&db).await;
    let rich = rich_state(&config);
    let mut conn = db.acquire().await.unwrap();
    player_store::create(&mut conn, id, &rich, NOW)
        .await
        .unwrap();
    assert_eq!(load(&db, id).await, Some(rich));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn saving_writes_the_changes(db: PgPool) {
    let (config, id) = setup(&db).await;
    let before = PlayerState::new(&config, NOW);
    let mut conn = db.acquire().await.unwrap();
    player_store::create(&mut conn, id, &before, NOW)
        .await
        .unwrap();

    // 从新玩家一步变成什么都有的存档，再变回去一部分
    let rich = rich_state(&config);
    player_store::save(&mut conn, id, &before, &rich, NOW)
        .await
        .unwrap();
    assert_eq!(load(&db, id).await.as_ref(), Some(&rich));

    let mut after = rich.clone();
    after.coins -= 100;
    after.plots[1] = Plot::Empty;
    after.plots.push(Plot::Empty);
    // 换上刷出来的 buff：星位改了，待选刷新清掉
    after.resolve_reroll(true).unwrap();
    after.flowers.get_mut("tulip").unwrap().stock = 4;
    after.orders[1] = OrderSlot::Cooling {
        ready_at: NOW + 10_000,
    };
    after.orders[2] = rich.orders[1].clone();
    player_store::save(&mut conn, id, &rich, &after, NOW)
        .await
        .unwrap();
    assert_eq!(load(&db, id).await, Some(after));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_pending_reroll_survives_a_star_change_on_the_same_flower(db: PgPool) {
    let (config, id) = setup(&db).await;
    let before = rich_state(&config);
    let mut conn = db.acquire().await.unwrap();
    player_store::create(&mut conn, id, &before, NOW)
        .await
        .unwrap();

    let mut after = before.clone();
    after.flowers.get_mut("daisy").unwrap().buffs.push(Buff {
        kind: BuffType::Essence,
        tier: 1,
    });
    after.flowers.get_mut("daisy").unwrap().buffs[0].tier = 3;
    player_store::save(&mut conn, id, &before, &after, NOW)
        .await
        .unwrap();
    let loaded = load(&db, id).await.unwrap();
    assert_eq!(loaded, after);
    assert!(loaded.pending_reroll.is_some());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn lock_reports_whether_a_save_exists(db: PgPool) {
    let (config, id) = setup(&db).await;
    let mut tx = db.begin().await.unwrap();
    assert!(!player_store::lock(&mut tx, id).await.unwrap());
    player_store::create(&mut tx, id, &PlayerState::new(&config, NOW), NOW)
        .await
        .unwrap();
    assert!(player_store::lock(&mut tx, id).await.unwrap());
    tx.commit().await.unwrap();
}
