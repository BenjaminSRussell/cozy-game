mod sys_common;
use cozy_core::resource_manager::*;
use cozy_core::rng::Rng;
use cozy_core::time_system::TimeSystem;
use cozy_core::types::Vector2D;
use serde_json::{Value, json};
use sys_common::*;

fn snap(rm: &ResourceManager, t: &TimeSystem, result: Value) -> Value {
    json!({ "result": result, "save": rm.save(t), "stats": rm.get_resource_stats(t), "time": t.save() })
}

#[test]
fn resource_manager_matches_ts() {
    for (ci, case) in load_golden("resource_manager").iter().enumerate() {
        let input = &case["input"];
        let mut rng = Rng::new(input["seed"].as_u64().unwrap() as u32);
        let start = input["start"].as_f64().unwrap();
        let tz0 = input["tz"].as_f64().unwrap();
        let mut time = TimeSystem::new(start, tz0, input["mid"].as_f64().unwrap(), &mut || {
            rng.next_f64()
        });
        let mut rm = ResourceManager::new(&mut || rng.next_f64());
        let outs = case["output"].as_array().unwrap();
        let mut tz = tz0;
        for (oi, op) in input["ops"].as_array().unwrap().iter().enumerate() {
            let now = op["now"].as_f64().unwrap();
            let id = op["id"].as_str().unwrap_or("");
            let mut result = Value::Null;
            if oi == 0 {
                // compare the constructor state first (tz differs by DST only in rare cases; game time is compared too)
                assert_close(
                    &snap(&rm, &time, Value::Null),
                    &outs[0],
                    1e-9,
                    &format!("case {ci} init"),
                );
            }
            match op["op"].as_str().unwrap() {
                "tUpdate" => {
                    tz = op["tz"].as_f64().unwrap();
                    time.update(now, tz, op["mid"].as_f64().unwrap(), &mut || rng.next_f64());
                }
                "rUpdate" => rm.update(&time, now),
                "mine" => result = json!(time.mine_rock(id, now)),
                "excavate" => result = json!(time.excavate_fossil(id, now)),
                "tree" => result = json!(rm.harvest_tree(id, now)),
                "fish" => result = json!(rm.fish(id, &mut || rng.next_f64())),
                "forage" => result = json!(rm.forage(id, now)),
                "add" => {
                    rm.add_resource(op["type"].as_str().unwrap(), op["amount"].as_f64().unwrap());
                    result = json!(rm.get_resource(&op["type"].as_str().unwrap().to_lowercase()));
                }
                "get" => result = json!(rm.get_resource(op["type"].as_str().unwrap())),
                "avail" => {
                    let k: ResourceType = serde_json::from_value(op["rtype"].clone()).unwrap();
                    result = json!(rm.get_available_resources(&time, k));
                }
                "area" => {
                    let c: Vector2D = serde_json::from_value(op["center"].clone()).unwrap();
                    result =
                        json!(rm.get_resources_in_area(&time, c, op["radius"].as_f64().unwrap()));
                }
                "reload" => {
                    let s = rm.save(&time);
                    rm.load(s);
                }
                o => panic!("op {o}"),
            }
            assert_close(
                &snap(&rm, &time, result),
                &outs[oi + 1],
                1e-9,
                &format!("case {ci} op {oi} {op}"),
            );
        }
        let _ = tz;
    }
}
