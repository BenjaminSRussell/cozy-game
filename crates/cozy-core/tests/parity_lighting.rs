mod sys_common;
use cozy_core::lighting_system::*;
use cozy_core::rng::Rng;
use cozy_core::types::Season;
use serde_json::{Value, json};
use sys_common::*;

fn season(s: &str) -> Season {
    serde_json::from_value(json!(s)).unwrap()
}

fn snapshot(s: &DynamicLightingSystem, result: Value, full: bool) -> Value {
    let mut state = serde_json::to_value(s).unwrap();
    state.as_object_mut().unwrap().remove("shadowCasters"); // a JS Map serializes as {}
    let mut v = json!({ "result": result, "state": state, "clouds": s.get_clouds() });
    if full {
        let (sun, moon) = s.get_sun_moon_visibility();
        v["stars"] = json!(s.get_stars().len());
        v["vis"] = json!({"sunVisible": sun, "moonVisible": moon});
        v["casters"] = json!(s.get_shadow_casters());
    }
    v
}

#[test]
fn lighting_matches_ts() {
    for (ci, case) in load_golden("lighting").iter().enumerate() {
        let input = &case["input"];
        let out = &case["output"];
        if let Some(m) = input.get("ambient") {
            assert_close(
                &serde_json::to_value(get_ambient_color(m.as_f64().unwrap())).unwrap(),
                out,
                1e-12,
                &format!("ambient {ci}"),
            );
            continue;
        }
        if let Some(w) = input.get("lights") {
            let world: LightPlacementWorld = serde_json::from_value(w.clone()).unwrap();
            assert_close(
                &json!(placed_light_sources(Some(&world))),
                out,
                0.0,
                "lights",
            );
            continue;
        }
        let mut rng = Rng::new(input["seed"].as_u64().unwrap() as u32);
        let mut s = DynamicLightingSystem::new(&mut || rng.next_f64());
        let outs = out.as_array().unwrap();
        let lightning_only = outs[0].get("state").is_none();
        if !lightning_only {
            let mut expect0 = outs[0].clone();
            expect0["state"]
                .as_object_mut()
                .unwrap()
                .remove("shadowCasters");
            assert_close(
                &snapshot(&s, Value::Null, false),
                &expect0,
                1e-9,
                &format!("case {ci} init"),
            );
        }
        let off = 1;
        for (oi, op) in input["ops"].as_array().unwrap().iter().enumerate() {
            let f = |k: &str| op[k].as_f64().unwrap_or(0.0);
            let mut result = Value::Null;
            match op["op"].as_str().unwrap() {
                "update" => s.update(f("dt"), f("now")),
                "setTime" => s.set_time(f("hour"), f("minute")),
                "setSeason" => s.set_season(season(op["season"].as_str().unwrap())),
                "speed" => s.set_time_speed(f("speed")),
                "addCaster" => {
                    s.add_shadow_caster(serde_json::from_value(op["caster"].clone()).unwrap())
                }
                "removeCaster" => s.remove_shadow_caster(op["id"].as_str().unwrap()),
                "shadow" => result = json!(s.calculate_shadow(f("x"), f("y"), f("height"))),
                "point" => result = json!(s.calculate_point_lighting()),
                "weather" => {
                    result = json!(DynamicLightingSystem::get_weather_lighting_modification(
                        op["weather"].as_str().unwrap()
                    ))
                }
                "lightning" => {
                    result = json!(DynamicLightingSystem::create_lightning(
                        &mut || rng.next_f64()
                    ))
                }
                o => panic!("op {o}"),
            }
            let expect = &outs[oi + off];
            if lightning_only {
                assert_close(
                    &json!({ "result": result }),
                    expect,
                    1e-9,
                    &format!("case {ci} op {oi}"),
                );
            } else {
                let mut e = expect.clone();
                e["state"].as_object_mut().unwrap().remove("shadowCasters");
                assert_close(
                    &snapshot(&s, result, true),
                    &e,
                    1e-9,
                    &format!("case {ci} op {oi} {op}"),
                );
            }
        }
    }
}
