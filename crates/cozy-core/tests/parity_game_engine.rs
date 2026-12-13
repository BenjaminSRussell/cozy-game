mod sys_common;
use cozy_core::game_engine::*;
use cozy_core::types::Vector3D;
use serde_json::{Value, json};
use sys_common::*;

fn snap(e: &GameEngineCore) -> Value {
    json!({
        "stats": {
            "fps": e.stats.fps, "deltaTime": e.stats.delta_time, "totalElapsedTime": e.stats.total_elapsed_time,
            "renderedObjects": e.stats.rendered_objects, "memoryUsage": e.stats.memory_usage,
        },
        "isRunning": e.is_running, "lastTimestamp": e.last_timestamp, "frameCount": e.frame_count,
        "fpsUpdateTime": e.fps_update_time, "accumulator": e.accumulator,
        "interpolationAlpha": e.interpolation_alpha, "gameTime": e.get_game_time(),
        "realTimeAtStart": e.real_time_at_start, "pausedTime": e.paused_time,
        "cameraTarget": e.camera_target, "cameraLerpSpeed": e.camera_lerp_speed,
        "terrainSeed": e.terrain_seed,
    })
}

#[test]
fn game_engine_matches_ts() {
    for (ci, case) in load_golden("game_engine").iter().enumerate() {
        let cfg = &case["input"]["config"];
        let config = GameEngineConfig {
            target_fps: cfg["targetFPS"].as_f64().unwrap_or(60.0),
            time_scale: cfg["timeScale"].as_f64().unwrap_or(1.0),
            enable_debug: cfg["enableDebug"].as_bool().unwrap_or(false),
            enable_physics: cfg["enablePhysics"].as_bool().unwrap_or(true),
        };
        let mut e = GameEngineCore::new(Some(config), 0.5);
        let outs = case["output"].as_array().unwrap();
        for (oi, op) in case["input"]["ops"].as_array().unwrap().iter().enumerate() {
            let f = |k: &str| op[k].as_f64().unwrap();
            let name = op["op"].as_str().unwrap();
            let mut result = Value::Null;
            match name {
                "start" => {
                    e.start(f("perf"), f("date"));
                }
                "frame" => {
                    if let Some(b) = e.begin_frame(f("ts")) {
                        for _ in 0..b.steps {
                            e.fixed_update(FIXED_STEP, false);
                        }
                        e.end_frame(f("ts"));
                    }
                }
                "stop" => e.stop(),
                "pause" => e.pause(f("date")),
                "resume" => e.resume(f("date")),
                "camera" => {
                    let t: Vector3D = serde_json::from_value(op["target"].clone()).unwrap();
                    e.set_camera_target(t, f("lerp"));
                }
                "cameraDefault" => {
                    let t: Vector3D = serde_json::from_value(op["target"].clone()).unwrap();
                    e.set_camera_target(t, 0.1);
                }
                "sprites" => {
                    result = Value::Array(
                        op["cases"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|c| {
                                json!(get_crop_sprite_for_stage(
                                    c[0].as_str().unwrap(),
                                    c[1].as_f64().unwrap_or(f64::NAN)
                                ))
                            })
                            .collect(),
                    );
                }
                "seeded" => {
                    let mut r = seeded_random(f("seed"));
                    result = Value::Array((0..8).map(|_| json!(r.next_f64())).collect());
                }
                "terrain" => {
                    e.regenerate_terrain(f("seed"));
                    let tiles = terrain_tiles(e.terrain_seed, f("w"), f("h"));
                    result = Value::Array(
                        tiles
                            .iter()
                            .map(|t| {
                                json!({"id": t.id, "spriteId": t.sprite_id, "position": {"x": t.x, "y": t.y, "z": 0},
                                       "scale": t.scale, "rotation": t.rotation, "opacity": t.opacity})
                            })
                            .collect(),
                    );
                }
                o => panic!("op {o}"),
            }
            let actual = json!({"result": result, "state": snap(&e)});
            let mut expected = outs[oi].clone();
            // terrain op leaves the TS engine's terrainSeed at the op seed too; JSON round trip drops NaN (null) in cases
            if name == "terrain" {
                expected["state"]["terrainSeed"] = json!(f("seed"));
                // TS counts queued tiles in stats.renderedObjects (the renderer glue does that in the port).
                assert_eq!(
                    expected["state"]["stats"]["renderedObjects"]
                        .as_u64()
                        .unwrap() as usize,
                    expected["result"].as_array().unwrap().len()
                );
                expected["state"]["stats"]["renderedObjects"] = json!(0);
            }
            assert_close(
                &actual,
                &expected,
                1e-9,
                &format!("case {ci} op {oi} {name}"),
            );
        }
    }
}
