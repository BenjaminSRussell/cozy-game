mod sys_common;
use cozy_core::tile_map::*;
use cozy_core::types::{Building, Vector2D};
use serde_json::{Value, json};
use sys_common::*;

fn snapshot(m: &TileMap, result: Value) -> Value {
    json!({ "result": result, "tiles": m.get_all_tiles(), "collision": m.collision_matrix })
}

#[test]
fn tilemap_matches_ts() {
    for (ci, case) in load_golden("tilemap").iter().enumerate() {
        let input = &case["input"];
        let out = &case["output"];
        if input.get("iso").is_some() {
            let (w, h) = (input["w"].as_f64().unwrap(), input["h"].as_f64().unwrap());
            let (gx, gy) = (input["gx"].as_f64().unwrap(), input["gy"].as_f64().unwrap());
            let (sx, sy) = grid_to_screen(gx, gy, w, h);
            let p = input["probe"].as_array().unwrap();
            let (cx, cy) = screen_to_grid(p[0].as_f64().unwrap(), p[1].as_f64().unwrap(), w, h);
            let actual = json!({"screen": {"x": sx, "y": sy}, "grid": {"gridX": cx, "gridY": cy}});
            assert_close(&actual, out, 0.0, &format!("iso {ci}"));
            continue;
        }
        let cfg: TileMapConfig = serde_json::from_value(input["config"].clone()).unwrap();
        let mut m = TileMap::new(cfg);
        let outs = out.as_array().unwrap();
        // elevation uses sin(): allow 1e-9 (tile types are checked through exact string equality anyway)
        assert_close(
            &snapshot(&m, Value::Null),
            &outs[0],
            1e-9,
            &format!("case {ci} init"),
        );
        for (oi, op) in input["ops"].as_array().unwrap().iter().enumerate() {
            let (x, y) = (
                op["x"].as_f64().unwrap_or(0.0),
                op["y"].as_f64().unwrap_or(0.0),
            );
            let mut result = Value::Null;
            match op["op"].as_str().unwrap() {
                "setTile" => m.set_tile(x, y, serde_json::from_value(op["patch"].clone()).unwrap()),
                "placeBuilding" => {
                    let b: Building = serde_json::from_value(op["building"].clone()).unwrap();
                    result = json!(m.place_building(x, y, b));
                }
                "placeCrop" => result = json!(m.place_crop(x, y, op["crop"].as_str().unwrap())),
                "walkable" => result = json!([m.is_walkable(x, y), m.is_tile_walkable(x, y)]),
                "range" => result = json!(m.get_tiles_in_range(x, y, op["r"].as_f64().unwrap())),
                "getTile" => result = json!(m.get_tile(x, y)),
                "toWorld" => result = json!(m.tile_to_world_position(m.get_tile(x, y).unwrap())),
                "toTile" => result = json!(m.world_to_tile_position(Vector2D { x, y })),
                o => panic!("op {o}"),
            }
            assert_close(
                &snapshot(&m, result),
                &outs[oi + 1],
                1e-9,
                &format!("case {ci} op {oi} {op}"),
            );
        }
    }
}
