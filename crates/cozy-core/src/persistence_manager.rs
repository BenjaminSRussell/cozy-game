//! Port of `src/systems/PersistenceManager.ts`: save-slot logic, world (de)serialization defaults, local-slot
//! summaries, import/export encoding, device id, cloud-sync state machine.
//! Stays in TypeScript: the actual `localStorage` / memory-Map backing store (hosts implement [`KeyValueStore`]),
//! `fetch` calls for cloud sync (use `begin_cloud_sync` / `cloud_sync_request` / `finish_cloud_sync`), and
//! `process.env` endpoint lookup. Worlds travel as `serde_json::Value` (they are opaque blobs here); circular
//! references cannot exist in a `Value`, so `stripCycles` has no Rust counterpart.
//! Note: `serde_json` prints an f64 `5.0` as `5.0` (JS: `5`); numbers parsed from JSON text keep their form.
use crate::js_fmt;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

const WORLD_PREFIX: &str = "cozy_save_";
const META_PREFIX: &str = "cozy_meta_";
const SLOTS_KEY: &str = "cozy_slots";
const LOCAL_SLOT_PREFIX: &str = "cozy_slot_";
const SETTING_PREFIX: &str = "cozy_setting_";
const DEVICE_KEY: &str = "cozy_device_id";
const DAYS_PER_SEASON: f64 = 28.0;
const SEASONS_PER_YEAR: f64 = 4.0;
pub const LOCAL_SAVE_SLOT_COUNT: u8 = 3;

/// Host storage (browser `localStorage` or an in-memory map).
pub trait KeyValueStore {
    fn get_item(&self, key: &str) -> Option<String>;
    fn set_item(&mut self, key: &str, value: &str);
    fn remove_item(&mut self, key: &str);
    fn keys(&self) -> Vec<String>;
}

/// Insertion-ordered in-memory store (a JS `Map`).
#[derive(Debug, Default, Clone)]
pub struct MemoryStore {
    entries: Vec<(String, String)>,
}

impl KeyValueStore for MemoryStore {
    fn get_item(&self, key: &str) -> Option<String> {
        self.entries
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    }
    fn set_item(&mut self, key: &str, value: &str) {
        if let Some(e) = self.entries.iter_mut().find(|(k, _)| k == key) {
            e.1 = value.to_string();
        } else {
            self.entries.push((key.to_string(), value.to_string()));
        }
    }
    fn remove_item(&mut self, key: &str) {
        self.entries.retain(|(k, _)| k != key);
    }
    fn keys(&self) -> Vec<String> {
        self.entries.iter().map(|(k, _)| k.clone()).collect()
    }
}

/// JS prints whole numbers without `.0`.
fn ser_js_num<S: serde::Serializer>(v: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
    match v {
        Some(n) if n.is_finite() && n.fract() == 0.0 && n.abs() < 9e15 => {
            s.serialize_i64(*n as i64)
        }
        Some(n) => s.serialize_f64(*n),
        None => s.serialize_none(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSaveSlot {
    pub slot_id: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub farm_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "ser_js_num"
    )]
    pub gold: Option<f64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "ser_js_num"
    )]
    pub play_time_minutes: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_data_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSlotCardContent {
    pub occupied: bool,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gold_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play_time_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_data_url: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSyncStatus {
    pub syncing: bool,
    pub last_sync: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct WorldSummary {
    farm_name: Option<String>,
    player_name: Option<String>,
    date: Option<String>,
    gold: Option<f64>,
    play_time_minutes: Option<f64>,
    thumbnail_data_url: Option<String>,
}

// ---------------------------------------------------------------- value helpers

fn as_record(v: &Value) -> Option<&Map<String, Value>> {
    v.as_object()
}

fn opt_string(v: Option<&Value>) -> Option<String> {
    let s = v?.as_str()?.trim();
    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

fn opt_number(v: Option<&Value>) -> Option<f64> {
    let n = v?.as_f64()?;
    n.is_finite().then_some(n)
}

/// JSON number that prints like JS (`5`, not `5.0`).
fn num_value(n: f64) -> Value {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 9.007_199_254_740_992e15 {
        Value::from(n as i64)
    } else {
        json!(n)
    }
}

fn title_case_word(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut c = lower.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn format_world_date(world: &Map<String, Value>) -> Option<String> {
    if let Some(explicit) = opt_string(world.get("date")) {
        return Some(explicit);
    }
    let season = opt_string(world.get("season"));
    let total = opt_number(world.get("totalDaysPlayed"));
    if season.is_none() && total.is_none() {
        return None;
    }
    let season_label = season.map(|s| title_case_word(&s));
    let Some(total) = total else {
        return season_label;
    };
    let days = total.floor().max(0.0);
    let day = (days % DAYS_PER_SEASON) + 1.0;
    let year = (days / (DAYS_PER_SEASON * SEASONS_PER_YEAR)).floor() + 1.0;
    Some(match season_label {
        Some(s) => format!("Year {}, {} {}", js_fmt::num(year), s, js_fmt::num(day)),
        None => format!("Year {}, Day {}", js_fmt::num(year), js_fmt::num(day)),
    })
}

/// `playTime` is seconds; `stats.total_play_time` is milliseconds (fallback).
fn play_time_minutes_from_player(player: Option<&Map<String, Value>>) -> Option<f64> {
    let player = player?;
    if let Some(seconds) = opt_number(player.get("playTime")) {
        return Some((seconds / 60.0).floor().max(0.0));
    }
    let stats = player.get("stats").and_then(as_record);
    let ms = opt_number(stats.and_then(|s| s.get("total_play_time")))?;
    Some((ms / 60_000.0).floor().max(0.0))
}

fn summary_from_record(world: &Map<String, Value>) -> WorldSummary {
    let player = world.get("player").and_then(as_record);
    WorldSummary {
        farm_name: opt_string(world.get("farmName")),
        player_name: player.and_then(|p| opt_string(p.get("name"))),
        date: format_world_date(world),
        gold: player.and_then(|p| opt_number(p.get("coins"))),
        play_time_minutes: play_time_minutes_from_player(player),
        thumbnail_data_url: opt_string(world.get("thumbnailDataUrl"))
            .or_else(|| opt_string(world.get("thumbnail"))),
    }
}

fn read_stored_world_summary(store: &dyn KeyValueStore, world_id: &str) -> WorldSummary {
    let Some(raw) = store
        .get_item(&world_key(world_id))
        .filter(|r| !r.is_empty())
    else {
        return WorldSummary::default();
    };
    match serde_json::from_str::<Value>(&raw) {
        Ok(v) => as_record(&v).map(summary_from_record).unwrap_or_default(),
        Err(_) => WorldSummary::default(),
    }
}

fn world_key(id: &str) -> String {
    format!("{WORLD_PREFIX}{id}")
}
fn meta_key(id: &str) -> String {
    format!("{META_PREFIX}{id}")
}
fn local_slot_key(slot: u8) -> String {
    format!("{LOCAL_SLOT_PREFIX}{slot}")
}

pub fn is_local_save_slot_id(slot_id: f64) -> bool {
    slot_id == 1.0 || slot_id == 2.0 || slot_id == 3.0
}

/// Metadata written by this manager. Rejects corrupt or partial records.
fn parse_save_slot(raw: &str) -> Option<Value> {
    let v: Value = serde_json::from_str(raw).ok()?;
    let m = v.as_object()?;
    if m.get("id")?.is_string() && m.get("worldId")?.is_string() {
        Some(v)
    } else {
        None
    }
}

fn read_stored_slot(store: &dyn KeyValueStore, slot_id: &str) -> Option<Value> {
    let raw = store
        .get_item(&meta_key(slot_id))
        .filter(|r| !r.is_empty())?;
    parse_save_slot(&raw)
}

fn parse_local_save_slot(raw: &str, slot_id: u8) -> Option<LocalSaveSlot> {
    let v: Value = serde_json::from_str(raw).ok()?;
    let p = as_record(&v)?;
    let world_id = opt_string(p.get("worldId"));
    let farm_name = opt_string(p.get("farmName"));
    let player_name = opt_string(p.get("playerName"));
    let date = opt_string(p.get("date"));
    let gold = opt_number(p.get("gold"));
    let play = opt_number(p.get("playTimeMinutes")).filter(|n| *n >= 0.0);
    let thumb = opt_string(p.get("thumbnailDataUrl"));
    if world_id.is_none()
        && farm_name.is_none()
        && player_name.is_none()
        && date.is_none()
        && gold.is_none()
        && play.is_none()
        && thumb.is_none()
    {
        return None;
    }
    Some(LocalSaveSlot {
        slot_id,
        world_id,
        farm_name,
        player_name,
        date,
        gold,
        play_time_minutes: play,
        thumbnail_data_url: thumb,
    })
}

fn read_local_slot(store: &dyn KeyValueStore, slot_id: u8) -> Option<LocalSaveSlot> {
    let raw = store
        .get_item(&local_slot_key(slot_id))
        .filter(|r| !r.is_empty())?;
    parse_local_save_slot(&raw, slot_id)
}

/// Prefer the world blob for facts it has; keep slot-only name and thumbnail when the blob lacks them.
fn overlay_summary(store: &dyn KeyValueStore, slot: LocalSaveSlot) -> LocalSaveSlot {
    let Some(world_id) = slot.world_id.clone() else {
        return slot;
    };
    let s = read_stored_world_summary(store, &world_id);
    LocalSaveSlot {
        slot_id: slot.slot_id,
        world_id: Some(world_id),
        farm_name: s.farm_name.or(slot.farm_name),
        player_name: s.player_name.or(slot.player_name),
        date: s.date.or(slot.date),
        gold: s.gold.or(slot.gold),
        play_time_minutes: s.play_time_minutes.or(slot.play_time_minutes),
        thumbnail_data_url: slot.thumbnail_data_url.or(s.thumbnail_data_url),
    }
}

fn world_id_of(world: &Value) -> String {
    match world.get("id") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => js_fmt::num(n.as_f64().unwrap_or(f64::NAN)),
        _ => "undefined".into(),
    }
}

fn trimmed(s: Option<&str>) -> Option<String> {
    s.map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}

fn build_local_slot(
    slot_id: u8,
    world: &Value,
    previous: Option<&LocalSaveSlot>,
    farm_name: Option<&str>,
    thumb: Option<&str>,
) -> LocalSaveSlot {
    let summary = world
        .as_object()
        .map(summary_from_record)
        .unwrap_or_default();
    let wid = world_id_of(world);
    let same_world = previous
        .and_then(|p| p.world_id.as_deref())
        .is_some_and(|w| w == wid);
    let prev_farm = if same_world {
        previous.and_then(|p| p.farm_name.clone())
    } else {
        None
    };
    let prev_thumb = if same_world {
        previous.and_then(|p| p.thumbnail_data_url.clone())
    } else {
        None
    };
    LocalSaveSlot {
        slot_id,
        world_id: Some(wid),
        farm_name: trimmed(farm_name).or(summary.farm_name).or(prev_farm),
        player_name: summary.player_name,
        date: summary.date,
        gold: summary.gold,
        play_time_minutes: summary.play_time_minutes,
        thumbnail_data_url: trimmed(thumb).or(summary.thumbnail_data_url).or(prev_thumb),
    }
}

/// Text and thumbnail the slot card can show.
pub fn local_slot_card_content(slot: Option<&LocalSaveSlot>) -> LocalSlotCardContent {
    let Some(slot) = slot else {
        return LocalSlotCardContent {
            occupied: false,
            title: "Empty Slot".into(),
            player_name: None,
            date_label: None,
            gold_label: None,
            play_time_label: None,
            thumbnail_data_url: None,
        };
    };
    let nonempty = |s: &Option<String>| s.clone().filter(|s| !s.is_empty());
    let title = nonempty(&slot.farm_name)
        .or_else(|| nonempty(&slot.player_name))
        .unwrap_or_else(|| "Save".into());
    let player_name = match (&slot.farm_name, &slot.player_name) {
        (Some(f), Some(p)) if !f.is_empty() && !p.is_empty() && p != f => Some(p.clone()),
        _ => None,
    };
    LocalSlotCardContent {
        occupied: true,
        title,
        player_name,
        date_label: nonempty(&slot.date).map(|d| format!("Date: {d}")),
        gold_label: slot.gold.map(|g| format!("Gold: {}", js_fmt::num(g))),
        play_time_label: slot
            .play_time_minutes
            .map(|m| format!("Play time: {} min", js_fmt::num(m))),
        thumbnail_data_url: nonempty(&slot.thumbnail_data_url),
    }
}

// ---------------------------------------------------------------- base64 (atob / btoa)

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// `btoa`: input chars must be <= 0xFF (else the browser throws; here `None`).
pub fn btoa(s: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(s.len());
    for c in s.chars() {
        let n = c as u32;
        if n > 0xFF {
            return None;
        }
        bytes.push(n as u8);
    }
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            B64[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64[n as usize & 63] as char
        } else {
            '='
        });
    }
    Some(out)
}

/// `atob`: returns a Latin-1 string (one char per byte); `None` on invalid input.
pub fn atob(s: &str) -> Option<String> {
    let cleaned: Vec<u8> = s
        .bytes()
        .filter(|b| !matches!(b, b' ' | b'\t' | b'\n' | 0x0c | b'\r'))
        .collect();
    let mut data = cleaned.as_slice();
    if data.len().is_multiple_of(4) {
        if data.ends_with(b"==") {
            data = &data[..data.len() - 2];
        } else if data.ends_with(b"=") {
            data = &data[..data.len() - 1];
        }
    }
    if data.len() % 4 == 1 {
        return None;
    }
    let mut out = String::new();
    let mut acc = 0u32;
    let mut bits = 0;
    for &c in data {
        let v = B64.iter().position(|&x| x == c)? as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xFF) as u8 as char);
        }
    }
    Some(out)
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let h = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(h, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Plain JSON text, or a `data:` URL (base64 or percent-encoded). Errors mirror the thrown `Error`s.
pub fn read_import_text(source: &str) -> Result<String, String> {
    if !source.starts_with("data:") {
        return Ok(source.to_string());
    }
    let comma = source.find(',').ok_or("Invalid data URL")?;
    let (meta, payload) = (&source[..comma], &source[comma + 1..]);
    if meta.contains(";base64") {
        atob(payload).ok_or_else(|| "InvalidCharacterError".to_string())
    } else {
        percent_decode(payload).ok_or_else(|| "URI malformed".to_string())
    }
}

// ---------------------------------------------------------------- manager

fn default_player() -> Value {
    json!({
        "id": "player", "name": "Farmer", "level": 1, "experience": 0, "coins": 0, "inventory": [], "tools": {},
        "unlocks": [],
        "stats": { "farmingLevel": 1, "buildingLevel": 1, "diggingLevel": 1, "total_play_time": 0 },
        "animation": { "action": "idle", "frame": 0, "direction": 0, "isPlaying": false },
        "position": { "x": 0, "y": 0, "z": 0 }, "rotation": 0, "stamina": 100,
    })
}

fn falsy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => true,
        Some(Value::String(s)) => s.is_empty(),
        Some(Value::Number(n)) => n.as_f64() == Some(0.0),
        _ => false,
    }
}

#[derive(Debug, Clone)]
pub struct PersistenceManager {
    /// Insertion-ordered `Map<worldId, SaveSlot>`.
    pub save_slots: Vec<(String, Value)>,
    pub cloud_sync_status: CloudSyncStatus,
    pub cloud_endpoint: String,
    pub device_id: String,
}

impl PersistenceManager {
    /// `endpoint` stands in for `process.env.REACT_APP_CLOUD_ENDPOINT`; the default is `https://api.cozyhaven.local/sync`.
    pub fn new(endpoint: Option<&str>) -> Self {
        Self {
            save_slots: Vec::new(),
            cloud_sync_status: CloudSyncStatus::default(),
            cloud_endpoint: endpoint
                .filter(|e| !e.is_empty())
                .unwrap_or("https://api.cozyhaven.local/sync")
                .to_string(),
            device_id: String::new(),
        }
    }

    pub fn set_cloud_endpoint(&mut self, endpoint: &str) {
        self.cloud_endpoint = endpoint.to_string();
    }

    pub fn get_cloud_endpoint(&self) -> &str {
        &self.cloud_endpoint
    }

    fn set_slot(&mut self, world_id: &str, slot: Value) {
        if let Some(e) = self.save_slots.iter_mut().find(|(k, _)| k == world_id) {
            e.1 = slot;
        } else {
            self.save_slots.push((world_id.to_string(), slot));
        }
    }

    pub fn initialize(
        &mut self,
        store: &mut dyn KeyValueStore,
        now_ms: f64,
        rng: &mut dyn FnMut() -> f64,
    ) {
        self.load_save_slots(store);
        self.device_id = match store.get_item(DEVICE_KEY).filter(|s| !s.is_empty()) {
            Some(e) => e,
            None => {
                let created = format!(
                    "device_{}_{}",
                    js_fmt::num(now_ms),
                    js_fmt::random_base36_suffix(rng())
                );
                store.set_item(DEVICE_KEY, &created);
                created
            }
        };
    }

    /// Serializes the world and writes `cozy_save_<id>` and `cozy_meta_<id>`; updates the cached slot if present.
    pub fn save_world(&mut self, store: &mut dyn KeyValueStore, world: &Value, now_ms: f64) {
        let Ok(json) = serde_json::to_string(world) else {
            return;
        };
        let id = world_id_of(world);
        store.set_item(&world_key(&id), &json);
        self.write_slot_meta(store, world, now_ms);
        let Some(existing) = self
            .save_slots
            .iter()
            .find(|(k, _)| *k == id)
            .map(|(_, v)| v.clone())
        else {
            return;
        };
        // `world.player.level` throws when there is no player (caught in the original): skip then.
        let Some(player) = world.get("player").filter(|p| !p.is_null()) else {
            return;
        };
        let mut m = existing.as_object().cloned().unwrap_or_default();
        m.insert("lastPlayedAt".into(), num_value(now_ms));
        if let Some(level) = player.get("level") {
            m.insert("level".into(), level.clone());
        }
        self.set_slot(&id, Value::Object(m));
        self.persist_slots(store);
    }

    fn write_slot_meta(&self, store: &mut dyn KeyValueStore, world: &Value, now: f64) {
        let id = world_id_of(world);
        let existing = read_stored_slot(store, &id);
        let player = world.get("player").filter(|p| !p.is_null());
        let created = existing
            .as_ref()
            .and_then(|e| e.get("createdAt"))
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or_else(|| num_value(now));
        let name = player
            .and_then(|p| p.get("name"))
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or_else(|| json!(""));
        let level = player
            .and_then(|p| p.get("level"))
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or_else(|| json!(0));
        let meta = json!({
            "id": id, "worldId": id, "playerName": name, "createdAt": created,
            "lastPlayedAt": num_value(now), "playTime": 0, "level": level,
        });
        store.set_item(&meta_key(&id), &meta.to_string());
    }

    /// Slots from `cozy_meta_*`, sorted by `lastPlayedAt` descending. Does not parse world blobs.
    pub fn list_slots(&self, store: &dyn KeyValueStore) -> Vec<Value> {
        let mut slots: Vec<Value> = Vec::new();
        for key in store.keys() {
            if !key.starts_with(META_PREFIX) {
                continue;
            }
            let Some(raw) = store.get_item(&key).filter(|r| !r.is_empty()) else {
                continue;
            };
            if let Some(s) = parse_save_slot(&raw) {
                slots.push(s);
            }
        }
        let t = |v: &Value| v.get("lastPlayedAt").and_then(Value::as_f64).unwrap_or(0.0);
        slots.sort_by(|a, b| t(b).partial_cmp(&t(a)).unwrap_or(std::cmp::Ordering::Equal));
        slots
    }

    /// Older saves may omit player, stamina, farmPlots, or buildings; defaults are filled. Bad JSON -> `None`.
    pub fn load_world(&self, store: &dyn KeyValueStore, world_id: &str) -> Option<Value> {
        let raw = store
            .get_item(&world_key(world_id))
            .filter(|r| !r.is_empty())?;
        let mut world: Value = serde_json::from_str(&raw).ok()?;
        match &mut world {
            Value::Object(m) => {
                if m.get("player").is_none_or(Value::is_null) {
                    m.insert("player".into(), default_player());
                }
                if let Some(Value::Object(p)) = m.get_mut("player")
                    && !p.contains_key("stamina")
                {
                    p.insert("stamina".into(), json!(100));
                }
                if falsy(m.get("farmPlots")) {
                    m.insert("farmPlots".into(), json!([]));
                }
                if falsy(m.get("buildings")) {
                    m.insert("buildings".into(), json!([]));
                }
                Some(world)
            }
            Value::Array(_) => Some(world),
            _ => None,
        }
    }

    pub fn create_save_slot(
        &mut self,
        store: &mut dyn KeyValueStore,
        world: &Value,
        now_ms: f64,
    ) -> Value {
        let player = world.get("player").cloned().unwrap_or(Value::Null);
        let slot = json!({
            "id": format!("slot_{}", js_fmt::num(now_ms)),
            "worldId": world.get("id").cloned().unwrap_or(Value::Null),
            "playerName": player.get("name").cloned().unwrap_or(Value::Null),
            "createdAt": world.get("createdAt").cloned().unwrap_or(Value::Null),
            "lastPlayedAt": world.get("lastPlayedAt").cloned().unwrap_or(Value::Null),
            "playTime": 0,
            "level": player.get("level").cloned().unwrap_or(Value::Null),
        });
        let wid = world_id_of(world);
        self.set_slot(&wid, slot.clone());
        self.persist_slots(store);
        slot
    }

    fn persist_slots(&self, store: &mut dyn KeyValueStore) {
        let all: Vec<&Value> = self.save_slots.iter().map(|(_, v)| v).collect();
        store.set_item(
            SLOTS_KEY,
            &serde_json::to_string(&all).unwrap_or_else(|_| "[]".into()),
        );
    }

    /// Sorted by `lastPlayedAt` descending.
    pub fn get_save_slots(&self) -> Vec<Value> {
        let t = |v: &Value| {
            v.get("lastPlayedAt")
                .and_then(Value::as_f64)
                .unwrap_or(f64::NAN)
        };
        let mut v: Vec<Value> = self.save_slots.iter().map(|(_, v)| v.clone()).collect();
        v.sort_by(|a, b| {
            (t(b) - t(a))
                .partial_cmp(&0.0)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        v
    }

    /// Three local slots from `cozy_slot_1..3`.
    pub fn list_local_slots(&self, store: &dyn KeyValueStore) -> Vec<Option<LocalSaveSlot>> {
        (1..=LOCAL_SAVE_SLOT_COUNT)
            .map(|i| read_local_slot(store, i).map(|s| overlay_summary(store, s)))
            .collect()
    }

    /// Saves the world blob + meta and writes `cozy_slot_n`. `None` for slot ids outside 1..=3.
    pub fn save_local_slot(
        &mut self,
        store: &mut dyn KeyValueStore,
        slot_id: f64,
        world: &Value,
        farm_name: Option<&str>,
        thumbnail_data_url: Option<&str>,
        now_ms: f64,
    ) -> Option<LocalSaveSlot> {
        if !is_local_save_slot_id(slot_id) {
            return None;
        }
        let sid = slot_id as u8;
        self.save_world(store, world, now_ms);
        let prev = read_local_slot(store, sid);
        let slot = build_local_slot(sid, world, prev.as_ref(), farm_name, thumbnail_data_url);
        store.set_item(&local_slot_key(sid), &serde_json::to_string(&slot).ok()?);
        Some(slot)
    }

    pub fn load_local_slot(&self, store: &dyn KeyValueStore, slot_id: f64) -> Option<Value> {
        if !is_local_save_slot_id(slot_id) {
            return None;
        }
        let slot = read_local_slot(store, slot_id as u8)?;
        self.load_world(store, slot.world_id.as_deref()?)
    }

    /// Removes `cozy_slot_n`; the world keys go only when no other numbered slot still points at that world.
    pub fn delete_local_slot(&mut self, store: &mut dyn KeyValueStore, slot_id: f64) {
        if !is_local_save_slot_id(slot_id) {
            return;
        }
        let sid = slot_id as u8;
        let slot = read_local_slot(store, sid);
        store.remove_item(&local_slot_key(sid));
        let Some(world_id) = slot.and_then(|s| s.world_id) else {
            return;
        };
        let still_used = (1..=3u8).any(|other| {
            other != sid
                && read_local_slot(store, other)
                    .and_then(|s| s.world_id)
                    .as_deref()
                    == Some(world_id.as_str())
        });
        if still_used {
            return;
        }
        self.delete_save_slot(store, &world_id);
    }

    /// Fills empty numbered slots from `cozy_meta_*` saves not already in a slot. Writes `cozy_slot_n` only.
    pub fn materialize_slot_cards(
        &self,
        store: &mut dyn KeyValueStore,
    ) -> Vec<Option<LocalSaveSlot>> {
        let mut cards = self.list_local_slots(store);
        let mut used: Vec<String> = cards
            .iter()
            .flatten()
            .filter_map(|c| c.world_id.clone())
            .collect();
        let legacy: Vec<Value> = self
            .list_slots(store)
            .into_iter()
            .filter(|s| {
                s.get("worldId")
                    .and_then(Value::as_str)
                    .is_some_and(|w| !w.is_empty() && !used.iter().any(|u| u == w))
            })
            .collect();
        let mut li = 0;
        #[allow(clippy::needless_range_loop)]
        for index in 0..cards.len() {
            if li >= legacy.len() {
                break;
            }
            if cards[index].is_some() {
                continue;
            }
            let meta = &legacy[li];
            li += 1;
            let slot_id = (index + 1) as u8;
            let world_id = meta["worldId"].as_str().unwrap_or_default().to_string();
            let summary = read_stored_world_summary(store, &world_id);
            let player_name = summary
                .player_name
                .clone()
                .or_else(|| opt_string(meta.get("playerName")));
            let play = summary.play_time_minutes.or_else(|| {
                meta.get("playTime")
                    .and_then(Value::as_f64)
                    .filter(|p| *p > 0.0)
            });
            let slot = LocalSaveSlot {
                slot_id,
                world_id: Some(world_id.clone()),
                farm_name: summary.farm_name,
                player_name,
                date: summary.date,
                gold: summary.gold,
                play_time_minutes: play,
                thumbnail_data_url: summary.thumbnail_data_url,
            };
            store.set_item(
                &local_slot_key(slot_id),
                &serde_json::to_string(&slot).unwrap_or_default(),
            );
            cards[index] = Some(overlay_summary(store, slot));
            used.push(world_id);
        }
        cards
    }

    pub fn delete_save_slot(&mut self, store: &mut dyn KeyValueStore, world_id: &str) {
        self.save_slots.retain(|(k, _)| k != world_id);
        self.persist_slots(store);
        store.remove_item(&world_key(world_id));
        store.remove_item(&meta_key(world_id));
    }

    fn load_save_slots(&mut self, store: &dyn KeyValueStore) {
        let Some(raw) = store.get_item(SLOTS_KEY).filter(|r| !r.is_empty()) else {
            return;
        };
        let Ok(Value::Array(slots)) = serde_json::from_str::<Value>(&raw) else {
            return;
        };
        for slot in slots {
            if let Some(w) = slot
                .get("worldId")
                .and_then(Value::as_str)
                .filter(|w| !w.is_empty())
            {
                let w = w.to_string();
                self.set_slot(&w, slot);
            }
        }
    }

    // ---- cloud sync (fetch itself stays in TS)

    /// False when a sync is already running (the TS returns false); otherwise marks syncing.
    pub fn begin_cloud_sync(&mut self) -> bool {
        if self.cloud_sync_status.syncing {
            return false;
        }
        self.cloud_sync_status.syncing = true;
        true
    }

    /// (url, JSON body) for the POST. The glue calls `save_world` first.
    pub fn cloud_sync_request(&self, world: &Value, now_ms: f64) -> (String, String) {
        let body = json!({ "deviceId": self.device_id, "worldId": world.get("id"), "data": world, "timestamp": num_value(now_ms) });
        (self.cloud_endpoint.clone(), body.to_string())
    }

    /// `result`: `Err(message)` for a non-ok response (`Cloud sync failed: <statusText>`) or a thrown error.
    pub fn finish_cloud_sync(&mut self, result: Result<(), String>, now_ms: f64) -> bool {
        let ok = match result {
            Ok(()) => {
                self.cloud_sync_status.last_sync = now_ms;
                self.cloud_sync_status.last_error = None;
                true
            }
            Err(msg) => {
                self.cloud_sync_status.last_error = Some(msg);
                false
            }
        };
        self.cloud_sync_status.syncing = false;
        ok
    }

    pub fn cloud_restore_url(&self, world_id: &str) -> String {
        format!("{}/{}", self.cloud_endpoint, world_id)
    }

    /// Saves `response["data"]` locally and returns it.
    pub fn finish_cloud_restore(
        &mut self,
        store: &mut dyn KeyValueStore,
        response: &Value,
        now_ms: f64,
    ) -> Option<Value> {
        let world = response.get("data")?.clone();
        self.save_world(store, &world, now_ms);
        Some(world)
    }

    pub fn get_sync_status(&self) -> &CloudSyncStatus {
        &self.cloud_sync_status
    }

    /// Data URL (`data:application/json;base64,...`), or `None` (missing world, or non-Latin-1 text like `btoa`).
    pub fn export_save(&self, store: &dyn KeyValueStore, world_id: &str) -> Option<String> {
        let world = self.load_world(store, world_id)?;
        let text = serde_json::to_string_pretty(&world).ok()?;
        Some(format!("data:application/json;base64,{}", btoa(&text)?))
    }

    /// Accepts JSON text or a data URL; saves the world and creates its slot.
    pub fn import_save(
        &mut self,
        store: &mut dyn KeyValueStore,
        source: &str,
        now_ms: f64,
    ) -> Option<Value> {
        let content = read_import_text(source).ok()?;
        let world: Value = serde_json::from_str(&content).ok()?;
        self.save_world(store, &world, now_ms);
        self.create_save_slot(store, &world, now_ms);
        Some(world)
    }

    pub fn clear_all_data(&mut self, store: &mut dyn KeyValueStore) {
        for key in store.keys() {
            if key.starts_with(WORLD_PREFIX)
                || key.starts_with(META_PREFIX)
                || key.starts_with(LOCAL_SLOT_PREFIX)
            {
                store.remove_item(&key);
            }
        }
        store.remove_item(SLOTS_KEY);
        self.save_slots.clear();
    }

    pub fn save_setting(&self, store: &mut dyn KeyValueStore, key: &str, value: &str) {
        store.set_item(&format!("{SETTING_PREFIX}{key}"), value);
    }

    pub fn get_setting(&self, store: &dyn KeyValueStore, key: &str) -> Option<String> {
        store
            .get_item(&format!("{SETTING_PREFIX}{key}"))
            .filter(|s| !s.is_empty())
    }

    pub fn save_economy_state(&self, store: &mut dyn KeyValueStore, state: &Value) {
        self.save_setting(store, "economy_data", &state.to_string());
    }

    pub fn load_economy_state(&self, store: &dyn KeyValueStore) -> Option<Value> {
        let data = self.get_setting(store, "economy_data")?;
        serde_json::from_str(&data).ok()
    }
}

/// Test/inspection helper: all entries of a store sorted by key.
pub fn dump(store: &dyn KeyValueStore) -> BTreeMap<String, String> {
    store
        .keys()
        .into_iter()
        .filter_map(|k| store.get_item(&k).map(|v| (k, v)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_slot(slot_id: u8) -> LocalSaveSlot {
        LocalSaveSlot {
            slot_id,
            world_id: None,
            farm_name: None,
            player_name: None,
            date: None,
            gold: None,
            play_time_minutes: None,
            thumbnail_data_url: None,
        }
    }

    #[test]
    fn saves_loads_and_lists_slot() {
        let mut st = MemoryStore::default();
        let mut m = PersistenceManager::new(None);
        let world = json!({"id": "slot1", "createdAt": 5, "lastPlayedAt": 6, "player": {"name": "Ben", "level": 5}});
        m.initialize(&mut st, 1.0, &mut || 0.5);
        m.save_world(&mut st, &world, 100.0);
        assert_eq!(st.get_item("cozy_save_slot1").unwrap(), world.to_string());
        let loaded = m.load_world(&st, "slot1").unwrap();
        assert_eq!(loaded["player"]["stamina"], 100);
        assert_eq!(loaded["farmPlots"], json!([]));
        assert_eq!(loaded["buildings"], json!([]));
        m.create_save_slot(&mut st, &world, 7.0);
        let slots = m.get_save_slots();
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0]["worldId"], "slot1");
        assert_eq!(slots[0]["playerName"], "Ben");
        assert_eq!(slots[0]["level"], 5);
    }

    #[test]
    fn load_world_defaults_and_corruption() {
        let mut st = MemoryStore::default();
        let m = PersistenceManager::new(None);
        st.set_item(
            "cozy_save_a",
            &json!({"id": "a", "player": {"name": "Ben", "level": 2}, "farmPlots": [{"id": "p"}], "buildings": [{"id": "b"}]})
                .to_string(),
        );
        let l = m.load_world(&st, "a").unwrap();
        assert_eq!(l["player"]["stamina"], 100);
        assert_eq!(l["buildings"], json!([{"id": "b"}]));
        st.set_item(
            "cozy_save_b",
            &json!({"id": "b", "player": {"stamina": 40}, "farmPlots": []}).to_string(),
        );
        let l = m.load_world(&st, "b").unwrap();
        assert_eq!(l["buildings"], json!([]));
        assert_eq!(l["player"]["stamina"], 40);
        st.set_item("cozy_save_c", "{not json");
        assert!(m.load_world(&st, "c").is_none());
        assert!(m.load_world(&st, "missing").is_none());
        st.set_item("cozy_save_d", "{\"id\":\"d\"}");
        assert_eq!(m.load_world(&st, "d").unwrap()["player"]["name"], "Farmer");
    }

    #[test]
    fn meta_keeps_created_at() {
        let mut st = MemoryStore::default();
        let mut m = PersistenceManager::new(None);
        let world = json!({"id": "s1", "player": {"name": "Ben", "level": 5}});
        m.save_world(&mut st, &world, 1000.0);
        let first = m.list_slots(&st);
        assert_eq!(first[0]["createdAt"], 1000);
        st.set_item("cozy_save_s1", "{not a world");
        m.save_world(
            &mut st,
            &json!({"id": "s1", "player": {"name": "Ben", "level": 8}}),
            2000.0,
        );
        let slot = &m.list_slots(&st)[0];
        assert_eq!(slot["createdAt"], 1000);
        assert_eq!(slot["level"], 8);
        assert_eq!(slot["playTime"], 0);
        assert_eq!(slot["lastPlayedAt"], 2000);
    }

    #[test]
    fn three_slots_cards_and_delete() {
        let mut st = MemoryStore::default();
        let legacy_save = json!({"id": "legacy", "player": {"name": "Ren", "coins": 80}, "season": "winter", "totalDaysPlayed": 112}).to_string();
        let legacy_meta = json!({"id": "legacy", "worldId": "legacy", "playerName": "Ren", "createdAt": 1, "lastPlayedAt": 9, "playTime": 0, "level": 2}).to_string();
        st.set_item("cozy_save_legacy", &legacy_save);
        st.set_item("cozy_meta_legacy", &legacy_meta);
        st.set_item("cozy_save_keep", "{\"id\":\"keep\"}");
        let summer = json!({"id": "world-summer", "player": {"name": "Ren", "level": 2, "coins": 80, "playTime": 180}, "season": "summer", "totalDaysPlayed": 30, "farmName": "River Bend"});
        let autumn = json!({"id": "world-autumn", "player": {"name": "Quinn", "level": 1, "coins": 12, "playTime": 60}, "season": "autumn", "totalDaysPlayed": 0});
        let mut m = PersistenceManager::new(None);
        let s1 = m
            .save_local_slot(
                &mut st,
                1.0,
                &summer,
                None,
                Some("memory://slot-thumb"),
                10.0,
            )
            .unwrap();
        let s2 = m
            .save_local_slot(&mut st, 2.0, &autumn, None, None, 11.0)
            .unwrap();
        assert_eq!(
            (s1.date.as_deref(), s1.gold, s1.play_time_minutes),
            (Some("Year 1, Summer 3"), Some(80.0), Some(3.0))
        );
        assert_eq!(s1.farm_name.as_deref(), Some("River Bend"));
        assert_eq!(s2.date.as_deref(), Some("Year 1, Autumn 1"));
        assert!(s2.thumbnail_data_url.is_none());
        assert!(
            !st.get_item("cozy_save_world-summer")
                .unwrap()
                .contains("memory://slot-thumb")
        );
        let cards = m.list_local_slots(&st);
        assert_eq!(cards.len(), 3);
        assert!(cards[2].is_none());
        let c = local_slot_card_content(cards[0].as_ref());
        assert_eq!(c.title, "River Bend");
        assert_eq!(c.player_name.as_deref(), Some("Ren"));
        assert_eq!(c.date_label.as_deref(), Some("Date: Year 1, Summer 3"));
        assert_eq!(c.gold_label.as_deref(), Some("Gold: 80"));
        assert_eq!(c.play_time_label.as_deref(), Some("Play time: 3 min"));
        assert_eq!(c.thumbnail_data_url.as_deref(), Some("memory://slot-thumb"));
        let empty = local_slot_card_content(None);
        assert_eq!(
            (empty.occupied, empty.title.as_str()),
            (false, "Empty Slot")
        );
        let mut m2 = PersistenceManager::new(None);
        assert_eq!(m2.load_local_slot(&st, 1.0).unwrap()["id"], "world-summer");
        assert!(m2.load_local_slot(&st, 3.0).is_none());
        assert_eq!(m2.load_world(&st, "legacy").unwrap()["id"], "legacy");
        m2.delete_local_slot(&mut st, 1.0);
        assert!(st.get_item("cozy_slot_1").is_none());
        assert!(st.get_item("cozy_save_world-summer").is_none());
        assert!(st.get_item("cozy_meta_world-summer").is_none());
        assert!(st.get_item("cozy_save_world-autumn").is_some());
        assert_eq!(st.get_item("cozy_save_legacy").unwrap(), legacy_save);
        assert_eq!(st.get_item("cozy_meta_legacy").unwrap(), legacy_meta);
        assert!(st.get_item("cozy_save_keep").is_some());
    }

    #[test]
    fn legacy_meta_copied_into_empty_slots() {
        let mut st = MemoryStore::default();
        let save_raw = json!({"id": "legacy", "farmName": "River Bend", "player": {"name": "Ren", "coins": 80, "playTime": 120}, "season": "winter", "totalDaysPlayed": 112}).to_string();
        let meta_raw = json!({"id": "legacy", "worldId": "legacy", "playerName": "Ren", "createdAt": 1, "lastPlayedAt": 4, "playTime": 0, "level": 2}).to_string();
        st.set_item("cozy_save_legacy", &save_raw);
        st.set_item("cozy_meta_legacy", &meta_raw);
        st.set_item("cozy_meta_older", &json!({"id": "older", "worldId": "older", "playerName": "Quinn", "createdAt": 1, "lastPlayedAt": 1, "playTime": 0, "level": 1}).to_string());
        st.set_item(
            "cozy_save_older",
            &json!({"id": "older", "player": {"name": "Quinn", "coins": 12}}).to_string(),
        );
        let mut m = PersistenceManager::new(None);
        let cards = m.materialize_slot_cards(&mut st);
        assert_eq!(st.get_item("cozy_save_legacy").unwrap(), save_raw);
        let c0 = cards[0].clone().unwrap();
        assert_eq!(c0.world_id.as_deref(), Some("legacy"));
        assert_eq!(c0.farm_name.as_deref(), Some("River Bend"));
        assert_eq!((c0.gold, c0.play_time_minutes), (Some(80.0), Some(2.0)));
        assert_eq!(c0.date.as_deref(), Some("Year 2, Winter 1"));
        let c1 = cards[1].clone().unwrap();
        assert_eq!(
            (c1.world_id.as_deref(), c1.player_name.as_deref(), c1.gold),
            (Some("older"), Some("Quinn"), Some(12.0))
        );
        assert!(cards[2].is_none());
        let slot_raw = st.get_item("cozy_slot_1");
        m.materialize_slot_cards(&mut st);
        assert_eq!(st.get_item("cozy_slot_1"), slot_raw);
        m.delete_local_slot(&mut st, 1.0);
        assert!(
            st.get_item("cozy_save_legacy").is_none() && st.get_item("cozy_meta_legacy").is_none()
        );
        assert!(
            st.get_item("cozy_save_older").is_some() && st.get_item("cozy_meta_older").is_some()
        );
    }

    #[test]
    fn shows_only_stored_metadata() {
        let mut st = MemoryStore::default();
        st.set_item(
            "cozy_slot_2",
            &json!({"slotId": 2, "playerName": "Ren"}).to_string(),
        );
        st.set_item("cozy_slot_1", "{not json");
        st.set_item("cozy_slot_3", &json!({"slotId": 3, "worldId": "partial", "playerName": "Quinn", "gold": 0, "playTimeMinutes": 0, "date": "Market Day"}).to_string());
        st.set_item("cozy_save_partial", "{not json");
        st.set_item(
            "cozy_slot_4",
            &json!({"slotId": 4, "playerName": "Ren", "gold": 80}).to_string(),
        );
        let mut m = PersistenceManager::new(None);
        let cards = m.list_local_slots(&st);
        assert!(cards[0].is_none());
        assert_eq!(
            cards[1],
            Some(LocalSaveSlot {
                player_name: Some("Ren".into()),
                ..empty_slot(2)
            })
        );
        let c = local_slot_card_content(cards[1].as_ref());
        assert_eq!((c.occupied, c.title.as_str()), (true, "Ren"));
        assert_eq!(
            local_slot_card_content(cards[2].as_ref())
                .gold_label
                .as_deref(),
            Some("Gold: 0")
        );
        let minutes_only = json!({"id": "minutes", "player": {"name": "Ren", "stats": {"total_play_time": 120000}}});
        m.save_local_slot(&mut st, 1.0, &minutes_only, None, None, 1.0);
        let c1 = m.list_local_slots(&st)[0].clone().unwrap();
        assert_eq!((c1.play_time_minutes, c1.gold), (Some(2.0), None));
        let explicit = json!({"id": "dated", "date": "Harvest Eve", "player": {"name": "Quinn", "coins": 4, "playTime": 0, "stats": {"total_play_time": 120000}}});
        m.save_local_slot(&mut st, 1.0, &explicit, None, None, 2.0);
        let c1 = m.list_local_slots(&st)[0].clone().unwrap();
        assert_eq!(
            (c1.date.as_deref(), c1.gold, c1.play_time_minutes),
            (Some("Harvest Eve"), Some(4.0), Some(0.0))
        );
        assert!(
            m.save_local_slot(&mut st, 4.0, &explicit, None, None, 3.0)
                .is_none()
        );
        assert!(m.load_local_slot(&st, 0.0).is_none());
    }

    #[test]
    fn shared_world_survives_one_slot_delete() {
        let mut st = MemoryStore::default();
        let world = json!({"id": "shared", "player": {"name": "Ren", "coins": 8, "playTime": 60}, "season": "spring", "totalDaysPlayed": 0});
        let mut m = PersistenceManager::new(None);
        m.save_local_slot(&mut st, 1.0, &world, None, None, 1.0);
        st.set_item(
            "cozy_slot_2",
            &json!({"slotId": 2, "worldId": "shared", "playerName": "Ren"}).to_string(),
        );
        m.delete_local_slot(&mut st, 2.0);
        assert!(st.get_item("cozy_slot_2").is_none());
        assert!(
            st.get_item("cozy_save_shared").is_some() && st.get_item("cozy_meta_shared").is_some()
        );
        assert_eq!(m.load_local_slot(&st, 1.0).unwrap()["id"], "shared");
        m.delete_local_slot(&mut st, 1.0);
        assert!(
            st.get_item("cozy_save_shared").is_none() && st.get_item("cozy_meta_shared").is_none()
        );
    }

    #[test]
    fn export_import_roundtrip_and_data_urls() {
        let mut st = MemoryStore::default();
        let mut m = PersistenceManager::new(None);
        let world = json!({"id": "x", "player": {"name": "Ben", "level": 1}, "farmPlots": [], "buildings": []});
        m.save_world(&mut st, &world, 1.0);
        let url = m.export_save(&st, "x").unwrap();
        assert!(url.starts_with("data:application/json;base64,"));
        let mut st2 = MemoryStore::default();
        let mut m2 = PersistenceManager::new(None);
        let imported = m2.import_save(&mut st2, &url, 5.0).unwrap();
        assert_eq!(imported["id"], "x");
        assert!(st2.get_item("cozy_save_x").is_some());
        assert_eq!(m2.get_save_slots().len(), 1);
        assert_eq!(
            read_import_text("data:text/plain,%7B%22a%22%3A1%7D").unwrap(),
            "{\"a\":1}"
        );
        assert!(read_import_text("data:nocomma").is_err());
        assert_eq!(read_import_text("plain").unwrap(), "plain");
        assert_eq!(atob(&btoa("hello?").unwrap()).unwrap(), "hello?");
        assert!(btoa("snow\u{2603}").is_none());
        assert!(m2.import_save(&mut st2, "not json", 1.0).is_none());
    }

    #[test]
    fn cloud_state_machine_settings_and_clear() {
        let mut st = MemoryStore::default();
        let mut m = PersistenceManager::new(Some("https://x/sync"));
        m.initialize(&mut st, 123.0, &mut || 0.25);
        assert!(m.device_id.starts_with("device_123_"));
        let mut m2 = PersistenceManager::new(None);
        m2.initialize(&mut st, 999.0, &mut || 0.9);
        assert_eq!(m2.device_id, m.device_id);
        assert!(m.begin_cloud_sync());
        assert!(!m.begin_cloud_sync());
        let world = json!({"id": "w"});
        let (url, body) = m.cloud_sync_request(&world, 50.0);
        assert_eq!(url, "https://x/sync");
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap()["worldId"],
            "w"
        );
        assert!(!m.finish_cloud_sync(Err("Cloud sync failed: Bad".into()), 60.0));
        assert_eq!(
            m.get_sync_status().last_error.as_deref(),
            Some("Cloud sync failed: Bad")
        );
        assert!(!m.get_sync_status().syncing);
        assert!(m.begin_cloud_sync());
        assert!(m.finish_cloud_sync(Ok(()), 70.0));
        assert_eq!(
            (
                m.get_sync_status().last_sync,
                m.get_sync_status().last_error.clone()
            ),
            (70.0, None)
        );
        assert_eq!(m.cloud_restore_url("w"), "https://x/sync/w");
        m.save_setting(&mut st, "k", "v");
        assert_eq!(m.get_setting(&st, "k").as_deref(), Some("v"));
        assert_eq!(m.get_setting(&st, "none"), None);
        m.save_economy_state(&mut st, &json!({"a": 1}));
        assert_eq!(m.load_economy_state(&st), Some(json!({"a": 1})));
        m.save_world(&mut st, &world, 1.0);
        m.clear_all_data(&mut st);
        assert!(st.get_item("cozy_save_w").is_none());
        assert!(st.get_item("cozy_setting_k").is_some());
    }
}
