mod sys_common;
use cozy_core::economy_system::*;
use cozy_core::rng::Rng;
use cozy_core::types::Season;
use serde_json::{Value, json};
use sys_common::*;

fn season(s: &str) -> Season {
    serde_json::from_value(json!(s)).unwrap()
}

fn snap(e: &EconomySystem, result: Value) -> Value {
    json!({ "result": result, "save": e.get_save_data(), "trend": e.trend, "news": e.news, "day": e.day, "season": e.season })
}

#[test]
fn economy_system_matches_ts() {
    for (ci, case) in load_golden("economy_system").iter().enumerate() {
        let input = &case["input"];
        if let Some(v) = input.get("mult") {
            assert_close(
                &json!(demand_multiplier_for_volume(v.as_f64().unwrap())),
                &case["output"],
                0.0,
                "mult",
            );
            continue;
        }
        if let Some(sales) = input.get("sales").filter(|_| input.get("today").is_some()) {
            let s: Vec<Sale> = serde_json::from_value(sales.clone()).unwrap();
            assert_close(
                &json!(volume_sold_in_window(
                    &s,
                    input["today"].as_f64().unwrap(),
                    DEMAND_WINDOW_DAYS
                )),
                &case["output"],
                0.0,
                "vol",
            );
            continue;
        }
        let mut rng = Rng::new(input["seed"].as_u64().unwrap() as u32);
        let mut e = EconomySystem::new();
        let outs = case["output"].as_array().unwrap();
        assert_close(&snap(&e, Value::Null), &outs[0], 1e-9, "init");
        for (oi, op) in input["ops"].as_array().unwrap().iter().enumerate() {
            let id = op["id"].as_str().unwrap_or("");
            let mut result = Value::Null;
            match op["op"].as_str().unwrap() {
                "advance" => e.advance_day(
                    season(op["season"].as_str().unwrap()),
                    op["now"].as_f64().unwrap_or(1_700_000_000_000.0),
                    &mut || rng.next_f64(),
                ),
                "sell" => result = json!(e.sell_item(id, op["qty"].as_f64().unwrap())),
                "note" => e.note_sale(id, op["qty"].as_f64().unwrap()),
                "price" => {
                    result = json!([
                        e.get_price(id),
                        e.get_trend(id),
                        e.get_demand_multiplier(id),
                        e.get_recent_sold_volume(id)
                    ])
                }
                "load" => e.load_save_data(&op["data"]),
                o => panic!("op {o}"),
            }
            assert_close(
                &snap(&e, result),
                &outs[oi + 1],
                1e-9,
                &format!("case {ci} op {oi} {op}"),
            );
        }
    }
}
