mod sys_common;
use cozy_core::render_particle::*;
use cozy_core::rng::Rng;
use serde_json::json;
use sys_common::*;

#[test]
fn render_particle_matches_ts() {
    for (ci, case) in load_golden("render_particle").iter().enumerate() {
        let mut rng = Rng::new(case["input"]["seed"].as_u64().unwrap() as u32);
        let mut p = ParticleSystem::default();
        let outs = case["output"].as_array().unwrap();
        for (oi, op) in case["input"]["ops"].as_array().unwrap().iter().enumerate() {
            let args = json!([op["dt"], op["season"], op["wind"], op["player"]]);
            let buf = p.call("update", &args, &mut rng).unwrap();
            let mut snap = p.snapshot();
            snap["buffer"] = buf;
            let exp = &outs[oi]["state"];
            assert_close(&snap, exp, 0.0, &format!("case {ci} step {oi}"));
        }
    }
}
