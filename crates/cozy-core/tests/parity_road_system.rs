mod sys_common;
use cozy_core::road_system::*;
use cozy_core::types::{Road, RoadGrade, Vector2D};
use serde_json::{Value, json};
use sys_common::*;

#[test]
fn road_system_matches_ts() {
    for (ci, case) in load_golden("road_system").iter().enumerate() {
        let inp = &case["input"];
        let out = &case["output"];
        let tiles: Vec<RoadPlacementTile> = if inp["tiles"].is_null() {
            vec![]
        } else {
            serde_json::from_value(inp["tiles"].clone()).unwrap()
        };
        let mut roads: Vec<Road> = vec![];
        for (si, p) in inp["placements"].as_array().unwrap().iter().enumerate() {
            let pos: Vector2D = serde_json::from_value(p["position"].clone()).unwrap();
            let grade: RoadGrade = serde_json::from_value(p["grade"].clone()).unwrap();
            let world = RoadPlacementWorld {
                tiles: tiles.clone(),
                roads: roads.clone(),
            };
            let r = build_road(pos, grade, &world);
            if r.success {
                roads = r.roads.clone().unwrap();
            }
            let actual = json!({"result": r, "roads": roads});
            assert_close(
                &actual,
                &out["steps"][si],
                0.0,
                &format!("case {ci} step {si}"),
            );
        }
        let zeroed: Vec<Road> = roads
            .iter()
            .map(|r| Road {
                connections: 0,
                ..r.clone()
            })
            .collect();
        assert_close(
            &json!(refresh_all_connections(&zeroed)),
            &out["refreshed"],
            0.0,
            "refreshed",
        );
        let calc: Vec<Value> = roads
            .iter()
            .map(|r| json!(calculate_connections(r, &roads)))
            .collect();
        assert_close(&Value::Array(calc), &out["calc"], 0.0, "calc");
    }
}
