mod sys_common;
use cozy_core::core_systems_manager::*;
use cozy_core::rng::Rng;
use cozy_core::types::Vector2D;
use serde_json::{Value, json};
use sys_common::*;

fn snap(m: &CoreSystemsManager, result: Value) -> Value {
    json!({
        "result": result, "save": m.save(), "progress": m.get_player_progress(), "checklist": m.get_daily_checklist(),
        "player": m.save_player_data(), "coins": m.get_player_currency("coins"), "time": m.get_formatted_time(),
        "stats": [m.resource_manager.get_resource_stats(&m.time_system),
                  m.inventory_manager.get_inventory_stats("player_main"),
                  m.economy_manager.get_economy_stats()],
    })
}

#[test]
fn core_systems_matches_ts() {
    for (ci, case) in load_golden("core_systems").iter().enumerate() {
        let input = &case["input"];
        let mut rng = Rng::new(input["seed"].as_u64().unwrap() as u32);
        let clock0 = Clock {
            now_ms: input["start"].as_f64().unwrap(),
            tz_offset_min: input["tz"].as_f64().unwrap(),
            local_midnight_ms: input["mid"].as_f64().unwrap(),
        };
        let mut m = CoreSystemsManager::new(clock0, &mut || rng.next_f64()).unwrap();
        let outs = case["output"].as_array().unwrap();
        assert_close(&snap(&m, Value::Null), &outs[0], 1e-9, "init");
        for (oi, op) in input["ops"].as_array().unwrap().iter().enumerate() {
            let now = op["now"].as_f64().unwrap();
            let id = op["id"].as_str().unwrap_or("");
            let mut result = Value::Null;
            match op["op"].as_str().unwrap() {
                "update" => {
                    let c = Clock {
                        now_ms: now,
                        tz_offset_min: op["tz"].as_f64().unwrap(),
                        local_midnight_ms: op["mid"].as_f64().unwrap(),
                    };
                    m.update(c, &mut || rng.next_f64()).unwrap();
                }
                "mine" => result = json!(m.mine_rock(id, now)),
                "fossil" => result = json!(m.excavate_fossil(id, now)),
                "tree" => result = json!(m.harvest_tree(id, now)),
                "fish" => result = json!(m.fish(id, now, &mut || rng.next_f64())),
                "forage" => result = json!(m.forage(id, now)),
                "buy" => {
                    result = json!(m.buy_item(
                        "general_store",
                        id,
                        op["qty"].as_f64().unwrap(),
                        now,
                        &mut || rng.next_f64()
                    ))
                }
                "sell" => {
                    result = json!(m.sell_item(
                        "general_store",
                        id,
                        op["qty"].as_f64().unwrap(),
                        now,
                        &mut || rng.next_f64()
                    ))
                }
                "check" => result = m.check_daily_checklist(),
                "area" => {
                    let c: Vector2D = serde_json::from_value(op["center"].clone()).unwrap();
                    result = json!(m.resource_manager.get_resources_in_area(
                        &m.time_system,
                        c,
                        op["radius"].as_f64().unwrap()
                    ));
                }
                "reload" => {
                    let s: CoreSystemsState =
                        serde_json::from_value(serde_json::to_value(m.save()).unwrap()).unwrap();
                    m.load(s).unwrap();
                    let p: PlayerData =
                        serde_json::from_value(serde_json::to_value(m.save_player_data()).unwrap())
                            .unwrap();
                    m.load_player_data(p);
                }
                o => panic!("op {o}"),
            }
            assert_close(
                &snap(&m, result),
                &outs[oi + 1],
                1e-9,
                &format!("case {ci} op {oi} {op}"),
            );
        }
    }
}
