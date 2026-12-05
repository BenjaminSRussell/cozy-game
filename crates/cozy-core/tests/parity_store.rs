mod sys_common;
use cozy_core::rng::Rng;
use cozy_core::store::{Action, GameState, Query, create_tool};
use cozy_core::types::{ToolTier, ToolType};
use serde_json::{Value, json};
use sys_common::*;

/// Replay the seeded action sequences recorded from the real zustand store and compare the full
/// store snapshot, the action result and the console.log lines after every step.
#[test]
fn store_matches_ts() {
    let cases = load_golden("store");
    assert!(!cases.is_empty());
    let mut steps_checked = 0usize;
    for (ci, case) in cases.iter().enumerate() {
        let input = &case["input"];
        let outs = case["output"].as_array().unwrap();
        let ops = input["ops"].as_array().unwrap();
        assert_eq!(ops.len(), outs.len(), "case {ci}: op/output count");
        let mut state = GameState {
            rng: Rng::new(input["seed"].as_u64().unwrap() as u32),
            ..Default::default()
        };
        // Match the TS harness: settings, vehicle counter and world start from the store defaults.
        for (oi, op) in ops.iter().enumerate() {
            let ctx = format!("case {ci} step {oi} op {op}");
            let ty = op["type"].as_str().unwrap();
            let expected = &outs[oi];
            if ty == "createTool" {
                let mut tools = vec![];
                for t in ["hoe", "axe", "pickaxe", "watering_can", "scythe"] {
                    for tier in ["wood", "stone", "iron", "gold", "diamond"] {
                        let tt: ToolType = serde_json::from_value(json!(t)).unwrap();
                        let tr: ToolTier = serde_json::from_value(json!(tier)).unwrap();
                        tools.push(serde_json::to_value(create_tool(tt, tr)).unwrap());
                    }
                }
                assert_close(&Value::Array(tools), &expected["result"], 0.0, &ctx);
                continue;
            }
            let result = if let Some(q) = ty.strip_prefix("q:") {
                let mut query = op.clone();
                query["type"] = json!(q);
                state.query(
                    serde_json::from_value::<Query>(query).unwrap_or_else(|e| panic!("{ctx}: {e}")),
                )
            } else {
                let action: Action =
                    serde_json::from_value(op.clone()).unwrap_or_else(|e| panic!("{ctx}: {e}"));
                state.dispatch(action)
            };
            let log = state.take_log();
            if ty.starts_with("q:") || expected["state"].is_null() {
                // getters have no state; the snapshot is the unchanged previous one
            } else {
                assert_close(
                    &state.snapshot(),
                    &expected["state"],
                    0.0,
                    &format!("{ctx} state"),
                );
            }
            assert_close(&result, &expected["result"], 0.0, &format!("{ctx} result"));
            assert_eq!(json!(log), expected["log"], "{ctx} log");
            steps_checked += 1;
        }
    }
    assert!(steps_checked > 1000, "only {steps_checked} steps replayed");
}
