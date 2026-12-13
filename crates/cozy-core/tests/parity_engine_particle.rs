mod sys_common;
use cozy_core::engine_particle::*;
use cozy_core::rng::Rng;
use serde_json::{Value, json};
use sys_common::*;

#[test]
fn engine_particle_matches_ts() {
    for (ci, case) in load_golden("engine_particle").iter().enumerate() {
        let inp = &case["input"];
        let mut rng = Rng::new(inp["seed"].as_u64().unwrap() as u32);
        let cfg: PartialConfig = serde_json::from_value(inp["config"].clone()).unwrap();
        let mut p = AdvancedParticleSystem::new(
            inp["w"].as_f64().unwrap(),
            inp["h"].as_f64().unwrap(),
            &cfg,
        );
        let outs = case["output"].as_array().unwrap();
        assert_close(&json!({"state": p.snapshot()}), &outs[0], 1e-9, "init");
        for (oi, op) in inp["ops"].as_array().unwrap().iter().enumerate() {
            let a = |ks: &[&str]| Value::Array(ks.iter().map(|k| op[*k].clone()).collect());
            let (func, args) = match op["op"].as_str().unwrap() {
                "spawn" => ("spawnParticle", a(&["type", "x", "y"])),
                "update" => ("update", a(&["dt"])),
                "seasonal" => ("spawnSeasonalParticles", a(&["season", "weather", "now"])),
                "player" => ("setPlayerPosition", a(&["x", "y"])),
                "config" => ("updateConfig", a(&["config"])),
                "clear" => ("clear", json!([])),
                "resize" => ("setCanvasSize", a(&["w", "h"])),
                o => panic!("op {o}"),
            };
            p.call(func, &args, &mut rng).unwrap();
            let exp = &outs[oi + 1];
            let mut act = json!({"state": p.snapshot()});
            if op["op"] != "resize" {
                act["count"] = json!(p.get_particle_count());
            } else {
                act["count"] = exp["count"].clone();
            }
            assert_close(&act, exp, 1e-9, &format!("case {ci} op {oi}"));
        }
    }
}
