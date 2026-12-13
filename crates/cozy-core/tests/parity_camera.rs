mod sys_common;
use cozy_core::camera_system::*;
use serde_json::{Value, json};
use sys_common::*;

fn v(p: &Value) -> Vec2 {
    Vec2::new(p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap())
}
fn ov(p: &Value) -> Option<Vec2> {
    if p.is_null() { None } else { Some(v(p)) }
}
fn j(p: Vec2) -> Value {
    json!({"x": p.x, "y": p.y})
}

fn snap(c: &CameraSystem) -> Value {
    let (wmin, wmax) = c.get_world_bounds();
    let finite = |n: f64| if n.is_finite() { json!(n) } else { Value::Null };
    json!({
        "position": j(c.position), "zoom": c.zoom, "rotation": c.rotation, "targetPosition": j(c.target_position),
        "targetZoom": c.target_zoom, "shakeOffset": j(c.shake_offset),
        "shake": c.shake.map(|s| json!({"intensity": s.intensity, "duration": s.duration, "frequency": s.frequency, "currentTime": s.current_time})),
        "bounds": {"min": {"x": finite(c.bounds.min.x), "y": finite(c.bounds.min.y)}, "max": {"x": finite(c.bounds.max.x), "y": finite(c.bounds.max.y)}, "enabled": c.bounds.enabled},
        "world": {"min": j(wmin), "max": j(wmax)}, "matrix": c.get_matrix(),
    })
}

#[test]
fn camera_matches_ts() {
    for (ci, case) in load_golden("camera").iter().enumerate() {
        let mut c = CameraSystem::new(800.0, 600.0);
        let outs = case["output"].as_array().unwrap();
        for (oi, op) in case["input"]["ops"].as_array().unwrap().iter().enumerate() {
            let mut result = Value::Null;
            let f = |k: &str| op[k].as_f64().unwrap();
            match op["op"].as_str().unwrap() {
                "update" => c.update(f("dt")),
                "moveTo" => c.move_to(v(&op["p"])),
                "moveBy" => c.move_by(v(&op["p"])),
                "setPosition" => c.set_position(v(&op["p"])),
                "zoomTo" => c.zoom_to(f("v")),
                "zoomBy" => c.zoom_by(f("v")),
                "setZoom" => c.set_zoom(f("v")),
                "rotateTo" => c.rotate_to(f("v")),
                "rotateBy" => c.rotate_by(f("v")),
                "shake" => c.start_shake(f("i"), f("d"), f("f")),
                "follow" => c.follow_player(
                    v(&op["p"]),
                    serde_json::from_value(op["farm"].clone()).unwrap(),
                ),
                "bounds" => c.set_bounds(CameraBounds {
                    min: v(&op["min"]),
                    max: v(&op["max"]),
                    enabled: true,
                }),
                "resize" => c.resize(f("w"), f("h")),
                "w2s" => result = j(c.world_to_screen(v(&op["p"]))),
                "s2w" => result = j(c.screen_to_world(v(&op["p"]))),
                "cull" => {
                    let objs = op["objects"].as_array().unwrap();
                    let list: Vec<CullObject> = objs
                        .iter()
                        .map(|o| CullObject {
                            position: v(&o["position"]),
                            size: v(&o["size"]),
                            scale: ov(&o["scale"]),
                            visible: o["visible"].as_bool(),
                        })
                        .collect();
                    let r = c.cull_objects(&list, f("padding"));
                    let ids = |idx: &[usize]| {
                        idx.iter()
                            .map(|i| objs[*i]["id"].clone())
                            .collect::<Vec<_>>()
                    };
                    result = json!({"visible": ids(&r.visible), "culled": ids(&r.culled), "ratio": r.culling_ratio});
                }
                o => panic!("op {o}"),
            }
            let actual = json!({"result": result, "state": snap(&c)});
            assert_close(&actual, &outs[oi], 1e-9, &format!("case {ci} op {oi}"));
        }
    }
}
