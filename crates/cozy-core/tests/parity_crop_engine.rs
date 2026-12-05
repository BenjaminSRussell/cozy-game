mod sys_common;
use cozy_core::crop_system::*;
use cozy_core::rng::Rng;
use serde_json::json;
use sys_common::*;

#[test]
fn engine_crop_matches_ts() {
    for (ci, case) in load_golden("crop_engine").iter().enumerate() {
        let i = &case["input"];
        let f = |k: &str| i[k].as_f64().unwrap_or(0.0);
        let crop = i["crop"].as_str().unwrap();
        let actual = match i["op"].as_str().unwrap() {
            "stage" => json!(get_growth_stage(crop, f("days"))),
            "personality" => json!(get_crop_personality(crop)),
            "season" => json!(get_seasonal_growth_modifier(
                crop,
                i["season"].as_str().unwrap()
            )),
            "anim" => json!(calculate_animation(
                crop,
                f("days"),
                f("health"),
                f("water"),
                f("time")
            )),
            "particles" => {
                let mut rng = Rng::new(f("seed") as u32);
                let mut all = Vec::new();
                for _ in 0..60 {
                    all.extend(generate_crop_particles(
                        crop,
                        f("days"),
                        90.0,
                        90.0,
                        f("x"),
                        f("y"),
                        &mut || rng.next_f64(),
                    ));
                }
                json!(all)
            }
            o => panic!("op {o}"),
        };
        assert_close(&actual, &case["output"], 1e-9, &format!("case {ci} {i}"));
    }
}
