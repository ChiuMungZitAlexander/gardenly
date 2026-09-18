//! 数据库约束的冒烟测试：确认表结构能挡住明显不对的数据。

use sqlx::PgPool;

async fn new_player(db: &PgPool, phone: &str) -> i64 {
    let (id,): (i64,) =
        sqlx::query_as("INSERT INTO accounts (phone, nickname) VALUES ($1, 'x') RETURNING id")
            .bind(phone)
            .fetch_one(db)
            .await
            .unwrap();
    sqlx::query(
        "INSERT INTO players (account_id, coins, flower_coins, water, water_at, level, xp)
         VALUES ($1, 0, 0, 120, now(), 1, 0)",
    )
    .bind(id)
    .execute(db)
    .await
    .unwrap();
    id
}

async fn add_daisy(db: &PgPool) {
    sqlx::query(
        r#"INSERT INTO flowers (id, name, grade, unlock_level, unlock_cost, grow_seconds, harvest_qty,
               harvest_coins, value, xp, essence, asset, available_from, level_costs, reroll_cost, buffs)
           VALUES ('daisy', '雏菊', 'ding', 1, 0, 60, 1, 1, 3, 1, 1, 'flowers/daisy.png',
               '2026-12-01T00:00:00+08:00',
               '[{"essence":1,"coins":1},{"essence":2,"coins":2},{"essence":3,"coins":3}]',
               10, '{"essence":[1,2,3,4,5],"coins":[1,1,1,1,1],"grow":[4,8,12,16,20]}')"#,
    )
    .execute(db)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn phone_numbers_are_unique(db: PgPool) {
    new_player(&db, "+85291234567").await;
    let dup = sqlx::query("INSERT INTO accounts (phone, nickname) VALUES ('+85291234567', 'a')")
        .execute(&db)
        .await;
    assert!(dup.is_err());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn phone_numbers_must_be_e164(db: PgPool) {
    for bad in ["85291234567", "+852 9123 4567", "+0123456789", "+1234"] {
        let res = sqlx::query("INSERT INTO accounts (phone, nickname) VALUES ($1, 'a')")
            .bind(bad)
            .execute(&db)
            .await;
        assert!(res.is_err(), "{bad} should be rejected");
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn one_session_per_account(db: PgPool) {
    let id = new_player(&db, "+85291234501").await;
    let insert = "INSERT INTO sessions (token_hash, account_id, expires_at) VALUES ($1, $2, now() + interval '30 days')";
    sqlx::query(insert)
        .bind(vec![1u8])
        .bind(id)
        .execute(&db)
        .await
        .unwrap();
    let second = sqlx::query(insert)
        .bind(vec![2u8])
        .bind(id)
        .execute(&db)
        .await;
    assert!(
        second.is_err(),
        "a second session for the same account must be rejected"
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn plot_stage_must_match_its_fields(db: PgPool) {
    let id = new_player(&db, "+85291234502").await;
    add_daisy(&db).await;

    // 空地
    sqlx::query("INSERT INTO plots (account_id, idx) VALUES ($1, 0)")
        .bind(id)
        .execute(&db)
        .await
        .unwrap();
    // 已播种、等浇水
    sqlx::query("INSERT INTO plots (account_id, idx, stage, flower_id, planted_at) VALUES ($1, 1, 'planted', 'daisy', now())")
        .bind(id).execute(&db).await.unwrap();
    // 已浇水在长
    sqlx::query(
        "INSERT INTO plots (account_id, idx, stage, flower_id, planted_at, watered_at, grow_ms)
                 VALUES ($1, 2, 'growing', 'daisy', now(), now(), 60000)",
    )
    .bind(id)
    .execute(&db)
    .await
    .unwrap();

    // 说是空地却有花
    let bad = sqlx::query("INSERT INTO plots (account_id, idx, stage, flower_id, planted_at) VALUES ($1, 3, 'empty', 'daisy', now())")
        .bind(id).execute(&db).await;
    assert!(bad.is_err());
    // 说在长却没浇水
    let bad = sqlx::query("INSERT INTO plots (account_id, idx, stage, flower_id, planted_at) VALUES ($1, 4, 'growing', 'daisy', now())")
        .bind(id).execute(&db).await;
    assert!(bad.is_err());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn flowers_in_use_cannot_be_deleted(db: PgPool) {
    let id = new_player(&db, "+85291234503").await;
    add_daisy(&db).await;
    sqlx::query(
        "INSERT INTO player_flowers (account_id, flower_id, stock) VALUES ($1, 'daisy', 5)",
    )
    .bind(id)
    .execute(&db)
    .await
    .unwrap();
    let delete = sqlx::query("DELETE FROM flowers WHERE id = 'daisy'")
        .execute(&db)
        .await;
    assert!(delete.is_err());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn order_slot_is_either_an_order_or_cooling_down(db: PgPool) {
    let id = new_player(&db, "+85291234504").await;
    sqlx::query(
        r#"INSERT INTO orders (account_id, slot, items, reward_coins, reward_flower_coins, reward_xp, created_at)
           VALUES ($1, 0, '[{"arrangement":{"vase_id":"pot","flowers":["daisy","daisy","daisy"]},"qty":3}]', 10, 1, 2, now())"#,
    )
    .bind(id).execute(&db).await.unwrap();
    sqlx::query("INSERT INTO orders (account_id, slot, ready_at) VALUES ($1, 1, now() + interval '10 seconds')")
        .bind(id).execute(&db).await.unwrap();

    let neither = sqlx::query("INSERT INTO orders (account_id, slot) VALUES ($1, 2)")
        .bind(id)
        .execute(&db)
        .await;
    assert!(neither.is_err());
    let fourth =
        sqlx::query("INSERT INTO orders (account_id, slot, ready_at) VALUES ($1, 3, now())")
            .bind(id)
            .execute(&db)
            .await;
    assert!(fourth.is_err(), "only three order slots");
}

async fn add_pot(db: &PgPool) {
    sqlx::query(
        r#"INSERT INTO vases (id, name, grade, unlock_level, unlock_cost, price_pct, slots, asset)
           VALUES ('pot', '花盆', 'ding', 1, 0, 100,
               '[["daisy","a","b"],["c","d","e"],["f","g","h"]]', 'vases/pot.png')"#,
    )
    .execute(db)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_vase_needs_three_slots(db: PgPool) {
    let bad = sqlx::query(
        r#"INSERT INTO vases (id, name, grade, unlock_level, unlock_cost, price_pct, slots, asset)
           VALUES ('pot', '花盆', 'ding', 1, 0, 100, '[["a","b","c"]]', 'vases/pot.png')"#,
    )
    .execute(&db)
    .await;
    assert!(bad.is_err());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn arrangements_in_stock_are_counted_per_combination(db: PgPool) {
    let id = new_player(&db, "+85291234505").await;
    add_daisy(&db).await;
    add_pot(&db).await;
    let insert =
        "INSERT INTO player_arrangements (account_id, vase_id, flower_1, flower_2, flower_3, qty)
                  VALUES ($1, 'pot', 'daisy', 'daisy', 'daisy', $2)";
    sqlx::query(insert)
        .bind(id)
        .bind(3_i64)
        .execute(&db)
        .await
        .unwrap();
    let twice = sqlx::query(insert).bind(id).bind(1_i64).execute(&db).await;
    assert!(twice.is_err(), "one row per combination");
    let other = new_player(&db, "+85291234506").await;
    let zero = sqlx::query(insert)
        .bind(other)
        .bind(0_i64)
        .execute(&db)
        .await;
    assert!(zero.is_err(), "an empty row is deleted, not kept at 0");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_market_slot_is_either_empty_or_fully_filled_in(db: PgPool) {
    let id = new_player(&db, "+85291234507").await;
    add_daisy(&db).await;
    add_pot(&db).await;
    sqlx::query("INSERT INTO market_slots (account_id, slot) VALUES ($1, 0)")
        .bind(id)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO market_slots (account_id, slot, vase_id, flower_1, flower_2, flower_3,
                                   qty, price, listed_at, ready_at)
         VALUES ($1, 1, 'pot', 'daisy', 'daisy', 'daisy', 12, 240, now(), now() + interval '2 hours')",
    )
    .bind(id)
    .execute(&db)
    .await
    .unwrap();
    let half = sqlx::query(
        "INSERT INTO market_slots (account_id, slot, vase_id, qty) VALUES ($1, 2, 'pot', 12)",
    )
    .bind(id)
    .execute(&db)
    .await;
    assert!(half.is_err());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn deleting_a_player_takes_the_vases_arrangements_and_market_along(db: PgPool) {
    let id = new_player(&db, "+85291234508").await;
    add_daisy(&db).await;
    add_pot(&db).await;
    for sql in [
        "INSERT INTO player_vases (account_id, vase_id) VALUES ($1, 'pot')",
        "INSERT INTO player_arrangements (account_id, vase_id, flower_1, flower_2, flower_3, qty)
         VALUES ($1, 'pot', 'daisy', 'daisy', 'daisy', 2)",
        "INSERT INTO market_slots (account_id, slot) VALUES ($1, 0)",
    ] {
        sqlx::query(sql).bind(id).execute(&db).await.unwrap();
    }
    sqlx::query("DELETE FROM players WHERE account_id = $1")
        .bind(id)
        .execute(&db)
        .await
        .unwrap();
    for count in [
        "SELECT count(*) FROM player_vases",
        "SELECT count(*) FROM player_arrangements",
        "SELECT count(*) FROM market_slots",
    ] {
        let (n,): (i64,) = sqlx::query_as(count).fetch_one(&db).await.unwrap();
        assert_eq!(n, 0, "{count}");
    }
}
