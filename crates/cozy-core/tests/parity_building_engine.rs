mod sys_common;
use cozy_core::building_system::*;
use cozy_core::rng::Rng;
use serde_json::{Value, json};
use sys_common::*;

fn dump(s: &InteractiveBuildingSystem) -> Value {
    json!({ "time": s.time, "animationFrame": s.animation_frame, "buildings": s.buildings })
}

#[test]
fn engine_building_matches_ts() {
    for (ci, case) in load_golden("building_engine").iter().enumerate() {
        let input = &case["input"];
        let mut rng = Rng::new(input["seed"].as_u64().unwrap() as u32);
        let mut s = InteractiveBuildingSystem::new();
        let outs = case["output"].as_array().unwrap();
        assert_close(
            &json!({"result": null, "dump": dump(&s)}),
            &outs[0],
            1e-12,
            "init",
        );
        for (oi, op) in input["ops"].as_array().unwrap().iter().enumerate() {
            let f = |k: &str| op[k].as_f64().unwrap_or(0.0);
            let id = op["id"].as_str().unwrap_or("");
            let mut result = Value::Null;
            match op["op"].as_str().unwrap() {
                "update" => s.update(f("dt"), f("wind"), f("tod"), &mut || rng.next_f64()),
                "create" => {
                    let r = s.create_building(
                        op["type"].as_str().unwrap(),
                        serde_json::from_value(op["position"].clone()).unwrap(),
                        0.0,
                        &mut || rng.next_f64(),
                    );
                    result = match r {
                        Ok(b) => json!(b),
                        Err(e) => json!({"error": e}),
                    };
                }
                "anim" => result = json!(s.get_animation_state(id, op["name"].as_str().unwrap())),
                "particles" => result = json!(s.get_particle_effects(id)),
                "open" => s.open_door(id),
                "close" => s.close_door(id),
                "lights" => s.toggle_lights(id),
                "upgrade" => s.upgrade_building(id),
                "all" => result = json!(s.get_all_buildings().len()),
                o => panic!("op {o}"),
            }
            assert_close(
                &json!({"result": result, "dump": dump(&s)}),
                &outs[oi + 1],
                1e-12,
                &format!("case {ci} op {oi} {op}"),
            );
        }
    }
}
