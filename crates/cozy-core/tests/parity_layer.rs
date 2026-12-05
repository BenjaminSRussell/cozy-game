mod sys_common;
use cozy_core::render_layer::*;
use cozy_core::rng::Rng;
use serde_json::{Value, json};
use sys_common::*;

fn snap(s: &LayerSystem) -> Value {
    json!({
        "layers": s.get_all_layers().iter().map(|l| l.to_json()).collect::<Vec<_>>(),
        "order": s.render_order,
    })
}

#[test]
fn layer_matches_ts() {
    for (ci, case) in load_golden("layer").iter().enumerate() {
        let mut rng = Rng::new(0);
        let mut s = LayerSystem::new();
        let out = &case["output"];
        assert_close(
            &snap(&s),
            &out["initial"],
            1e-9,
            &format!("case {ci} initial"),
        );
        let mut cam = json!({"position": {"x": 0, "y": 0}, "zoom": 1, "rotation": 0, "viewport": {"x": 800, "y": 600}});
        let steps = out["steps"].as_array().unwrap();
        for (oi, op) in case["input"]["ops"].as_array().unwrap().iter().enumerate() {
            let func = op["func"].as_str().unwrap();
            let mut args = if op["args"].is_null() {
                json!({})
            } else {
                op["args"].clone()
            };
            let result = match func {
                "setCamera" => {
                    cam["position"] = args["position"].clone();
                    cam["zoom"] = args["zoom"].clone();
                    cam["rotation"] = args["rotation"].clone();
                    Value::Null
                }
                "renderPlan" | "layer.getVisibleObjects" => {
                    args["camera"] = cam.clone();
                    let r = s.call(func, &args, &mut rng).unwrap();
                    if func == "renderPlan" {
                        let mut draws = vec![];
                        for p in r.as_array().unwrap() {
                            for b in p["batches"].as_array().unwrap() {
                                for o in b["objects"].as_array().unwrap() {
                                    draws.push(json!({"x": o["x"], "y": o["y"], "w": o["width"], "h": o["height"]}));
                                }
                            }
                        }
                        Value::Array(draws)
                    } else {
                        Value::Array(
                            r.as_array()
                                .unwrap()
                                .iter()
                                .map(|o| o["id"].clone())
                                .collect(),
                        )
                    }
                }
                _ => match s.call(func, &args, &mut rng) {
                    Ok(v) => v,
                    Err(e) => json!({"error": e}),
                },
            };
            let actual = json!({"result": result, "state": snap(&s)});
            assert_close(
                &actual,
                &steps[oi],
                1e-9,
                &format!("case {ci} op {oi} {func}"),
            );
        }
    }
}
