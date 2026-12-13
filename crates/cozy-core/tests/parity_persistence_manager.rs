mod sys_common;
use cozy_core::persistence_manager::*;
use cozy_core::rng::Rng;
use serde_json::{Value, json};
use sys_common::*;

fn s(v: &Value) -> &str {
    v.as_str().unwrap()
}

#[test]
fn persistence_matches_ts() {
    for (ci, case) in load_golden("persistence_manager").iter().enumerate() {
        let mut rng = Rng::new(case["input"]["seed"].as_u64().unwrap() as u32);
        let mut st = MemoryStore::default();
        let mut pm = PersistenceManager::new(None);
        let outs = case["output"].as_array().unwrap();
        let mut now = 0.0;
        for (oi, op) in case["input"]["ops"].as_array().unwrap().iter().enumerate() {
            if let Some(n) = op["now"].as_f64() {
                now = n;
            }
            let name = s(&op["op"]);
            let result: Value = match name {
                "init" => {
                    pm.initialize(&mut st, now, &mut || rng.next_f64());
                    json!(pm.device_id)
                }
                "save" => {
                    pm.save_world(&mut st, &op["world"], now);
                    Value::Null
                }
                "listSlots" => json!(pm.list_slots(&st)),
                "load" => json!(pm.load_world(&st, s(&op["id"]))),
                "create" => pm.create_save_slot(&mut st, &op["world"], now),
                "getSlots" => json!(pm.get_save_slots()),
                "saveLocal" => {
                    let o = &op["options"];
                    json!(pm.save_local_slot(
                        &mut st,
                        op["slot"].as_f64().unwrap(),
                        &op["world"],
                        o["farmName"].as_str(),
                        o["thumbnailDataUrl"].as_str(),
                        now
                    ))
                }
                "listLocal" => json!(pm.list_local_slots(&st)),
                "loadLocal" => json!(pm.load_local_slot(&st, op["slot"].as_f64().unwrap())),
                "deleteLocal" => {
                    pm.delete_local_slot(&mut st, op["slot"].as_f64().unwrap());
                    Value::Null
                }
                "materialize" => json!(pm.materialize_slot_cards(&mut st)),
                "delete" => {
                    pm.delete_save_slot(&mut st, s(&op["id"]));
                    Value::Null
                }
                "export" => json!(pm.export_save(&st, s(&op["id"]))),
                "import" => json!(pm.import_save(&mut st, s(&op["source"]), now)),
                "setting" => {
                    pm.save_setting(&mut st, s(&op["key"]), s(&op["value"]));
                    Value::Null
                }
                "getSetting" => json!(pm.get_setting(&st, s(&op["key"]))),
                "saveEconomy" => {
                    pm.save_economy_state(&mut st, &op["state"]);
                    Value::Null
                }
                "loadEconomy" => json!(pm.load_economy_state(&st)),
                "cards" => Value::Array(
                    pm.list_local_slots(&st)
                        .iter()
                        .map(|x| json!(local_slot_card_content(x.as_ref())))
                        .collect(),
                ),
                "clear" => {
                    pm.clear_all_data(&mut st);
                    Value::Null
                }
                "status" => json!(pm.get_sync_status()),
                o => panic!("op {o}"),
            };
            let ctx = format!("case {ci} op {oi} {name}");
            // Known representation difference: TS default player has `unlocks: new Set()`, which JSON-encodes as `{}`;
            // Rust keeps it as an (empty) array.
            let mut expected = outs[oi]["result"].clone();
            if let Some(u) = expected.pointer_mut("/player/unlocks")
                && *u == json!({})
            {
                *u = json!([]);
            }
            assert_close(&result, &expected, 1e-9, &ctx);
            let dumped: Value = json!(dump(&st));
            assert_eq!(dumped, outs[oi]["store"], "{ctx}: store");
        }
    }
}
