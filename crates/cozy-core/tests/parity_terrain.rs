mod sys_common;
use cozy_core::render_terrain::*;
use cozy_core::rng::Rng;
use serde_json::{Value, json};
use sys_common::*;

#[test]
fn terrain_matches_ts() {
    for (ci, case) in load_golden("terrain").iter().enumerate() {
        let inp = &case["input"];
        let out = &case["output"];
        let mut rng = Rng::new(inp["seed"].as_u64().unwrap() as u32);
        let config: TerrainConfig = serde_json::from_value(inp["config"].clone()).unwrap();
        let mut t = TerrainSystem::new(config, &mut rng);
        assert_close(
            &t.export_terrain(),
            &out["initial"],
            1e-9,
            &format!("case {ci} initial"),
        );
        let steps = out["steps"].as_array().unwrap();
        for (oi, op) in inp["ops"].as_array().unwrap().iter().enumerate() {
            let func = op["func"].as_str().unwrap();
            let args = if op["args"].is_null() {
                json!({})
            } else {
                op["args"].clone()
            };
            let result = if func == "colorsAll" {
                Value::Array(
                    t.get_all_terrain_voxels()
                        .iter()
                        .map(|v| json!(t.get_terrain_color(v)))
                        .collect(),
                )
            } else {
                t.call(func, &args, &mut rng).unwrap()
            };
            let actual = json!({"result": result, "state": t.export_terrain()});
            assert_close(
                &actual,
                &steps[oi],
                1e-9,
                &format!("case {ci} op {oi} {func}"),
            );
        }
    }
}
