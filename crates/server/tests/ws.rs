//! WebSocket 游戏会话：连接、每个操作、存档、限频、踢人、版本和配置变化。

mod common;

use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const VERSION: &str = "1.0.0";

/// 导入配置、跑起来、登录、连上，返回服务端、客户端和 hello
async fn start(db: PgPool) -> (Server, std::net::SocketAddr, Client, Value) {
    let s = Server::new(db);
    s.import_content().await;
    let addr = s.serve().await;
    let token = s.token(PHONE).await;
    let mut c = Client::connect(addr, &token, VERSION).await;
    let hello = c.push("hello").await;
    (s, addr, c, hello)
}

fn rules(s: &Server) -> engine::Rules {
    s.live.get().config.clone().unwrap().config.rules().clone()
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn the_first_connection_starts_a_new_garden(db: PgPool) {
    let (s, _, _, hello) = start(db).await;
    let r = rules(&s);
    assert_eq!(hello["server_now"], NOW);
    assert_eq!(hello["config_version"], 1);
    assert_eq!(hello["account"]["phone"], PHONE);
    let state = &hello["state"];
    assert_eq!(state["coins"], r.start_coins);
    assert_eq!(state["level"], 1);
    assert_eq!(state["water_now"], r.water_max);
    assert_eq!(state["next_water_at"], Value::Null);
    assert_eq!(state["plots"].as_array().unwrap().len(), r.start_plots);
    assert_eq!(state["plots"][0], json!({ "stage": "empty" }));
    assert_eq!(state["next_plot"]["number"], r.start_plots + 1);
    // 三个订单位开局就有订单
    for slot in state["orders"].as_array().unwrap() {
        assert_eq!(slot["state"], "open", "{slot}");
    }
    let players: i64 = sqlx::query_scalar("SELECT count(*) FROM players")
        .fetch_one(&s.db)
        .await
        .unwrap();
    assert_eq!(players, 1);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn plant_water_and_harvest(db: PgPool) {
    let (s, addr, mut c, _) = start(db).await;
    let r = rules(&s);

    let reply = c
        .ok(json!({ "op": "plant", "plot": 0, "flower_id": "daisy" }))
        .await;
    assert_eq!(reply["state"]["plots"][0]["stage"], "planted");
    let reply = c.ok(json!({ "op": "water", "plot": 0 })).await;
    assert_eq!(reply["state"]["water_now"], r.water_max - r.water_per_plot);
    let ready_at = reply["state"]["plots"][0]["watered_at"].as_i64().unwrap()
        + reply["state"]["plots"][0]["grow_ms"].as_i64().unwrap();

    let early = c.call(json!({ "op": "harvest", "plot": 0 })).await;
    assert_eq!(early["ok"], false);
    assert_eq!(early["code"], "not_grown");
    assert_eq!(early["msg"], "还没成熟");
    assert_eq!(early["state"]["plots"][0]["stage"], "growing");

    s.advance(ready_at - NOW);
    let reply = c.ok(json!({ "op": "harvest", "plot": 0 })).await;
    assert_eq!(reply["result"]["qty"], 1);
    assert_eq!(reply["state"]["plots"][0]["stage"], "empty");
    assert_eq!(reply["state"]["flowers"]["daisy"]["stock"], 1);

    // 存档在库里：重新连上还是这样
    let token = s.token(PHONE).await;
    let mut again = Client::connect(addr, &token, VERSION).await;
    let hello = again.push("hello").await;
    assert_eq!(hello["state"]["flowers"]["daisy"]["stock"], 1);

    let log: Vec<(String, Value)> =
        sqlx::query_as("SELECT action, result FROM action_log ORDER BY id")
            .fetch_all(&s.db)
            .await
            .unwrap();
    let actions: Vec<_> = log
        .iter()
        .map(|(a, r)| (a.as_str(), r["ok"].clone()))
        .collect();
    assert_eq!(
        actions,
        [
            ("plant", json!(true)),
            ("water", json!(true)),
            ("harvest", json!(false)),
            ("harvest", json!(true)),
        ]
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn orders_come_back_after_the_cooldown(db: PgPool) {
    let (s, _, mut c, _) = start(db).await;
    let r = rules(&s);
    let reply = c.ok(json!({ "op": "order_reject", "slot": 1 })).await;
    assert_eq!(
        reply["state"]["orders"][1],
        json!({ "state": "cooling", "ready_at": NOW + r.order_cooldown_seconds * 1000 })
    );
    s.advance(r.order_cooldown_seconds * 1000);
    let reply = c.ok(json!({ "op": "sync" })).await;
    assert_eq!(reply["state"]["orders"][1]["state"], "open");
}

/// 浇水，返回什么时候熟
async fn plant_and_water(c: &mut Client, plot: usize) -> i64 {
    c.ok(json!({ "op": "plant", "plot": plot, "flower_id": "daisy" }))
        .await;
    let reply = c.ok(json!({ "op": "water", "plot": plot })).await;
    let p = &reply["state"]["plots"][plot];
    p["watered_at"].as_i64().unwrap() + p["grow_ms"].as_i64().unwrap()
}

fn pushes_named(c: &Client, name: &str) -> Vec<Value> {
    c.pushes
        .iter()
        .filter(|p| p["push"] == name)
        .cloned()
        .collect()
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn ripe_flowers_are_pushed_once(db: PgPool) {
    let (s, _, mut c, _) = start(db).await;
    plant_and_water(&mut c, 0).await;
    let both = plant_and_water(&mut c, 1).await;
    s.advance(1_000);
    let later = plant_and_water(&mut c, 2).await;

    s.advance(both - NOW - 1_000);
    let push = c.push("plot_ready").await;
    assert_eq!(push["plots"], json!([0, 1]));
    assert_eq!(push["server_now"], both);
    assert!(push.get("state").is_none(), "存档没变，不用带状态");

    s.advance(later - both);
    let push = c.push("plot_ready").await;
    assert_eq!(push["plots"], json!([2]));

    // 之后不再推
    s.advance(3_600_000);
    c.ok(json!({ "op": "sync" })).await;
    assert_eq!(pushes_named(&c, "plot_ready"), Vec::<Value>::new());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn flowers_ripe_before_connecting_are_not_pushed(db: PgPool) {
    let (s, addr, mut c, _) = start(db).await;
    let ready_at = plant_and_water(&mut c, 0).await;
    drop(c);
    s.advance(ready_at - NOW);

    let token = s.token(PHONE).await;
    let mut c = Client::connect(addr, &token, VERSION).await;
    let hello = c.push("hello").await;
    assert_eq!(hello["state"]["plots"][0]["stage"], "growing");
    s.advance(1_000);
    c.ok(json!({ "op": "sync" })).await;
    assert_eq!(pushes_named(&c, "plot_ready"), Vec::<Value>::new());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn new_orders_are_pushed(db: PgPool) {
    let (s, _, mut c, _) = start(db).await;
    let r = rules(&s);
    c.ok(json!({ "op": "order_reject", "slot": 1 })).await;
    s.advance(r.order_cooldown_seconds * 1000);
    let push = c.push("order_arrived").await;
    assert_eq!(push["slots"], json!([1]));
    assert_eq!(push["server_now"], NOW + r.order_cooldown_seconds * 1000);
    assert_eq!(push["state"]["orders"][1]["state"], "open");

    s.advance(r.order_cooldown_seconds * 1000);
    c.ok(json!({ "op": "sync" })).await;
    assert_eq!(pushes_named(&c, "order_arrived"), Vec::<Value>::new());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn dev_tools_are_off_unless_turned_on(db: PgPool) {
    let (_, _, mut c, _) = start(db).await;
    let reply = c.call(json!({ "op": "dev_advance", "ms": 60_000 })).await;
    assert_eq!(reply["ok"], false);
    assert_eq!(reply["code"], "dev_tools_off");
    let reply = c.ok(json!({ "op": "sync" })).await;
    assert_eq!(reply["server_now"], NOW);
}

/// 和 start 一样，只是打开了开发工具
async fn start_with_dev_tools(db: PgPool) -> (Server, Client) {
    let s = Server::with_dev_tools(db);
    s.import_content().await;
    let addr = s.serve().await;
    let token = s.token(PHONE).await;
    let mut c = Client::connect(addr, &token, VERSION).await;
    c.push("hello").await;
    (s, c)
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn dev_tools_move_time_forward(db: PgPool) {
    let (s, mut c) = start_with_dev_tools(db).await;
    let r = rules(&s);

    let ready_at = plant_and_water(&mut c, 0).await;
    c.ok(json!({ "op": "order_reject", "slot": 0 })).await;
    let jump = (ready_at - NOW).max(r.order_cooldown_seconds * 1000);
    let reply = c.ok(json!({ "op": "dev_advance", "ms": jump })).await;
    assert_eq!(reply["result"], json!({ "clock_offset_ms": jump }));
    assert_eq!(reply["server_now"], NOW + jump);
    assert_eq!(reply["state"]["orders"][0]["state"], "open");
    c.ok(json!({ "op": "harvest", "plot": 0 })).await;

    // 快进的总量存在库里，重启后接着用
    let reply = c.ok(json!({ "op": "dev_advance", "ms": 1_000 })).await;
    assert_eq!(reply["result"]["clock_offset_ms"], jump + 1_000);
    assert_eq!(
        server::dev::clock_offset(&s.db).await.unwrap(),
        jump + 1_000
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn dev_advance_needs_a_sensible_amount(db: PgPool) {
    let (s, mut c) = start_with_dev_tools(db).await;
    for ms in [
        json!(0),
        json!(-5),
        json!(server::dev::MAX_ADVANCE_MS + 1),
        json!("1h"),
    ] {
        let reply = c.call(json!({ "op": "dev_advance", "ms": ms })).await;
        assert_eq!(reply["code"], "bad_request", "{ms}");
    }
    let reply = c.call(json!({ "op": "dev_teleport" })).await;
    assert_eq!(reply["code"], "bad_request");
    assert_eq!(server::dev::clock_offset(&s.db).await.unwrap(), 0);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn closing_from_the_client_is_clean(db: PgPool) {
    let (_, _, mut c, _) = start(db).await;
    // 服务端回了关闭帧（没有关闭码时是 1005），不是直接断开（0）
    assert_eq!(c.close().await, Closed(1005, String::new()));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn game_rule_errors_come_back_with_the_state(db: PgPool) {
    let (_, _, mut c, _) = start(db).await;
    let reply = c.call(json!({ "op": "water", "plot": 99 })).await;
    assert_eq!(reply["ok"], false);
    assert_eq!(reply["code"], "no_such_plot");
    assert!(reply["state"]["plots"].is_array());
    let reply = c.call(json!({ "op": "buy_plot" })).await;
    assert_eq!(reply["code"], "not_enough_coins");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn requests_it_cannot_read_get_bad_request(db: PgPool) {
    let (_, _, mut c, _) = start(db).await;
    let reply = c.call(json!({ "op": "teleport" })).await;
    assert_eq!(reply["code"], "bad_request");
    let reply = c.call(json!({ "op": "water" })).await;
    assert_eq!(reply["code"], "bad_request", "missing plot");
    let reply = c
        .call(json!({ "op": "plant", "plot": 0, "flower": "daisy", "flower_id": "daisy" }))
        .await;
    assert_eq!(reply["code"], "bad_request", "unknown field");

    c.send_raw(r#"{"op": "sync"}"#).await;
    let reply = c.recv().await.unwrap();
    assert_eq!(
        (reply["re"].clone(), reply["code"].clone()),
        (Value::Null, json!("bad_request"))
    );
    c.send_raw("not json").await;
    assert_eq!(c.recv().await.unwrap()["code"], "bad_request");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn more_than_10_actions_a_second_are_refused(db: PgPool) {
    let (_, _, mut c, _) = start(db).await;
    for id in 0..15 {
        c.send_raw(&json!({ "id": id, "op": "sync" }).to_string())
            .await;
    }
    let mut limited = 0;
    for _ in 0..15 {
        let reply = c.recv().await.unwrap();
        if reply["code"] == "rate_limited" {
            limited += 1;
        }
    }
    assert!((4..=5).contains(&limited), "{limited} were rate limited");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn dev_tools_lift_the_rate_limit(db: PgPool) {
    let (_, mut c) = start_with_dev_tools(db).await;
    for id in 0..30 {
        c.send_raw(&json!({ "id": id, "op": "sync" }).to_string())
            .await;
    }
    for _ in 0..30 {
        assert_eq!(c.recv().await.unwrap()["ok"], true);
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_bad_token_is_turned_away(db: PgPool) {
    let s = Server::new(db);
    s.import_content().await;
    let addr = s.serve().await;
    let mut c = Client::connect(addr, "nope", VERSION).await;
    assert_eq!(c.closed().await, Closed(4401, "unauthorized".into()));
    assert_eq!(c.pushes[0]["push"], "kicked");
    assert_eq!(c.pushes[0]["code"], "unauthorized");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_client_version_is_required(db: PgPool) {
    let s = Server::new(db);
    s.import_content().await;
    let addr = s.serve().await;
    let token = s.token(PHONE).await;
    let mut c = Client::connect(addr, &token, "latest").await;
    assert_eq!(c.closed().await, Closed(4400, "bad_request".into()));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn old_clients_must_update(db: PgPool) {
    let s = Server::new(db);
    s.import_content().await;
    sqlx::query("UPDATE server_meta SET min_client_version = '1.2.0'")
        .execute(&s.db)
        .await
        .unwrap();
    s.live.reload(&s.db).await.unwrap();
    let addr = s.serve().await;
    let token = s.token(PHONE).await;

    let mut old = Client::connect(addr, &token, "1.1.9").await;
    assert_eq!(old.closed().await, Closed(4426, "update_required".into()));
    assert_eq!(old.pushes[0]["min_client_version"], "1.2.0");

    let mut new = Client::connect(addr, &token, "1.2.0").await;
    new.push("hello").await;
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn nobody_gets_in_before_the_first_import(db: PgPool) {
    let s = Server::new(db);
    let addr = s.serve().await;
    let token = s.token(PHONE).await;
    let mut c = Client::connect(addr, &token, VERSION).await;
    assert_eq!(c.closed().await, Closed(4503, "not_ready".into()));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_second_connection_kicks_the_first(db: PgPool) {
    let (s, addr, mut first, _) = start(db).await;
    s.advance(MINUTE);
    let token = s.token(PHONE).await;
    let closed = first.closed().await;
    assert_eq!(closed, Closed(4409, "logged_in_elsewhere".into()));
    assert_eq!(first.pushes.last().unwrap()["msg"], "账号在别处登录了");

    let mut second = Client::connect(addr, &token, VERSION).await;
    second.push("hello").await;
    second.ok(json!({ "op": "sync" })).await;
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn connecting_twice_with_one_token_keeps_the_newer(db: PgPool) {
    let (s, addr, mut first, _) = start(db).await;
    let token: String = {
        // 同一个令牌再连一次（比如开了两个页面）
        s.advance(MINUTE);
        s.token(PHONE).await
    };
    first.closed().await;
    let mut a = Client::connect(addr, &token, VERSION).await;
    a.push("hello").await;
    let mut b = Client::connect(addr, &token, VERSION).await;
    b.push("hello").await;
    assert_eq!(a.closed().await, Closed(4409, "logged_in_elsewhere".into()));
    b.ok(json!({ "op": "sync" })).await;
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn logging_out_ends_the_game_session(db: PgPool) {
    let (s, addr, c, _) = start(db).await;
    drop(c);
    s.advance(MINUTE);
    let token = s.token(PHONE).await;
    let mut c = Client::connect(addr, &token, VERSION).await;
    c.push("hello").await;
    s.request("POST", "/api/logout", None, IP, Some(&token))
        .await;
    assert_eq!(c.closed().await, Closed(4409, "logged_out".into()));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn online_players_hear_about_a_new_config(db: PgPool) {
    let (s, _, mut c, _) = start(db).await;
    let current = s.live.get().config.clone().unwrap().config.clone();
    let mut rules = current.rules().clone();
    rules.water_max += 10;
    let changed = engine::Config::new(
        rules,
        current.flowers().to_vec(),
        current.level_xp().to_vec(),
        current.plot_costs().clone(),
    )
    .unwrap();
    let options = server::config_store::ImportOptions {
        dry_run: false,
        allow_change: false,
    };
    server::config_store::import(&s.db, &changed, options)
        .await
        .unwrap();
    s.live.reload(&s.db).await.unwrap();

    let push = c.push("config_changed").await;
    assert_eq!(push["config_version"], 2);
    assert!(push["state"]["plots"].is_array());
    // 之后的操作用新配置
    let reply = c.ok(json!({ "op": "sync" })).await;
    assert_eq!(reply["state"]["water_now"], current.rules().water_max);
    assert_eq!(
        reply["state"]["next_water_at"],
        NOW + current.rules().water_regen_seconds * 1000
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn raising_the_minimum_version_sends_old_clients_away(db: PgPool) {
    let (s, _, mut c, _) = start(db).await;
    sqlx::query("UPDATE server_meta SET min_client_version = '2.0.0'")
        .execute(&s.db)
        .await
        .unwrap();
    s.live.reload(&s.db).await.unwrap();
    assert_eq!(c.closed().await, Closed(4426, "update_required".into()));
}
