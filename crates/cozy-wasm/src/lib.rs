//! wasm-bindgen exports; see RUST_PORT_BRIEF.md.
//!
//! The JS side holds one stateful [`Game`] handle and talks to it through a single JSON
//! dispatcher: `game.call(module, func, argsJson) -> resultJson`. Every result is an envelope
//! `{"ok": <value>}` or `{"err": "<message>"}` so JS never has to catch exceptions across the
//! WASM boundary. Modules are added to [`dispatch`] as cozy-core modules land.

pub mod engine_systems;
pub mod render_systems;
pub mod screen_systems;

use cozy_core::economy_system::EconomySystem;
use cozy_core::persistence_manager::{
    KeyValueStore, LocalSaveSlot, MemoryStore, PersistenceManager, local_slot_card_content,
};
use cozy_core::rng::Rng;
use cozy_core::store::{Action, GameState as Store, Query};
use cozy_core::types::Season;
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

/// Mutable game state owned by the WASM side.
#[derive(Debug)]
pub struct GameState {
    /// RNG seed supplied at construction (modules derive their streams from it).
    pub seed: u32,
    /// Number of dispatcher calls served (diagnostics / smoke tests).
    pub calls: u64,
    /// The zustand-store port (world, settings, actions, queries).
    pub store: Store,
    /// Market simulation (the `EconomySystem` singleton of the original).
    pub economy: EconomySystem,
    /// Save-slot logic; its key/value store is mirrored from / flushed to the host's localStorage.
    pub persist: PersistenceManager,
    pub kv: RecordingStore,
    /// Rendering-system logic (crop/building/mining/terrain/layer/decoration/particles); see `render_systems`.
    pub render: render_systems::RenderSystems,
    /// Engine frame loop, wind field and UI helpers; see `engine_systems`.
    pub engine: engine_systems::EngineSystems,
    /// Noise source for synthesized audio beds.
    pub audio_rng: Rng,
}

/// In-memory key/value store that records every write so the host can replay it on localStorage.
#[derive(Debug, Default)]
pub struct RecordingStore {
    mem: MemoryStore,
    /// `(key, Some(value))` for a set, `(key, None)` for a removal, in call order.
    pub writes: Vec<(String, Option<String>)>,
}

impl KeyValueStore for RecordingStore {
    fn get_item(&self, key: &str) -> Option<String> {
        self.mem.get_item(key)
    }
    fn set_item(&mut self, key: &str, value: &str) {
        self.mem.set_item(key, value);
        self.writes.push((key.to_string(), Some(value.to_string())));
    }
    fn remove_item(&mut self, key: &str) {
        self.mem.remove_item(key);
        self.writes.push((key.to_string(), None));
    }
    fn keys(&self) -> Vec<String> {
        self.mem.keys()
    }
}

impl GameState {
    pub fn new(seed: u32) -> Self {
        let mut store = Store::new();
        store.rng = Rng::new(seed);
        GameState {
            seed,
            calls: 0,
            store,
            economy: EconomySystem::new(),
            persist: PersistenceManager::new(None),
            kv: RecordingStore::default(),
            render: render_systems::RenderSystems::new(seed),
            engine: engine_systems::EngineSystems::new(seed),
            audio_rng: Rng::new(seed ^ 0x85eb_ca6b),
        }
    }
}

impl Default for GameState {
    fn default() -> Self {
        GameState::new(0)
    }
}

/// Route one call. Pure Rust (no wasm types) so it is unit-testable natively.
pub fn dispatch(
    state: &mut GameState,
    module: &str,
    func: &str,
    args: &str,
) -> Result<Value, String> {
    state.calls += 1;
    let args: Value = if args.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(args).map_err(|e| format!("bad args json: {e}"))?
    };
    match module {
        "sys" => match func {
            "version" => Ok(json!(env!("CARGO_PKG_VERSION"))),
            "echo" => Ok(args),
            "seed" => Ok(json!(state.seed)),
            "calls" => Ok(json!(state.calls)),
            _ => Err(format!("unknown function sys.{func}")),
        },
        // The ported zustand store: actions mutate, queries read, snapshot returns the whole store.
        "store" => match func {
            "dispatch" => {
                let action: Action =
                    serde_json::from_value(args).map_err(|e| format!("bad action: {e}"))?;
                Ok(state.store.dispatch(action))
            }
            "query" => {
                let query: Query =
                    serde_json::from_value(args).map_err(|e| format!("bad query: {e}"))?;
                Ok(state.store.query(query))
            }
            // Run several actions, then return one snapshot (the engine's fixed steps use this).
            "batch" => {
                let Value::Array(items) = args else {
                    return Err("batch expects an array of actions".into());
                };
                let mut results = Vec::with_capacity(items.len());
                for item in items {
                    let action: Action =
                        serde_json::from_value(item).map_err(|e| format!("bad action: {e}"))?;
                    results.push(state.store.dispatch(action));
                }
                Ok(Value::Array(results))
            }
            "snapshot" => Ok(state.store.snapshot()),
            "recipes" => serde_json::to_value(cozy_core::store::crafting_recipes())
                .map_err(|e| e.to_string()),
            "createTool" => {
                let kind = serde_json::from_value(args.get("type").cloned().unwrap_or(Value::Null))
                    .map_err(|e| format!("bad tool type: {e}"))?;
                let tier = serde_json::from_value(args.get("tier").cloned().unwrap_or(Value::Null))
                    .map_err(|e| format!("bad tool tier: {e}"))?;
                serde_json::to_value(cozy_core::store::create_tool(kind, tier))
                    .map_err(|e| e.to_string())
            }
            "world" => serde_json::to_value(&state.store.world).map_err(|e| e.to_string()),
            "patch_world" | "patch_player" => {
                let Value::Object(map) = args else {
                    return Err("patch must be a JSON object".into());
                };
                state.store.patch_world(map, func == "patch_player");
                Ok(Value::Null)
            }
            "take_log" => Ok(json!(state.store.take_log())),
            // Stand-in for Date.now(): the shell supplies wall-clock milliseconds.
            "set_now" => {
                state.store.now_ms = args.as_f64().ok_or("set_now expects a number (ms)")?;
                Ok(Value::Null)
            }
            "reseed" => {
                let seed = args.as_u64().ok_or("reseed expects an unsigned integer")? as u32;
                state.seed = seed;
                state.store.rng = Rng::new(seed);
                Ok(Value::Null)
            }
            _ => Err(format!("unknown function store.{func}")),
        },
        "economy" => economy_call(state, func, args),
        "crafting" => crafting_call(func, args),
        "persist" => persist_call(state, func, args),
        // Rendering-system logic: `<module>.init` then TS-method-named functions.
        m if m.starts_with("render") || m == "engineParticle" => {
            render_systems::dispatch_render(&mut state.render, m, func, &args)
                .unwrap_or_else(|| Err(format!("unknown module {m}")))
        }
        "engine" | "wind" | "ui" => {
            engine_systems::dispatch_engine(&mut state.engine, module, func, &args)
                .unwrap_or_else(|| Err(format!("unknown module {module}")))
        }
        "screen" => screen_systems::dispatch_screen(state.store.world.as_ref(), func, &args),
        _ => Err(format!("unknown module {module}")),
    }
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing string argument {key}"))
}

fn num_arg(args: &Value, key: &str) -> Result<f64, String> {
    args.get(key)
        .and_then(Value::as_f64)
        .ok_or_else(|| format!("missing number argument {key}"))
}

fn to_json<T: serde::Serialize>(v: &T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

/// Stateless helpers from `crafting_inputs` (inventory and recipe inputs travel as JSON).
fn crafting_call(func: &str, args: Value) -> Result<Value, String> {
    use cozy_core::crafting_inputs::{
        consume_crafting_inputs, count_crafting_input, has_crafting_inputs,
    };
    let inventory: Vec<cozy_core::types::Item> =
        serde_json::from_value(args.get("inventory").cloned().unwrap_or(json!([])))
            .map_err(|e| format!("bad inventory: {e}"))?;
    let inputs = || -> Result<serde_json::Map<String, Value>, String> {
        match args.get("inputs") {
            Some(Value::Object(m)) => Ok(m.clone()),
            None | Some(Value::Null) => Ok(Default::default()),
            _ => Err("inputs must be an object".into()),
        }
    };
    match func {
        "count" => Ok(json!(count_crafting_input(
            &inventory,
            str_arg(&args, "inputId")?
        ))),
        "has" => Ok(json!(has_crafting_inputs(&inventory, &inputs()?))),
        "consume" => to_json(&consume_crafting_inputs(&inventory, &inputs()?)),
        _ => Err(format!("unknown function crafting.{func}")),
    }
}

/// `EconomySystem` singleton. Random draws come from the shared store rng, `Date.now()` from `store.set_now`.
fn economy_call(state: &mut GameState, func: &str, args: Value) -> Result<Value, String> {
    let e = &mut state.economy;
    match func {
        "demandMultiplierForVolume" => Ok(json!(
            cozy_core::economy_system::demand_multiplier_for_volume(num_arg(&args, "volume")?)
        )),
        "volumeSoldInWindow" => {
            let sales: Vec<cozy_core::economy_system::Sale> =
                serde_json::from_value(args.get("sales").cloned().unwrap_or(json!([])))
                    .map_err(|err| format!("bad sales: {err}"))?;
            Ok(json!(cozy_core::economy_system::volume_sold_in_window(
                &sales,
                num_arg(&args, "today")?,
                args.get("windowDays")
                    .and_then(Value::as_f64)
                    .unwrap_or(7.0),
            )))
        }
        "noteSale" => {
            e.note_sale(str_arg(&args, "itemId")?, num_arg(&args, "quantity")?);
            Ok(Value::Null)
        }
        "advanceDay" => {
            let season: Season =
                serde_json::from_value(args.get("season").cloned().unwrap_or(Value::Null))
                    .map_err(|err| format!("bad season: {err}"))?;
            let now = state.store.now_ms;
            let rng = &mut state.store.rng;
            e.advance_day(season, now, &mut || rng.next_f64());
            Ok(Value::Null)
        }
        "getPrice" => Ok(json!(e.get_price(str_arg(&args, "itemId")?))),
        "getTrend" => to_json(&e.get_trend(str_arg(&args, "itemId")?)),
        "sellItem" => Ok(json!(
            e.sell_item(str_arg(&args, "itemId")?, num_arg(&args, "quantity")?)
        )),
        "getRecentSoldVolume" => Ok(json!(e.get_recent_sold_volume(str_arg(&args, "itemId")?))),
        "getDemandMultiplier" => Ok(json!(e.get_demand_multiplier(str_arg(&args, "itemId")?))),
        "getSaveData" => to_json(&e.get_save_data()),
        "loadSaveData" => {
            e.load_save_data(&args);
            Ok(Value::Null)
        }
        "state" => to_json(&*e),
        _ => Err(format!("unknown function economy.{func}")),
    }
}

/// `PersistenceManager`. Host protocol: `load_store` (mirror of the `cozy_*` localStorage entries) before a
/// call, then `take_writes` afterwards and replay the returned `[key, value|null]` pairs. `now` in the
/// args (ms) stands in for `Date.now()`.
fn persist_call(state: &mut GameState, func: &str, args: Value) -> Result<Value, String> {
    if let Some(now) = args.get("now").and_then(Value::as_f64) {
        state.store.now_ms = now;
    }
    let now = state.store.now_ms;
    let (p, kv) = (&mut state.persist, &mut state.kv);
    let world = || args.get("world").cloned().unwrap_or(Value::Null);
    match func {
        "load_store" => {
            let Value::Object(map) = &args else {
                return Err("load_store expects an object".into());
            };
            kv.mem = MemoryStore::default();
            for (k, v) in map {
                if let Some(v) = v.as_str() {
                    kv.mem.set_item(k, v);
                }
            }
            Ok(Value::Null)
        }
        "take_writes" => {
            let out: Vec<Value> = std::mem::take(&mut kv.writes)
                .into_iter()
                .map(|(k, v)| json!([k, v]))
                .collect();
            Ok(Value::Array(out))
        }
        "initialize" => {
            let rng = &mut state.store.rng;
            p.initialize(kv, now, &mut || rng.next_f64());
            Ok(Value::Null)
        }
        "setCloudEndpoint" => {
            p.set_cloud_endpoint(str_arg(&args, "endpoint")?);
            Ok(Value::Null)
        }
        "getCloudEndpoint" => Ok(json!(p.get_cloud_endpoint())),
        "deviceId" => Ok(json!(p.device_id.clone())),
        "saveWorld" => {
            p.save_world(kv, &world(), now);
            Ok(Value::Null)
        }
        "listSlots" => Ok(Value::Array(p.list_slots(kv))),
        "loadWorld" => Ok(json!(p.load_world(kv, str_arg(&args, "worldId")?))),
        "createSaveSlot" => Ok(p.create_save_slot(kv, &world(), now)),
        "getSaveSlots" => Ok(Value::Array(p.get_save_slots())),
        "listLocalSlots" => to_json(&p.list_local_slots(kv)),
        "saveLocalSlot" => {
            let slot = p.save_local_slot(
                kv,
                num_arg(&args, "slotId")?,
                &world(),
                args.get("farmName").and_then(Value::as_str),
                args.get("thumbnailDataUrl").and_then(Value::as_str),
                now,
            );
            to_json(&slot)
        }
        "loadLocalSlot" => Ok(json!(p.load_local_slot(kv, num_arg(&args, "slotId")?))),
        "deleteLocalSlot" => {
            p.delete_local_slot(kv, num_arg(&args, "slotId")?);
            Ok(Value::Null)
        }
        "materializeSlotCards" => to_json(&p.materialize_slot_cards(kv)),
        "deleteSaveSlot" => {
            p.delete_save_slot(kv, str_arg(&args, "worldId")?);
            Ok(Value::Null)
        }
        "beginCloudSync" => Ok(json!(p.begin_cloud_sync())),
        "cloudSyncRequest" => {
            let (url, body) = p.cloud_sync_request(&world(), now);
            Ok(json!({ "url": url, "body": body }))
        }
        "finishCloudSync" => {
            let result = match args.get("error").and_then(Value::as_str) {
                Some(msg) => Err(msg.to_string()),
                None => Ok(()),
            };
            Ok(json!(p.finish_cloud_sync(result, now)))
        }
        "cloudRestoreUrl" => Ok(json!(p.cloud_restore_url(str_arg(&args, "worldId")?))),
        "finishCloudRestore" => {
            let response = args.get("response").cloned().unwrap_or(Value::Null);
            Ok(json!(p.finish_cloud_restore(kv, &response, now)))
        }
        "getSyncStatus" => to_json(p.get_sync_status()),
        "exportSave" => Ok(json!(p.export_save(kv, str_arg(&args, "worldId")?))),
        "importSave" => Ok(json!(p.import_save(kv, str_arg(&args, "source")?, now))),
        "clearAllData" => {
            p.clear_all_data(kv);
            Ok(Value::Null)
        }
        "saveSetting" => {
            p.save_setting(kv, str_arg(&args, "key")?, str_arg(&args, "value")?);
            Ok(Value::Null)
        }
        "getSetting" => Ok(json!(p.get_setting(kv, str_arg(&args, "key")?))),
        "saveEconomyState" => {
            p.save_economy_state(kv, args.get("state").unwrap_or(&Value::Null));
            Ok(Value::Null)
        }
        "loadEconomyState" => Ok(json!(p.load_economy_state(kv))),
        // Stateless: card text for one slot (`null` = empty slot).
        "localSlotCardContent" => {
            let slot: Option<LocalSaveSlot> = match args.get("slot") {
                None | Some(Value::Null) => None,
                Some(v) => Some(serde_json::from_value(v.clone()).map_err(|e| e.to_string())?),
            };
            to_json(&local_slot_card_content(slot.as_ref()))
        }
        _ => Err(format!("unknown function persist.{func}")),
    }
}

fn envelope(r: Result<Value, String>) -> String {
    match r {
        Ok(v) => json!({ "ok": v }).to_string(),
        Err(e) => json!({ "err": e }).to_string(),
    }
}

/// Stateful game handle exposed to JS.
#[wasm_bindgen]
pub struct Game {
    state: GameState,
}

#[wasm_bindgen]
impl Game {
    #[wasm_bindgen(constructor)]
    pub fn new(seed: u32) -> Game {
        Game {
            state: GameState::new(seed),
        }
    }

    /// JSON dispatcher. `args` is a JSON string (empty = null). Returns `{"ok":..}` or `{"err":..}`.
    pub fn call(&mut self, module: &str, func: &str, args: &str) -> String {
        envelope(dispatch(&mut self.state, module, func, args))
    }
}

#[wasm_bindgen]
impl Game {
    /// Wind vector `[x, y, strength]` at a world position (hot path: no JSON).
    pub fn wind_at(&self, x: f64, y: f64) -> Vec<f64> {
        let v = self.state.engine.wind.get_wind_at(x, y);
        vec![v.x, v.y, v.strength]
    }

    /// Advance the wind field and particles by `dt` seconds (hot path: no JSON).
    pub fn wind_update(&mut self, dt: f64) {
        let rng = &mut self.state.engine.rng;
        self.state.engine.wind.update(dt, &mut || rng.next_f64());
    }

    /// Synthesize one audio bed as mono f32 samples. `kind`: bgm | rain | wind | crickets | thunder | ambientWind.
    /// `season` is only read by `bgm`.
    pub fn synth(
        &mut self,
        kind: &str,
        seconds: f64,
        sample_rate: f64,
        season: &str,
    ) -> Result<Vec<f32>, JsError> {
        use cozy_core::seasonal_audio_system as sa;
        let rate = if sample_rate > 0.0 {
            sample_rate
        } else {
            44100.0
        };
        let len = ((rate * seconds).floor() as usize).max(1);
        let mut data = vec![0.0f32; len];
        let rng = &mut self.state.audio_rng;
        let mut draw = || rng.next_f64();
        match kind {
            "bgm" => sa::render_bgm(&mut data, rate, sa::canonical_season(season)),
            "rain" => sa::render_rain(&mut data, &mut draw),
            "wind" => sa::render_wind(&mut data, &mut draw),
            "crickets" => sa::render_crickets(&mut data, rate),
            "thunder" => sa::render_thunder(&mut data, rate, &mut draw),
            "ambientWind" => cozy_core::wind_system::render_ambient_wind(&mut data, &mut draw),
            other => return Err(JsError::new(&format!("unknown audio bed {other}"))),
        }
        Ok(data)
    }
}

/// `lerp`, `clamp`, `smoothstep` of `src/utils/math.ts` as direct exports.
#[wasm_bindgen]
pub fn math_lerp(a: f64, b: f64, t: f64) -> f64 {
    cozy_core::math::lerp(a, b, t)
}

#[wasm_bindgen]
pub fn math_clamp(value: f64, min: f64, max: f64) -> f64 {
    cozy_core::math::clamp(value, min, max)
}

#[wasm_bindgen]
pub fn math_smoothstep(t: f64) -> f64 {
    cozy_core::math::smoothstep(t)
}

/// Isometric projection `[screenX, screenY]` (hot path: called per drawn object).
#[wasm_bindgen]
pub fn iso_grid_to_screen(grid_x: f64, grid_y: f64, tile_width: f64, tile_height: f64) -> Vec<f64> {
    let (x, y) = cozy_core::tile_map::grid_to_screen(grid_x, grid_y, tile_width, tile_height);
    vec![x, y]
}

/// Inverse projection `[gridX, gridY]`.
#[wasm_bindgen]
pub fn iso_screen_to_grid(
    screen_x: f64,
    screen_y: f64,
    tile_width: f64,
    tile_height: f64,
) -> Vec<f64> {
    let (x, y) = cozy_core::tile_map::screen_to_grid(screen_x, screen_y, tile_width, tile_height);
    vec![x, y]
}

/// Stateless one-shot call (fresh state each time); handy for pure helpers.
#[wasm_bindgen]
pub fn call(module: &str, func: &str, args: &str) -> String {
    envelope(dispatch(&mut GameState::default(), module, func, args))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echo_and_errors() {
        let mut g = Game::new(7);
        assert_eq!(g.call("sys", "echo", r#"{"a":1}"#), r#"{"ok":{"a":1}}"#);
        assert_eq!(g.call("sys", "seed", ""), r#"{"ok":7}"#);
        assert!(g.call("nope", "x", "").contains("unknown module"));
        assert!(g.call("sys", "echo", "{bad").contains("bad args json"));
    }

    #[test]
    fn store_roundtrip() {
        let mut g = Game::new(1);
        assert_eq!(
            g.call(
                "store",
                "dispatch",
                r#"{"type":"createNewGame","playerName":"Ann"}"#
            ),
            r#"{"ok":null}"#
        );
        assert!(g.call("store", "world", "").contains("\"Ann\""));
        assert!(
            g.call("store", "query", r#"{"type":"getCurrentHour"}"#)
                .starts_with(r#"{"ok":"#)
        );
        assert!(
            g.call("store", "dispatch", r#"{"type":"nope"}"#)
                .contains("bad action")
        );
    }

    #[test]
    fn persist_records_writes_and_economy_runs() {
        let mut g = Game::new(3);
        assert_eq!(g.call("persist", "load_store", "{}"), r#"{"ok":null}"#);
        g.call("persist", "initialize", r#"{"now":1000}"#);
        let w = g.call("persist", "take_writes", "");
        assert!(w.contains("cozy_device_id"), "{w}");
        let r = g.call(
            "persist",
            "saveWorld",
            r#"{"world":{"id":"w1","player":{"name":"A","level":2}}}"#,
        );
        assert_eq!(r, r#"{"ok":null}"#);
        let w = g.call("persist", "take_writes", "");
        assert!(
            w.contains("cozy_save_w1") && w.contains("cozy_meta_w1"),
            "{w}"
        );
        assert!(g.call("persist", "listSlots", "").contains("w1"));
        assert!(
            g.call("economy", "getPrice", r#"{"itemId":"wheat"}"#)
                .starts_with(r#"{"ok":5"#)
        );
        assert_eq!(
            g.call("economy", "advanceDay", r#"{"season":"summer"}"#),
            r#"{"ok":null}"#
        );
        let batch = g.call(
            "store",
            "batch",
            r#"[{"type":"createNewGame","playerName":"B"},{"type":"addCoins","amount":5}]"#,
        );
        assert!(batch.starts_with(r#"{"ok":[null,null]"#), "{batch}");
    }
}
