mod sys_common;
use cozy_core::rng::Rng;
use cozy_core::time_system::TimeSystem;
use cozy_core::types::Season;
use serde_json::{Value, json};
use sys_common::*;

fn season(s: &str) -> Season {
    serde_json::from_value(json!(s)).unwrap()
}

#[test]
fn time_matches_ts() {
    let cases = load_golden("time");
    assert!(!cases.is_empty());
    for (ci, case) in cases.iter().enumerate() {
        let input = &case["input"];
        let mut rng = Rng::new(input["seed"].as_u64().unwrap() as u32);
        let mut sys: Option<TimeSystem> = None;
        let outs = case["output"].as_array().unwrap();
        for (oi, op) in input["ops"].as_array().unwrap().iter().enumerate() {
            let mut result = Value::Null;
            let mut r = || rng.next_f64();
            match op["op"].as_str().unwrap() {
                "new" => {
                    sys = Some(TimeSystem::new(
                        op["now"].as_f64().unwrap(),
                        op["tz"].as_f64().unwrap(),
                        op["mid"].as_f64().unwrap(),
                        &mut r,
                    ))
                }
                "update" => sys.as_mut().unwrap().update(
                    op["now"].as_f64().unwrap(),
                    op["tz"].as_f64().unwrap(),
                    op["mid"].as_f64().unwrap(),
                    &mut r,
                ),
                "mineRock" => {
                    result = json!(
                        sys.as_mut()
                            .unwrap()
                            .mine_rock(op["id"].as_str().unwrap(), op["now"].as_f64().unwrap())
                    )
                }
                "excavate" => {
                    result =
                        json!(sys.as_mut().unwrap().excavate_fossil(
                            op["id"].as_str().unwrap(),
                            op["now"].as_f64().unwrap()
                        ))
                }
                "advance" => {
                    result = serde_json::to_value(sys.as_mut().unwrap().advance_season_calendar())
                        .unwrap()
                }
                "setCal" => sys.as_mut().unwrap().set_season_calendar(
                    season(op["season"].as_str().unwrap()),
                    op["day"].as_f64().unwrap(),
                ),
                o => panic!("op {o}"),
            }
            let s = sys.as_ref().unwrap();
            let actual = json!({
                "result": result,
                "save": serde_json::to_value(s.save()).unwrap(),
                "timeString": s.get_time_string(),
                "morning": s.is_morning(),
                "evening": s.is_evening(),
                "rocks": s.get_available_rocks().len(),
                "fossils": s.get_available_fossils().len(),
            });
            assert_close(&actual, &outs[oi], 0.0, &format!("case {ci} op {oi} {op}"));
        }
    }
}
