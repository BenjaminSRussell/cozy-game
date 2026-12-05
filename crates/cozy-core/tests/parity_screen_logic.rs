mod sys_common;
use cozy_core::screen_logic::*;
use serde_json::{Value, json};
use sys_common::*;

/// JSON has no NaN: the generators write it as `null`.
fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

fn walk(input: &Value) -> Value {
    let world: FootprintWorld = serde_json::from_value(input["world"].clone()).unwrap();
    let blocks = movement_blocks(&world);
    let bounds = MovementBounds {
        min_x: 0.0,
        min_y: 0.0,
        max_x: 40.0,
        max_y: 40.0,
    };
    let mut pos: Position3 = serde_json::from_value(input["start"].clone()).unwrap();
    let mut vel = PlayerVelocity::default();
    let mut out = Vec::new();
    for f in input["frames"].as_array().unwrap() {
        let mut keys = MovementKeys::default();
        for k in f["keys"].as_array().unwrap() {
            let code = k.as_str().unwrap();
            let mut one = serde_json::Map::new();
            one.insert(code.to_string(), json!(true));
            let held: MovementKeys = serde_json::from_value(Value::Object(one)).unwrap();
            keys.key_w |= held.key_w;
            keys.key_a |= held.key_a;
            keys.key_s |= held.key_s;
            keys.key_d |= held.key_d;
            keys.arrow_up |= held.arrow_up;
            keys.arrow_down |= held.arrow_down;
            keys.arrow_left |= held.arrow_left;
            keys.arrow_right |= held.arrow_right;
        }
        vel.exhausted = f["exhausted"].as_bool().unwrap();
        let tick = MoveTickInput {
            velocity: vel,
            keys,
            stick: serde_json::from_value(f["stick"].clone()).unwrap(),
            position: pos,
            dt: n(&f["dt"]),
        };
        let r = move_tick(&tick, &blocks, &bounds);
        vel.vx = r.vx;
        vel.vy = r.vy;
        pos = Position3 {
            x: r.x,
            y: r.y,
            z: r.z,
        };
        out.push(serde_json::to_value(r).unwrap());
    }
    Value::Array(out)
}

fn run(input: &Value) -> Value {
    match input["fn"].as_str().unwrap() {
        "walk" => walk(input),
        "stamina" => {
            serde_json::to_value(stamina_gauge_view(n(&input["current"]), n(&input["max"])))
                .unwrap()
        }
        "clock" => serde_json::to_value(clock_hud_view(
            input["season"].as_str().unwrap(),
            n(&input["dayTime"]),
            n(&input["day"]),
            n(&input["coins"]),
        ))
        .unwrap(),
        "hotbarLayout" => {
            let items: Vec<Option<HotbarSlotItem>> =
                serde_json::from_value(input["items"].clone()).unwrap();
            serde_json::to_value(hotbar_layout(&items, n(&input["selected"]))).unwrap()
        }
        "hotbarItems" => {
            let player: HotbarPlayer = serde_json::from_value(input["player"].clone()).unwrap();
            serde_json::to_value(hotbar_items_from_player(&player)).unwrap()
        }
        "slotFromKey" => json!(hotbar_slot_from_key(
            input["code"].as_str().unwrap(),
            input["key"].as_str()
        )),
        "wheelDelta" => json!(hotbar_wheel_delta(n(&input["deltaY"]))),
        "cycle" => json!(cycle_hotbar_slot(n(&input["current"]), n(&input["delta"]))),
        "select" => json!(select_hotbar_slot(n(&input["index"]))),
        "footstep" => {
            let q: FootstepQuery = serde_json::from_value(input["query"].clone()).unwrap();
            serde_json::to_value(footstep_surface_at(&q)).unwrap()
        }
        f => panic!("fn {f}"),
    }
}

#[test]
fn screen_logic_matches_ts() {
    let cases = load_golden("screen_logic");
    assert!(cases.len() > 300);
    for (i, case) in cases.iter().enumerate() {
        let actual = run(&case["input"]);
        let name = case["input"]["fn"].as_str().unwrap();
        assert_close(
            &actual,
            &case["output"],
            1e-9,
            &format!("case {i} ({name})"),
        );
    }
}
