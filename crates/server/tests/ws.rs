//! WebSocket 游戏会话：连接、每个操作、存档、推送、限频、踢人、版本和配置变化。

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
    // 三个订单位开局就有订单，要的都是陶土瓶的花艺
    for slot in state["orders"].as_array().unwrap() {
        assert_eq!(slot["state"], "open", "{slot}");
        assert_eq!(slot["items"][0]["arrangement"]["vase_id"], "clay");
    }
    // 花瓶只有送的那个（不用记），花艺库存是空的，市场位都空着
    assert_eq!(state["vases"], json!([]));
    assert_eq!(state["arrangements"], json!([]));
    let empty = json!({ "state": "empty" });
    assert_eq!(
        state["market"],
        Value::Array(vec![empty; r.market_start_slots])
    );
    assert_eq!(
        state["next_market_slot"],
        json!({ "number": r.market_start_slots + 1, "cost": r.market_slot_costs[0] })
    );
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
        .ok(json!({ "op": "plant", "plot": 0, "flower_id": "daisy_white" }))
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
    assert_eq!(reply["result"]["qty"], 2);
    assert_eq!(reply["state"]["plots"][0]["stage"], "empty");
    assert_eq!(reply["state"]["flowers"]["daisy_white"]["stock"], 2);
    assert_eq!(reply["state"]["flowers"]["daisy_white"]["level"], 1);

    // 存档在库里：重新连上还是这样
    let token = s.token(PHONE).await;
    let mut again = Client::connect(addr, &token, VERSION).await;
    let hello = again.push("hello").await;
    assert_eq!(hello["state"]["flowers"]["daisy_white"]["stock"], 2);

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
    c.ok(json!({ "op": "plant", "plot": plot, "flower_id": "daisy_white" }))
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

/// 和 start 一样，只是打开了开发工具（也就不限频了）
async fn start_with_dev_tools(db: PgPool) -> (Server, Client) {
    let (s, _, c, _) = start_unlimited(db).await;
    (s, c)
}

async fn start_unlimited(db: PgPool) -> (Server, std::net::SocketAddr, Client, Value) {
    let s = Server::with_dev_tools(db);
    s.import_content().await;
    let addr = s.serve().await;
    let token = s.token(PHONE).await;
    let mut c = Client::connect(addr, &token, VERSION).await;
    let hello = c.push("hello").await;
    (s, addr, c, hello)
}

/// 陶土瓶里新玩家就能插的花艺
const PLAIN: [&str; 3] = ["daisy_white", "pansy_purple", "sunflower_gold"];

/// 在第 0 块地上反复种、浇、等熟、收，直到仓库里这种花至少有 qty 朵
async fn stock_up(s: &Server, c: &mut Client, flower_id: &str, qty: i64) {
    loop {
        c.ok(json!({ "op": "plant", "plot": 0, "flower_id": flower_id }))
            .await;
        let reply = c.ok(json!({ "op": "water", "plot": 0 })).await;
        let p = &reply["state"]["plots"][0];
        let ready_at = p["watered_at"].as_i64().unwrap() + p["grow_ms"].as_i64().unwrap();
        s.advance(ready_at - reply["server_now"].as_i64().unwrap());
        let reply = c.ok(json!({ "op": "harvest", "plot": 0 })).await;
        if reply["state"]["flowers"][flower_id]["stock"]
            .as_i64()
            .unwrap()
            >= qty
        {
            return;
        }
    }
}

/// 插出 qty 个最普通的花艺，返回最后一次回复
async fn arrange_plain(s: &Server, c: &mut Client, qty: i64) -> Value {
    for flower_id in PLAIN {
        stock_up(s, c, flower_id, qty).await;
    }
    c.ok(json!({ "op": "arrange", "vase_id": "clay", "flowers": PLAIN, "qty": qty }))
        .await
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_group_of_arrangements_sells_on_the_market(db: PgPool) {
    let (s, mut c) = start_with_dev_tools(db).await;
    let config = s.live.get().config.clone().unwrap().config.clone();
    let r = config.rules().clone();
    let plain = engine::Arrangement::new("clay", PLAIN);
    let price = config.group_price(&plain).unwrap();

    let reply = arrange_plain(&s, &mut c, r.market_group_size).await;
    assert_eq!(
        reply["state"]["arrangements"],
        json!([{ "vase_id": "clay", "flowers": PLAIN, "qty": r.market_group_size }])
    );
    for flower_id in PLAIN {
        let stock = reply["state"]["flowers"][flower_id]["stock"]
            .as_i64()
            .unwrap();
        assert!(stock < 2, "{flower_id}: {stock} left");
    }

    let list = json!({ "op": "market_list", "slot": 0, "vase_id": "clay", "flowers": PLAIN });
    let reply = c.ok(list.clone()).await;
    let listed_at = reply["server_now"].as_i64().unwrap();
    let ready_at = listed_at + r.market_sale_seconds * 1000;
    assert_eq!(reply["result"], json!({ "price": price }));
    assert_eq!(reply["state"]["arrangements"], json!([]));
    assert_eq!(
        reply["state"]["market"][0],
        json!({
            "state": "listed",
            "arrangement": { "vase_id": "clay", "flowers": PLAIN },
            "qty": r.market_group_size,
            "price": price,
            "listed_at": listed_at,
            "ready_at": ready_at,
        })
    );
    let coins = reply["state"]["coins"].as_i64().unwrap();

    // 位子占着，也还没卖出
    assert_eq!(c.call(list).await["code"], "market_slot_busy");
    let early = c.call(json!({ "op": "market_collect", "slot": 0 })).await;
    assert_eq!(early["code"], "not_sold_yet");
    assert_eq!(early["msg"], "还没卖出");

    // 卖出时推一条，要玩家自己来收
    s.advance(r.market_sale_seconds * 1000);
    let push = c.push("market_sold").await;
    assert_eq!(push["slots"], json!([0]));
    assert_eq!(push["server_now"], ready_at);
    assert!(push.get("state").is_none(), "存档没变，不用带状态");
    let late = c.call(json!({ "op": "market_cancel", "slot": 0 })).await;
    assert_eq!(late["code"], "already_sold");

    let reply = c.ok(json!({ "op": "market_collect", "slot": 0 })).await;
    assert_eq!(reply["result"]["coins"], price);
    assert_eq!(reply["state"]["coins"], coins + price);
    assert_eq!(reply["state"]["market"][0], json!({ "state": "empty" }));

    // 只推一次
    s.advance(3_600_000);
    c.ok(json!({ "op": "sync" })).await;
    assert_eq!(pushes_named(&c, "market_sold"), Vec::<Value>::new());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn taking_a_group_off_the_market_wastes_it(db: PgPool) {
    let (s, mut c) = start_with_dev_tools(db).await;
    let r = rules(&s);
    arrange_plain(&s, &mut c, r.market_group_size).await;
    let reply = c
        .ok(json!({ "op": "market_list", "slot": 1, "vase_id": "clay", "flowers": PLAIN }))
        .await;
    let coins = reply["state"]["coins"].clone();

    s.advance(r.market_sale_seconds * 1000 - 1);
    let reply = c.ok(json!({ "op": "market_cancel", "slot": 1 })).await;
    assert_eq!(reply["state"]["market"][1], json!({ "state": "empty" }));
    assert_eq!(reply["state"]["arrangements"], json!([]));
    assert_eq!(reply["state"]["coins"], coins);

    // 存档在库里：重新读还是空的
    let reply = c.ok(json!({ "op": "sync" })).await;
    assert_eq!(reply["state"]["market"][1], json!({ "state": "empty" }));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_order_is_filled_with_arrangements(db: PgPool) {
    let (s, _, mut c, hello) = start_unlimited(db).await;

    // 新玩家只能种三种花，订单要的只会是最普通的那种花艺
    let order = hello["state"]["orders"][0].clone();
    assert_eq!(order["items"].as_array().unwrap().len(), 1, "{order}");
    assert_eq!(order["items"][0]["arrangement"]["flowers"], json!(PLAIN));
    let qty = order["items"][0]["qty"].as_i64().unwrap();

    // 手里只有花、还没插成花艺时交不了
    for flower_id in PLAIN {
        stock_up(&s, &mut c, flower_id, qty).await;
    }
    let early = c.call(json!({ "op": "order_complete", "slot": 0 })).await;
    assert_eq!(early["code"], "not_enough_arrangements");

    let reply = c
        .ok(json!({ "op": "arrange", "vase_id": "clay", "flowers": PLAIN, "qty": qty }))
        .await;
    let before = reply["state"].clone();
    let reply = c.ok(json!({ "op": "order_complete", "slot": 0 })).await;
    assert_eq!(reply["result"], order["reward"]);
    assert_eq!(reply["state"]["arrangements"], json!([]));
    assert_eq!(
        reply["state"]["flower_coins"].as_i64().unwrap(),
        before["flower_coins"].as_i64().unwrap()
            + order["reward"]["flower_coins"].as_i64().unwrap()
    );
    assert_eq!(
        reply["state"]["coins"].as_i64().unwrap(),
        before["coins"].as_i64().unwrap() + order["reward"]["coins"].as_i64().unwrap()
    );
    assert_eq!(reply["state"]["orders"][0]["state"], "cooling");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn vases_levels_and_market_slots_have_to_be_earned(db: PgPool) {
    let (_, mut c) = start_with_dev_tools(db).await;
    for (op, code) in [
        (
            json!({ "op": "unlock_vase", "vase_id": "celadon" }),
            "vase_locked",
        ),
        (
            json!({ "op": "unlock_vase", "vase_id": "clay" }),
            "vase_already_owned",
        ),
        (
            json!({ "op": "unlock_vase", "vase_id": "nope" }),
            "unknown_vase",
        ),
        (
            json!({ "op": "plant", "plot": 0, "flower_id": "tulip_red" }),
            "flower_needs_vase",
        ),
        (
            json!({ "op": "arrange", "vase_id": "clay", "flowers": PLAIN, "qty": 1 }),
            "not_enough_stock",
        ),
        (
            json!({ "op": "arrange", "vase_id": "clay", "flowers": PLAIN, "qty": 0 }),
            "bad_quantity",
        ),
        (
            json!({ "op": "arrange", "vase_id": "clay",
                    "flowers": ["pansy_purple", "daisy_white", "sunflower_gold"], "qty": 1 }),
            "wrong_flower_for_slot",
        ),
        (
            json!({ "op": "market_list", "slot": 0, "vase_id": "clay", "flowers": PLAIN }),
            "not_enough_arrangements",
        ),
        (
            json!({ "op": "market_collect", "slot": 0 }),
            "market_slot_empty",
        ),
        (
            json!({ "op": "market_cancel", "slot": 7 }),
            "no_such_market_slot",
        ),
        (json!({ "op": "buy_market_slot" }), "not_enough_coins"),
        (
            json!({ "op": "level_up", "flower_id": "daisy_white" }),
            "upgrades_locked",
        ),
    ] {
        let reply = c.call(op.clone()).await;
        assert_eq!(reply["ok"], false, "{op}");
        assert_eq!(reply["code"], code, "{op}");
        assert!(reply["state"]["market"].is_array());
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn bought_things_are_saved(db: PgPool) {
    let (s, addr, mut c, _) = start_unlimited(db).await;
    // 直接改库，给够金币、花币和等级
    sqlx::query("UPDATE players SET coins = 100000, flower_coins = 100000, level = 20")
        .execute(&s.db)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO player_flowers (account_id, flower_id, essence)
         SELECT account_id, 'daisy_white', 100000 FROM players",
    )
    .execute(&s.db)
    .await
    .unwrap();

    let reply = c
        .ok(json!({ "op": "unlock_vase", "vase_id": "celadon" }))
        .await;
    assert_eq!(reply["state"]["vases"], json!(["celadon"]));
    let reply = c.ok(json!({ "op": "buy_market_slot" })).await;
    let r = rules(&s);
    assert_eq!(
        reply["state"]["market"].as_array().unwrap().len(),
        r.market_start_slots + 1
    );
    assert_eq!(
        reply["state"]["next_market_slot"]["cost"],
        r.market_slot_costs[1]
    );
    assert_eq!(reply["state"]["coins"], 100_000 - r.market_slot_costs[0]);
    // 青瓷瓶的花现在能种了
    c.ok(json!({ "op": "plant", "plot": 0, "flower_id": "tulip_red" }))
        .await;

    // 花升级：前面几级没有星，升到第一个得星的等级时开一个 buff 位
    let first_star = r.flower_star_levels[0];
    let mut last = Value::Null;
    for level in 2..=first_star {
        last = c
            .ok(json!({ "op": "level_up", "flower_id": "daisy_white" }))
            .await;
        assert_eq!(last["result"]["level"], level);
        assert_eq!(
            last["result"]["buff"].is_null(),
            level < first_star,
            "{level}"
        );
    }
    let daisy = &last["state"]["flowers"]["daisy_white"];
    assert_eq!(daisy["level"], first_star);
    assert_eq!(daisy["buffs"].as_array().unwrap().len(), 1);

    s.advance(MINUTE);
    let token = s.token(PHONE).await;
    let mut again = Client::connect(addr, &token, VERSION).await;
    let hello = again.push("hello").await;
    assert_eq!(hello["state"]["vases"], json!(["celadon"]));
    assert_eq!(
        hello["state"]["flowers"]["daisy_white"]["level"],
        first_star
    );
    assert_eq!(
        hello["state"]["market"].as_array().unwrap().len(),
        r.market_start_slots + 1
    );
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
    let reply = c.call(json!({ "op": "buy_market_slot" })).await;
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
        .call(json!({ "op": "plant", "plot": 0, "flower": "daisy_white", "flower_id": "daisy_white" }))
        .await;
    assert_eq!(reply["code"], "bad_request", "unknown field");
    let reply = c
        .call(json!({ "op": "arrange", "vase_id": "clay", "flowers": ["daisy_white", "pansy_purple"], "qty": 1 }))
        .await;
    assert_eq!(
        reply["code"], "bad_request",
        "an arrangement has three flowers"
    );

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
        current.vases().to_vec(),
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
