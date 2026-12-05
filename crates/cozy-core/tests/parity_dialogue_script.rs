mod sys_common;
use cozy_core::dialogue_script::*;
use serde_json::{Value, json};
use sys_common::*;

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

#[test]
fn dialogue_script_matches_ts() {
    let cases = load_golden("dialogue_script");
    assert!(cases.len() > 300);
    for (i, case) in cases.iter().enumerate() {
        let a = &case["input"];
        let actual = match a["fn"].as_str().unwrap() {
            "expression" => json!(dialogue_expression(a["value"].as_str())),
            "chars" => json!(dialogue_chars_for_elapsed(n(&a["elapsedMs"]))),
            "reveal" => json!(revealed_dialogue_text(
                a["line"].as_str().unwrap(),
                n(&a["typed"]),
                a["reducedMotion"].as_bool().unwrap()
            )),
            "label" => json!(dialogue_option_label(
                n(&a["index"]),
                a["label"].as_str().unwrap()
            )),
            "press" => serde_json::to_value(dialogue_press_result(
                n(&a["revealed"]),
                n(&a["lineLength"]),
                a["hasOptions"].as_bool().unwrap(),
            ))
            .unwrap(),
            "next" => json!(next_typed_count(
                n(&a["current"]),
                n(&a["elapsedCount"]),
                n(&a["lineLength"])
            )),
            f => panic!("fn {f}"),
        };
        assert_close(&actual, &case["output"], 0.0, &format!("case {i}"));
    }
}
