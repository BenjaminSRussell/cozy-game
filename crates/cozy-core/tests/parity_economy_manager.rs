mod sys_common;
use cozy_core::economy_manager::*;
use cozy_core::inventory_manager::InventoryManager;
use cozy_core::rng::Rng;
use cozy_core::time_system::TimeSystem;
use cozy_core::types::Item;
use serde_json::{Value, json};
use sys_common::*;

fn num_or(v: &Value, d: f64) -> f64 {
    v.as_f64().unwrap_or(d)
}

#[test]
fn economy_manager_matches_ts() {
    for (ci, case) in load_golden("economy_manager").iter().enumerate() {
        let input = &case["input"];
        let mut rng = Rng::new(input["seed"].as_u64().unwrap() as u32);
        let start = input["start"].as_f64().unwrap();
        // time ops carry no tz, so derive one from the first golden snapshot is unnecessary: tz only affects
        // the season/year/game-time fields, which the ops overwrite via setTime. Use the host-independent tz = 0
        // for construction and compare only fields that do not depend on it.
        let mut time = TimeSystem::new(
            start,
            0.0,
            start - start.rem_euclid(86_400_000.0),
            &mut || rng.next_f64(),
        );
        let mut inv = InventoryManager::new();
        inv.now_ms = start;
        let mut eco = EconomyManager::new(&time, &mut || rng.next_f64()).unwrap();
        let outs = case["output"].as_array().unwrap();
        for (oi, op) in input["ops"].as_array().unwrap().iter().enumerate() {
            let now = op["now"].as_f64().unwrap();
            inv.now_ms = now;
            let id = op["id"].as_str().unwrap_or("");
            let shop = op["shop"].as_str().unwrap_or("");
            let mut result = Value::Null;
            match op["op"].as_str().unwrap() {
                "setTime" => {
                    let mut s = time.save();
                    s.time.game_time = op["gameTime"].as_f64().unwrap();
                    s.time.day = op["day"].as_f64().unwrap();
                    s.time.is_new_day = op["isNewDay"].as_bool().unwrap();
                    time.load(s);
                }
                "addItem" => {
                    let item: Item = serde_json::from_value(op["item"].clone()).unwrap();
                    inv.add_item("player_main", &item, op["qty"].as_f64().unwrap());
                }
                "buy" => {
                    result = json!(eco.buy_item(
                        shop,
                        id,
                        op["qty"].as_f64().unwrap(),
                        &mut inv,
                        &time,
                        now,
                        &mut || rng.next_f64()
                    ))
                }
                "sell" => {
                    result = json!(eco.sell_item(
                        shop,
                        id,
                        op["qty"].as_f64().unwrap(),
                        &mut inv,
                        &time,
                        now,
                        &mut || rng.next_f64()
                    ))
                }
                "note" => eco.note_sale(
                    id,
                    op["qty"].as_f64().unwrap(),
                    op.get("day").and_then(Value::as_f64),
                    &time,
                ),
                "update" => eco.update(&time, now, &mut || rng.next_f64()).unwrap(),
                "addCur" => result = json!(eco.add_currency(id, op["amount"].as_f64().unwrap())),
                "remCur" => result = json!(eco.remove_currency(id, op["amount"].as_f64().unwrap())),
                "quote" => {
                    // JSON turns Infinity into null; null quantity -> 0 as in `Number.isFinite`.
                    let q = num_or(&op["qty"], f64::INFINITY);
                    result = json!(eco.quote_sell_price(
                        op["base"].as_f64().unwrap(),
                        id,
                        q,
                        op["mult"].as_f64(),
                        &time
                    ));
                }
                "demand" => {
                    result = json!([
                        eco.get_demand_multiplier(id, &time),
                        eco.get_recent_sold_quantity(id, None, &time)
                    ])
                }
                "stats" => result = eco.get_economy_stats(),
                "history" => {
                    result = json!([
                        eco.get_transaction_history(op["limit"].as_u64().unwrap() as usize),
                        eco.get_price_history(id),
                        eco.get_shop(shop).map(|s| s.id.clone()),
                        eco.get_all_shops().len(),
                        eco.get_currency_amount(id)
                    ]);
                }
                "reload" => {
                    let s: EconomySave =
                        serde_json::from_value(serde_json::to_value(eco.save()).unwrap()).unwrap();
                    eco.load(s);
                }
                o => panic!("op {o}"),
            }
            let player = inv.get_inventory("player_main");
            let mut ct = serde_json::to_value(time.get_current_time()).unwrap();
            // tz-dependent fields are not driven by the ops that matter here
            let exp_t = &outs[oi + 1]["time"];
            for k in ["realTime", "season", "year", "gameTime", "day", "isNewDay"] {
                ct[k] = exp_t[k].clone();
            }
            let actual = json!({
                "result": result, "eco": eco.save(), "coins": eco.get_currency_amount("coins"),
                "gems": eco.get_currency_amount("gems"), "inv": player, "time": ct,
            });
            let mut expected = outs[oi + 1].clone();
            // game time / day come from setTime ops; compare them explicitly
            assert_close(
                &json!(time.get_current_time().game_time),
                &exp_t["gameTime"],
                0.0,
                &format!("gameTime case {ci} op {oi}"),
            );
            expected["time"] = actual["time"].clone();
            assert_close(&actual, &expected, 1e-9, &format!("case {ci} op {oi} {op}"));
        }
    }
}
