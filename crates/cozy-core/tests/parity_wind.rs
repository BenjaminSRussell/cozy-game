mod sys_common;
use cozy_core::rng::Rng;
use cozy_core::wind_system::{NewWindParticle, WindSystem};
use serde_json::{Value, json};
use sys_common::*;

#[test]
fn wind_matches_ts() {
    for (ci, case) in load_golden("wind").iter().enumerate() {
        let input = &case["input"];
        let mut rng = Rng::new(input["seed"].as_u64().unwrap() as u32);
        let mut w = WindSystem::new();
        let outs = case["output"].as_array().unwrap();
        for (oi, op) in input["ops"].as_array().unwrap().iter().enumerate() {
            let mut result = Value::Null;
            match op["op"].as_str().unwrap() {
                "update" => w.update(op["dt"].as_f64().unwrap(), &mut || rng.next_f64()),
                "disable" => w.disable(),
                "enable" => w.enable(),
                "add" => w.add_particle(
                    serde_json::from_value::<NewWindParticle>(op["particle"].clone()).unwrap(),
                ),
                "wind" => {
                    result = serde_json::to_value(
                        w.get_wind_at(op["x"].as_f64().unwrap(), op["y"].as_f64().unwrap()),
                    )
                    .unwrap()
                }
                o => panic!("op {o}"),
            }
            let actual = json!({
                "result": result, "time": w.time, "particles": w.get_particles(),
                "idCounter": w.particle_id_counter, "active": w.active,
            });
            // sin/cos/pow may differ by an ulp between V8 and the native libm.
            assert_close(&actual, &outs[oi], 1e-9, &format!("case {ci} op {oi}"));
        }
    }
}
