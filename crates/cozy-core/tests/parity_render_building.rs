mod sys_common;
use cozy_core::render_building::*;
use cozy_core::rng::Rng;
use serde_json::{Value, json};
use sys_common::*;

#[test]
fn render_building_matches_ts() {
    for (ci, case) in load_golden("render_building").iter().enumerate() {
        let inp = &case["input"];
        let mut rng = Rng::new(inp["seed"].as_u64().unwrap() as u32);
        let mut b = BuildingSystem::new();
        let outs = case["output"].as_array().unwrap();
        for (oi, op) in inp["ops"].as_array().unwrap().iter().enumerate() {
            let a = |k: &str| op[k].clone();
            let xy = json!({"x": a("x"), "y": a("y")});
            let with = |k: &str, v: Value| {
                let mut m = xy.clone();
                m[k] = v;
                m["nowMs"] = json!(1_700_000_000_000.0);
                m
            };
            let (func, args) = match op["op"].as_str().unwrap() {
                "place" => (
                    "placeBuilding",
                    json!({"x": a("x"), "y": a("y"), "buildingType": a("type"), "level": a("level")}),
                ),
                "upgrade" => ("upgradeBuilding", xy.clone()),
                "customize" => ("customizeBuilding", with("customization", a("c"))),
                "furniture" => ("addFurniture", with("furniture", a("item"))),
                "decoration" => ("addDecoration", with("decoration", a("item"))),
                "at" => ("getBuildingAt", xy.clone()),
                "blocked" => ("isPositionBlocked", xy.clone()),
                "resources" => ("resources", json!({})),
                "colors" => ("colors", json!({})),
                "footprint" => ("footprint", json!({})),
                "stats" => ("getBuildingStats", json!({})),
                "types" => ("getAvailableBuildingTypes", json!({})),
                "roundtrip" => ("roundtrip", json!({})),
                o => panic!("op {o}"),
            };
            let result = match func {
                "resources" => {
                    let t = op["type"].as_str().unwrap();
                    let have: Resources = serde_json::from_value(a("have")).unwrap();
                    json!([
                        b.get_resource_string(t),
                        b.get_building_resources(t),
                        b.can_afford_building(t, &have)
                    ])
                }
                "colors" => Value::Array(
                    b.get_all_buildings()
                        .iter()
                        .map(|k| {
                            json!(
                                ["primary", "secondary", "roof", "door"]
                                    .map(|f| b.get_building_color(k, f))
                            )
                        })
                        .collect(),
                ),
                "footprint" => Value::Array(
                    b.get_all_buildings()
                        .iter()
                        .map(|k| json!(b.get_building_footprint(k)))
                        .collect(),
                ),
                "roundtrip" => {
                    let e = b.export_buildings();
                    b.import_buildings(e);
                    Value::Null
                }
                _ => b.call(func, &args, &mut rng).unwrap(),
            };
            let actual = json!({"result": result, "state": b.snapshot()});
            assert_close(
                &actual,
                &outs[oi],
                1e-9,
                &format!("case {ci} op {oi} {func}"),
            );
        }
    }
}
