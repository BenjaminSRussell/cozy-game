mod sys_common;
use cozy_core::render_mining::*;
use cozy_core::rng::Rng;
use serde_json::{Value, json};
use sys_common::*;

#[test]
fn mining_matches_ts() {
    for (ci, case) in load_golden("mining").iter().enumerate() {
        let mut rng = Rng::new(case["input"]["seed"].as_u64().unwrap() as u32);
        let mut m = MiningSystem::new(&mut rng);
        let outs = case["output"].as_array().unwrap();
        assert_close(
            &json!({"result": Value::Null, "state": m.snapshot()}),
            &outs[0],
            1e-9,
            &format!("case {ci} init"),
        );
        for (oi, op) in case["input"]["ops"].as_array().unwrap().iter().enumerate() {
            let n = |k: &str| op[k].clone();
            let opt = |k: &str| {
                if op[k].is_null() {
                    vec![]
                } else {
                    vec![op[k].clone()]
                }
            };
            let mut ret = Value::Null;
            let xyz = || vec![n("x"), n("y"), n("depth")];
            match op["op"].as_str().unwrap() {
                "createOreDeposit" => {
                    let mut a = xyz();
                    a.extend(opt("oreType"));
                    ret = m
                        .call("createOreDeposit", &Value::Array(a), &mut rng)
                        .unwrap();
                }
                "createMineEntrance" => {
                    let mut a = vec![n("x"), n("y")];
                    a.extend(opt("depth"));
                    ret = m
                        .call("createMineEntrance", &Value::Array(a), &mut rng)
                        .unwrap();
                }
                "mineOre" => {
                    let mut a = xyz();
                    a.extend(opt("power"));
                    ret = m.call("mineOre", &Value::Array(a), &mut rng).unwrap();
                }
                "getOreAt" => ret = m.call("getOreAt", &Value::Array(xyz()), &mut rng).unwrap(),
                "surface" => ret = m.call("getSurfaceOres", &json!([]), &mut rng).unwrap(),
                "underground" => ret = m.call("getUndergroundOres", &json!([]), &mut rng).unwrap(),
                "colors" => {
                    let ore = m.call("getOreAt", &Value::Array(xyz()), &mut rng).unwrap();
                    if !ore.is_null() {
                        let a = m
                            .call("getOreColor", &json!([ore.clone()]), &mut rng)
                            .unwrap();
                        let b = m.call("getOreGlowColor", &json!([ore]), &mut rng).unwrap();
                        ret = json!([a, b]);
                    }
                }
                "stats" => ret = m.call("getMiningStats", &json!([]), &mut rng).unwrap(),
                "export" => ret = m.call("exportMiningData", &json!([]), &mut rng).unwrap(),
                "reimport" => {
                    let d = m.call("exportMiningData", &json!([]), &mut rng).unwrap();
                    m.call("importMiningData", &json!([d]), &mut rng).unwrap();
                }
                "dispose" => {
                    m.call("dispose", &json!([]), &mut rng).unwrap();
                }
                o => panic!("op {o}"),
            }
            let actual = json!({"result": ret, "state": m.snapshot()});
            assert_close(&actual, &outs[oi + 1], 1e-9, &format!("case {ci} op {oi}"));
        }
    }
}
