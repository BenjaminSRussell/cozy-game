//! Shared helpers for the `sys` agent's parity tests.
#![allow(dead_code)]
use serde_json::Value;

pub fn load_golden(name: &str) -> Vec<Value> {
    let p = format!(
        "{}/../../parity/golden/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {p}: {e}"));
    let v: Value = serde_json::from_str(&text).unwrap();
    v.as_array().unwrap().clone()
}

/// Structural comparison; numbers equal exactly or within `tol` (absolute or relative).
pub fn json_close(a: &Value, b: &Value, tol: f64, path: &str) -> Result<(), String> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            if x == y || (x - y).abs() <= tol || (x - y).abs() <= tol * x.abs().max(y.abs()) {
                Ok(())
            } else {
                Err(format!("{path}: {x} != {y}"))
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                return Err(format!("{path}: array len {} != {}", x.len(), y.len()));
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                json_close(p, q, tol, &format!("{path}[{i}]"))?;
            }
            Ok(())
        }
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys()) {
                match (x.get(k), y.get(k)) {
                    (Some(p), Some(q)) => json_close(p, q, tol, &format!("{path}.{k}"))?,
                    (None, Some(Value::Null)) | (Some(Value::Null), None) => {}
                    _ => return Err(format!("{path}.{k}: key present on one side only")),
                }
            }
            Ok(())
        }
        _ => {
            if a == b {
                Ok(())
            } else {
                Err(format!("{path}: {a} != {b}"))
            }
        }
    }
}

pub fn assert_close(actual: &Value, expected: &Value, tol: f64, ctx: &str) {
    if let Err(e) = json_close(actual, expected, tol, "$") {
        panic!("{ctx}: {e}");
    }
}
