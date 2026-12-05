mod sys_common;
use cozy_core::render_crop::*;
use cozy_core::rng::Rng;
use serde_json::{Value, json};
use sys_common::*;

#[test]
fn render_crop_matches_ts() {
    let mut rng = Rng::new(0);
    for (ci, case) in load_golden("render_crop").iter().enumerate() {
        let mut c = CropSystem::new(1_700_000_000_000.0);
        let outs = case["output"].as_array().unwrap();
        for (oi, op) in case["input"]["ops"].as_array().unwrap().iter().enumerate() {
            let a = |k: &str| op[k].clone();
            let (func, args) = match op["op"].as_str().unwrap() {
                "plant" => (
                    "plantCrop",
                    json!({"x": a("x"), "y": a("y"), "cropType": a("type")}),
                ),
                "update" => (
                    "updateCrops",
                    json!({"deltaTime": a("dt"), "season": a("season")}),
                ),
                "water" => (
                    "waterCrop",
                    json!({"x": a("x"), "y": a("y"), "amount": a("amount")}),
                ),
                "harvest" => ("harvestCrop", json!({"x": a("x"), "y": a("y")})),
                "wither" => ("witherOnSeasonAdvance", json!({"season": a("season")})),
                "at" => ("getCropAt", json!({"x": a("x"), "y": a("y")})),
                "stats" => ("getCropStats", json!({})),
                "colors" => ("colors", json!({})),
                "roundtrip" => ("roundtrip", json!({})),
                o => panic!("op {o}"),
            };
            let result = match func {
                "colors" => Value::Array(
                    c.get_all_crops()
                        .iter()
                        .map(|k| json!(c.get_crop_color(k)))
                        .collect(),
                ),
                "roundtrip" => {
                    let e = c.export_crops();
                    c.import_crops(e);
                    Value::Null
                }
                _ => c.call(func, &args, &mut rng).unwrap(),
            };
            let actual = json!({"result": result, "state": c.snapshot()});
            assert_close(
                &actual,
                &outs[oi],
                1e-9,
                &format!("case {ci} op {oi} {func}"),
            );
        }
    }
}
