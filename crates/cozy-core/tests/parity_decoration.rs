mod sys_common;
use cozy_core::render_decoration::*;
use cozy_core::rng::Rng;
use serde_json::{Value, json};
use sys_common::*;

#[test]
fn decoration_matches_ts() {
    for (ci, case) in load_golden("decoration").iter().enumerate() {
        let inp = &case["input"];
        let out = &case["output"];
        let mut rng = Rng::new(inp["seed"].as_u64().unwrap() as u32);
        let mut d = DecorationSystem::new(&mut rng);
        assert_close(
            &json!(d.export_decorations()),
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
                    d.get_all_decorations()
                        .iter()
                        .map(|v| d.get_decoration_color(v).map_or(Value::Null, |c| json!(c)))
                        .collect(),
                )
            } else {
                d.call(func, &args, &mut rng).unwrap()
            };
            let actual = json!({"result": result, "state": d.get_all_decorations()});
            assert_close(
                &actual,
                &steps[oi],
                1e-9,
                &format!("case {ci} op {oi} {func}"),
            );
        }
    }
}
