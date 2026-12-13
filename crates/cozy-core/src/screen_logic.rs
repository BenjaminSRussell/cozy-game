//! Game logic that lived in `IsometricGameScreen.tsx` and `AudioManager.ts`: player movement
//! physics and collision, the stamina gauge and clock HUD views, hotbar selection / layout, and
//! the footstep surface lookup. Views carry theme colour *keys* (`staminaHigh`, `sky`, ...) and
//! booleans; the TypeScript shell maps those to the actual theme values and draws them.
use crate::js_fmt;
use crate::math::{clamp, js_max, js_min, lerp};
use crate::types::{GameWorld, Vector2D, Vector3D};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

// ---------------------------------------------------------------- movement

/// Steady walk speed (world units / s). Empty stamina uses half.
pub const WALK_SPEED: f64 = 4.5;
pub const EXHAUSTED_SPEED_MULTIPLIER: f64 = 0.5;
pub const EXHAUSTED_SPEED: f64 = WALK_SPEED * EXHAUSTED_SPEED_MULTIPLIER;
const VELOCITY_LERP: f64 = 0.2;
/// Cap a late frame so a backgrounded tab cannot fling the player across the map.
pub const MOVE_DT_CAP_SECONDS: f64 = 0.1;
/// Below this, a released key has stopped. The 0.2 lerp never reaches exact zero.
const VELOCITY_STOP_EPSILON: f64 = 0.01;

/// Held movement keys, named by `KeyboardEvent.code`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MovementKeys {
    #[serde(rename = "KeyW")]
    pub key_w: bool,
    #[serde(rename = "KeyA")]
    pub key_a: bool,
    #[serde(rename = "KeyS")]
    pub key_s: bool,
    #[serde(rename = "KeyD")]
    pub key_d: bool,
    #[serde(rename = "ArrowUp")]
    pub arrow_up: bool,
    #[serde(rename = "ArrowDown")]
    pub arrow_down: bool,
    #[serde(rename = "ArrowLeft")]
    pub arrow_left: bool,
    #[serde(rename = "ArrowRight")]
    pub arrow_right: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct InputVector {
    #[serde(rename = "inputX")]
    pub input_x: f64,
    #[serde(rename = "inputY")]
    pub input_y: f64,
}

/// Raw cardinal vector. Right/D is +X, left/A is -X, up/W is +Y, down/S is -Y.
/// Opposing keys cancel. WASD and arrows share an axis instead of stacking.
pub fn movement_input_vector(keys: &MovementKeys) -> InputVector {
    let b = |v: bool| if v { 1.0 } else { 0.0 };
    InputVector {
        input_x: b(keys.key_d || keys.arrow_right) - b(keys.key_a || keys.arrow_left),
        input_y: b(keys.key_w || keys.arrow_up) - b(keys.key_s || keys.arrow_down),
    }
}

/// A centered stick leaves the keyboard vector untouched. A deflected stick replaces it.
pub fn locomotion_input(key_x: f64, key_y: f64, stick_dx: f64, stick_dy: f64) -> InputVector {
    if stick_dx == 0.0 && stick_dy == 0.0 {
        InputVector {
            input_x: key_x,
            input_y: key_y,
        }
    } else {
        InputVector {
            input_x: stick_dx,
            input_y: stick_dy,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerVelocity {
    pub vx: f64,
    pub vy: f64,
    #[serde(default)]
    pub exhausted: bool,
}

/// One smoothing step toward the isometric target.
pub fn step_player_velocity(player: &mut PlayerVelocity, input_x: f64, input_y: f64) {
    let speed = if player.exhausted {
        EXHAUSTED_SPEED
    } else {
        WALK_SPEED
    };
    let target_vx = (input_x - input_y) * speed;
    let target_vy = (input_x + input_y) * (speed * 0.5);
    player.vx = lerp(player.vx, target_vx, VELOCITY_LERP);
    player.vy = lerp(player.vy, target_vy, VELOCITY_LERP);
}

/// Snap a released stick to rest so the player does not creep after the lerp falls below the epsilon.
pub fn settle_stopped_velocity(velocity: &mut PlayerVelocity, has_input: bool) {
    if has_input || velocity.vx.hypot(velocity.vy) >= VELOCITY_STOP_EPSILON {
        return;
    }
    velocity.vx = 0.0;
    velocity.vy = 0.0;
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MovementBlock {
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub width: Option<f64>,
    #[serde(default)]
    pub height: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MovementBounds {
    #[serde(rename = "minX")]
    pub min_x: f64,
    #[serde(rename = "minY")]
    pub min_y: f64,
    #[serde(rename = "maxX")]
    pub max_x: f64,
    #[serde(rename = "maxY")]
    pub max_y: f64,
}

/// A structure with a position and optional `dimensions` / `size`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct StructureFootprint {
    pub position: Vector2D,
    #[serde(default)]
    pub dimensions: Option<Vector2D>,
    #[serde(default)]
    pub size: Option<Vector2D>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FootprintWorld {
    #[serde(default)]
    pub buildings: Option<Vec<StructureFootprint>>,
    #[serde(default)]
    pub home_buildings: Option<Vec<StructureFootprint>>,
    #[serde(default)]
    pub dam_buildings: Option<Vec<StructureFootprint>>,
}

fn block_of(
    position: Vector2D,
    dimensions: Option<Vector2D>,
    size: Option<Vector2D>,
) -> MovementBlock {
    MovementBlock {
        x: position.x,
        y: position.y,
        width: dimensions.or(size).map(|v| v.x),
        height: dimensions.or(size).map(|v| v.y),
    }
}

pub fn movement_blocks(world: &FootprintWorld) -> Vec<MovementBlock> {
    [
        &world.buildings,
        &world.home_buildings,
        &world.dam_buildings,
    ]
    .into_iter()
    .flatten()
    .flatten()
    .map(|s| block_of(s.position, s.dimensions, s.size))
    .collect()
}

fn v2(p: Vector3D) -> Vector2D {
    Vector2D { x: p.x, y: p.y }
}

fn size_extra(extra: &serde_json::Map<String, Value>) -> Option<Vector2D> {
    serde_json::from_value(extra.get("size")?.clone()).ok()
}

/// Collision blocks of the live game world (buildings, home buildings, dams).
pub fn movement_blocks_of_world(world: &GameWorld) -> Vec<MovementBlock> {
    let mut blocks = Vec::with_capacity(world.buildings.len() + world.home_buildings.len());
    for b in &world.buildings {
        blocks.push(block_of(v2(b.position), b.dimensions, size_extra(&b.extra)));
    }
    for h in &world.home_buildings {
        let b = &h.base;
        blocks.push(block_of(v2(b.position), b.dimensions, size_extra(&b.extra)));
    }
    for d in &world.dam_buildings {
        blocks.push(block_of(v2(d.position), d.dimensions, Some(d.size)));
    }
    blocks
}

/// True when the point is inside the map and its tile is not occupied by a structure.
pub fn can_occupy(x: f64, y: f64, blocks: &[MovementBlock], bounds: &MovementBounds) -> bool {
    if x < bounds.min_x || y < bounds.min_y || x >= bounds.max_x || y >= bounds.max_y {
        return false;
    }
    let tx = x.floor();
    let ty = y.floor();
    !blocks.iter().any(|block| {
        let width = js_max(1.0, block.width.unwrap_or(1.0).floor());
        let height = js_max(1.0, block.height.unwrap_or(1.0).floor());
        let ox = block.x.floor();
        let oy = block.y.floor();
        tx >= ox && tx < ox + width && ty >= oy && ty < oy + height
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Position3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// Integrate velocity in world units per second, per axis. A blocked axis stays put so a wall
/// stops that component without cancelling the free one.
pub fn next_player_position(
    position: Position3,
    velocity: &PlayerVelocity,
    dt: f64,
    blocks: &[MovementBlock],
    bounds: &MovementBounds,
) -> Position3 {
    let mut x = position.x;
    let mut y = position.y;
    let try_x = position.x + velocity.vx * dt;
    if can_occupy(try_x, position.y, blocks, bounds) {
        x = try_x;
    }
    let try_y = position.y + velocity.vy * dt;
    if can_occupy(x, try_y, blocks, bounds) {
        y = try_y;
    }
    Position3 {
        x,
        y,
        z: position.z,
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct MoveTickInput {
    #[serde(default)]
    pub velocity: PlayerVelocity,
    #[serde(default)]
    pub keys: MovementKeys,
    /// Floating-stick axes (`0, 0` when centered or released).
    #[serde(default)]
    pub stick: StickAxes,
    pub position: Position3,
    /// Frame time in seconds; capped at [`MOVE_DT_CAP_SECONDS`]. Zero or less advances nothing.
    pub dt: f64,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct StickAxes {
    #[serde(default)]
    pub dx: f64,
    #[serde(default)]
    pub dy: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct MoveTickOutput {
    pub vx: f64,
    pub vy: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// The position changed and the shell should commit it with `movePlayer`.
    pub moved: bool,
    /// Distance covered this frame (for footstep cadence).
    pub traveled: f64,
}

/// One frame of walking: input vector -> velocity smoothing -> per-axis collision.
pub fn move_tick(
    input: &MoveTickInput,
    blocks: &[MovementBlock],
    bounds: &MovementBounds,
) -> MoveTickOutput {
    let mut motion = input.velocity;
    let p = input.position;
    let idle = MoveTickOutput {
        vx: motion.vx,
        vy: motion.vy,
        x: p.x,
        y: p.y,
        z: p.z,
        moved: false,
        traveled: 0.0,
    };
    if input.dt <= 0.0 || input.dt.is_nan() {
        return idle;
    }
    let dt = js_min(input.dt, MOVE_DT_CAP_SECONDS);
    let keys = movement_input_vector(&input.keys);
    let v = locomotion_input(keys.input_x, keys.input_y, input.stick.dx, input.stick.dy);
    step_player_velocity(&mut motion, v.input_x, v.input_y);
    settle_stopped_velocity(&mut motion, v.input_x != 0.0 || v.input_y != 0.0);
    let mut out = MoveTickOutput {
        vx: motion.vx,
        vy: motion.vy,
        ..idle
    };
    if motion.vx != 0.0 || motion.vy != 0.0 {
        let next = next_player_position(p, &motion, dt, blocks, bounds);
        if next.x != p.x || next.y != p.y {
            out.x = next.x;
            out.y = next.y;
            out.moved = true;
            out.traveled = (next.x - p.x).hypot(next.y - p.y);
        }
    }
    out
}

// ---------------------------------------------------------------- stamina gauge

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StaminaGaugeView {
    /// (current / max) * 100, clamped to 0-100.
    pub fill_percent: f64,
    pub fill_height: String,
    /// Theme colour key: `staminaHigh`, `staminaMid` or `staminaLow`.
    pub color_key: &'static str,
    pub pulse: bool,
    pub label: String,
}

/// Above 50% emerald, 20% through 50% amber, below 20% crimson and pulsing.
pub fn stamina_gauge_view(current_stamina: f64, max_stamina: f64) -> StaminaGaugeView {
    let current = if current_stamina.is_finite() {
        current_stamina
    } else {
        0.0
    };
    let max = if max_stamina.is_finite() && max_stamina > 0.0 {
        max_stamina
    } else {
        0.0
    };
    let fill_percent = if max > 0.0 {
        js_min(100.0, js_max(0.0, (current / max) * 100.0))
    } else {
        0.0
    };
    let color_key = if fill_percent > 50.0 {
        "staminaHigh"
    } else if fill_percent >= 20.0 {
        "staminaMid"
    } else {
        "staminaLow"
    };
    StaminaGaugeView {
        fill_percent,
        fill_height: format!("{}%", js_fmt::num(fill_percent)),
        color_key,
        pulse: fill_percent < 20.0,
        label: format!(
            "{} / {}",
            js_fmt::num(js_fmt::round(current_stamina)),
            js_fmt::num(max_stamina)
        ),
    }
}

// ---------------------------------------------------------------- clock HUD

const WEEKDAY_LABELS: [&str; 7] = ["Mon.", "Tue.", "Wed.", "Thu.", "Fri.", "Sat.", "Sun."];

/// `world.season` stays autumn; the badge says Fall.
pub fn season_badge(season: &str) -> Option<&'static str> {
    Some(match season {
        "spring" => "\u{1F338} Spring",
        "summer" => "\u{2600}\u{FE0F} Summer",
        "autumn" => "\u{1F342} Fall",
        "winter" => "\u{2744}\u{FE0F} Winter",
        _ => return None,
    })
}

/// Monday is day 0 of the existing day counter. The number shown is that counter.
pub fn weekday_date_label(day: f64) -> String {
    let day_number = if day.is_finite() { day.trunc() } else { 0.0 };
    let index = (((day_number % 7.0) + 7.0) % 7.0) as usize;
    format!("{} {}", WEEKDAY_LABELS[index], js_fmt::num(day_number))
}

/// Same wrap as `TimeSystem.getTimeString`: reads minutes since midnight and does not advance them.
pub fn format_day_time(day_time: f64) -> String {
    let total_mins = day_time % 1440.0;
    let hour = (total_mins / 60.0).floor() % 24.0;
    let minute = (total_mins % 60.0).floor();
    let period = if hour >= 12.0 { "PM" } else { "AM" };
    let rem = hour % 12.0;
    let display_hour = if rem == 0.0 || rem.is_nan() {
        12.0
    } else {
        rem
    };
    let minute = js_fmt::num(minute);
    format!(
        "{}:{minute:0>2} {period}",
        js_fmt::num(display_hour),
        minute = minute
    )
}

/// `Number.prototype.toLocaleString('en-US')`: grouped integers, at most three decimals.
fn locale_en_us(amount: f64) -> String {
    let negative = amount < 0.0;
    let fixed = format!("{:.3}", amount.abs());
    let (int_part, frac) = fixed.split_once('.').unwrap_or((&fixed, ""));
    let mut grouped = String::new();
    for (i, ch) in int_part.chars().enumerate() {
        if i > 0 && (int_part.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let frac = frac.trim_end_matches('0');
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    out.push_str(&grouped);
    if !frac.is_empty() {
        out.push('.');
        out.push_str(frac);
    }
    out
}

pub fn format_gold(coins: f64) -> String {
    let amount = if coins.is_finite() { coins } else { 0.0 };
    format!("\u{1F4B0} {}g", locale_en_us(amount))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClockHudView {
    pub weekday_date: String,
    pub season_badge: Option<&'static str>,
    pub clock: String,
    pub gold: String,
}

pub fn clock_hud_view(season: &str, day_time: f64, day: f64, coins: f64) -> ClockHudView {
    ClockHudView {
        weekday_date: weekday_date_label(day),
        season_badge: season_badge(season),
        clock: format_day_time(day_time),
        gold: format_gold(coins),
    }
}

// ---------------------------------------------------------------- hotbar

/// Ten inventory slots. Keys 1-9 then 0 select indexes 0-9.
pub const HOTBAR_SLOT_COUNT: usize = 10;
const HOTBAR_KEY_LABELS: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
const HOTBAR_TOOL_ORDER: [&str; 5] = ["hoe", "watering_can", "axe", "pickaxe", "scythe"];
const HOTBAR_TOOL_ICON_KEYS: [&str; 5] = ["watering_can", "pickaxe", "scythe", "hoe", "axe"];
/// Insertion order matters: the substring fallback walks this list top to bottom.
const HOTBAR_ICONS: [(&str, &str); 27] = [
    ("watering_can", "\u{1F4A7}"),
    ("pickaxe", "\u{26CF}\u{FE0F}"),
    ("scythe", "\u{1F33E}"),
    ("hoe", "\u{1FAB4}"),
    ("axe", "\u{1FA93}"),
    ("hay", "\u{1F33E}"),
    ("wheat", "\u{1F33E}"),
    ("carrot", "\u{1F955}"),
    ("tomato", "\u{1F345}"),
    ("corn", "\u{1F33D}"),
    ("potato", "\u{1F954}"),
    ("apple", "\u{1F34E}"),
    ("lettuce", "\u{1F96C}"),
    ("onion", "\u{1F9C5}"),
    ("garlic", "\u{1F9C4}"),
    ("pumpkin", "\u{1F383}"),
    ("strawberry", "\u{1F353}"),
    ("blueberries", "\u{1FAD0}"),
    ("wood", "\u{1FAB5}"),
    ("stone", "\u{1FAA8}"),
    ("iron", "\u{2699}\u{FE0F}"),
    ("gold", "\u{2728}"),
    ("seed", "\u{1F331}"),
    ("egg", "\u{1F95A}"),
    ("milk", "\u{1F95B}"),
    ("wool", "\u{1F9F6}"),
    ("fertilizer", "\u{1F9EA}"),
];

fn icon_for(key: &str) -> Option<&'static str> {
    HOTBAR_ICONS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, i)| *i)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HotbarSlotItem {
    pub id: Option<String>,
    pub name: Option<String>,
    pub quantity: Option<f64>,
    pub sprite_id: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub tool_type: Option<String>,
    pub durability: Option<f64>,
    pub max_durability: Option<f64>,
    pub water_level: Option<f64>,
    pub max_water: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotbarMeterView {
    /// `durability` or `water`.
    pub kind: &'static str,
    pub percent: f64,
    pub width: String,
    /// Theme colour key: `sage` (durability) or `sky` (water).
    pub color_key: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotbarSlotView {
    pub index: usize,
    pub key_label: &'static str,
    pub empty: bool,
    pub selected: bool,
    pub icon: Option<String>,
    pub quantity_label: Option<String>,
    pub meter: Option<HotbarMeterView>,
    pub accessibility_label: String,
}

fn finite(v: Option<f64>) -> Option<f64> {
    v.filter(|n| n.is_finite())
}

fn clamp_percent(value: f64) -> f64 {
    if !value.is_finite() {
        0.0
    } else {
        clamp(value, 0.0, 100.0)
    }
}

fn ratio_percent(current: f64, max: Option<f64>, fallback_max: f64) -> f64 {
    let cap = match finite(max) {
        Some(m) if m > 0.0 => m,
        _ => fallback_max,
    };
    clamp_percent((current / cap) * 100.0)
}

/// Top-row 1-0 and numpad 1-0. Movement codes stay with the walk handler.
pub fn hotbar_slot_from_key(code: &str, key: Option<&str>) -> Option<usize> {
    for prefix in ["Digit", "Numpad"] {
        if let Some(d) = code.strip_prefix(prefix) {
            let mut chars = d.chars();
            if let (Some(c), None) = (chars.next(), chars.next()) {
                if c == '0' {
                    return Some(9);
                }
                if ('1'..='9').contains(&c) {
                    return Some(c as usize - '1' as usize);
                }
            }
        }
    }
    let key = key?;
    if key == "0" {
        return Some(9);
    }
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if ('1'..='9').contains(&c) => Some(c as usize - '1' as usize),
        _ => None,
    }
}

pub fn select_hotbar_slot(index: f64) -> usize {
    if !index.is_finite() {
        return 0;
    }
    let slot = index.trunc();
    if slot < 0.0 {
        0
    } else if slot >= HOTBAR_SLOT_COUNT as f64 {
        HOTBAR_SLOT_COUNT - 1
    } else {
        slot as usize
    }
}

/// Positive deltaY (wheel down) is the next slot. Magnitude still moves one slot.
pub fn hotbar_wheel_delta(delta_y: f64) -> i32 {
    if !delta_y.is_finite() || delta_y == 0.0 {
        0
    } else if delta_y > 0.0 {
        1
    } else {
        -1
    }
}

pub fn cycle_hotbar_slot(current: f64, delta: f64) -> usize {
    if !delta.is_finite() || delta == 0.0 {
        return select_hotbar_slot(current);
    }
    let step: i64 = if delta > 0.0 { 1 } else { -1 };
    let n = HOTBAR_SLOT_COUNT as i64;
    ((select_hotbar_slot(current) as i64 + step + n) % n) as usize
}

fn is_direct_icon(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.contains('/') || trimmed.contains('.') {
        return false;
    }
    !trimmed.chars().any(|c| c.is_ascii_alphanumeric())
}

pub fn hotbar_item_icon(item: &HotbarSlotItem) -> String {
    let sprite = item.sprite_id.as_deref().map(str::trim).unwrap_or("");
    if !sprite.is_empty() && is_direct_icon(sprite) {
        return sprite.to_string();
    }
    let fields: Vec<String> = [&item.tool_type, &item.sprite_id, &item.id, &item.name]
        .into_iter()
        .filter_map(|f| f.as_deref().filter(|s| !s.is_empty()))
        .map(str::to_lowercase)
        .collect();
    for normalized in &fields {
        for key in HOTBAR_TOOL_ICON_KEYS {
            if normalized.contains(key) {
                return icon_for(key).unwrap().to_string();
            }
        }
    }
    for normalized in &fields {
        if let Some(icon) = icon_for(normalized) {
            return icon.to_string();
        }
        for part in normalized
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|p| !p.is_empty())
        {
            if let Some(icon) = icon_for(part) {
                return icon.to_string();
            }
        }
        for (key, icon) in HOTBAR_ICONS {
            if key.contains('_') {
                continue;
            }
            if normalized.contains(key) {
                return icon.to_string();
            }
        }
    }
    "\u{1F4E6}".to_string()
}

fn is_water_container(item: &HotbarSlotItem) -> bool {
    if item.tool_type.as_deref() == Some("watering_can") {
        return true;
    }
    let blob = format!(
        "{} {} {} {}",
        item.tool_type.as_deref().unwrap_or(""),
        item.sprite_id.as_deref().unwrap_or(""),
        item.name.as_deref().unwrap_or(""),
        item.id.as_deref().unwrap_or("")
    )
    .to_lowercase();
    blob.contains("watering")
}

fn meter(kind: &'static str, percent: f64, color_key: &'static str) -> HotbarMeterView {
    HotbarMeterView {
        kind,
        percent,
        width: format!("{}%", js_fmt::num(percent)),
        color_key,
    }
}

/// Durability for tools. Watering cans and explicit waterLevel use the water bar.
pub fn hotbar_meter(item: &HotbarSlotItem) -> Option<HotbarMeterView> {
    if let Some(level) = finite(item.water_level) {
        return Some(meter(
            "water",
            ratio_percent(level, item.max_water, 100.0),
            "sky",
        ));
    }
    let durability = finite(item.durability)?;
    let percent = ratio_percent(durability, item.max_durability, 100.0);
    Some(if is_water_container(item) {
        meter("water", percent, "sky")
    } else {
        meter("durability", percent, "sage")
    })
}

pub fn hotbar_layout(items: &[Option<HotbarSlotItem>], selected_index: f64) -> Vec<HotbarSlotView> {
    let selected = select_hotbar_slot(selected_index);
    HOTBAR_KEY_LABELS
        .iter()
        .enumerate()
        .map(|(index, &key_label)| {
            let item = items.get(index).and_then(Option::as_ref);
            let is_selected = index == selected;
            let meter = item.and_then(hotbar_meter);
            let quantity_label = item.and_then(|i| finite(i.quantity)).map(|q| {
                let t = q.trunc();
                js_fmt::num(if t <= 0.0 { 0.0 } else { t })
            });
            let name = item
                .and_then(|i| i.name.as_deref())
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or(if item.is_some() { "item" } else { "" });
            let detail = if item.is_some() {
                format!(
                    "{name}{}{}",
                    quantity_label
                        .as_ref()
                        .map(|q| format!(", stack {q}"))
                        .unwrap_or_default(),
                    meter
                        .as_ref()
                        .map(|m| format!(", {} {}%", m.kind, js_fmt::num(js_fmt::round(m.percent))))
                        .unwrap_or_default()
                )
            } else {
                "empty".to_string()
            };
            HotbarSlotView {
                index,
                key_label,
                empty: item.is_none(),
                selected: is_selected,
                icon: item.map(hotbar_item_icon),
                quantity_label,
                meter,
                accessibility_label: format!(
                    "Hotbar slot {key_label}, {detail}{}",
                    if is_selected { ", selected" } else { "" }
                ),
            }
        })
        .collect()
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct HotbarPlayer {
    pub inventory: Option<Vec<Option<HotbarSlotItem>>>,
    pub tools: Option<BTreeMap<String, Option<HotbarSlotItem>>>,
}

/// Inventory keeps its own indexes. Equipped tools fill leftover slots so a durability or water
/// bar is visible without a second inventory list.
pub fn hotbar_items_from_player(player: &HotbarPlayer) -> Vec<Option<HotbarSlotItem>> {
    let inventory = player.inventory.as_deref().unwrap_or(&[]);
    let mut slots: Vec<Option<HotbarSlotItem>> = (0..HOTBAR_SLOT_COUNT)
        .map(|i| inventory.get(i).cloned().flatten())
        .collect();
    let mut tools = HOTBAR_TOOL_ORDER
        .iter()
        .filter_map(|t| player.tools.as_ref()?.get(*t)?.clone());
    for slot in slots.iter_mut() {
        if slot.is_none() {
            match tools.next() {
                Some(tool) => *slot = Some(tool),
                None => break,
            }
        }
    }
    slots
}

fn slot_item_of<T: Serialize>(value: &T) -> HotbarSlotItem {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

/// The hotbar of the live game world. Only the first ten inventory stacks and the tools are read.
pub fn hotbar_layout_of_world(world: &GameWorld, selected_index: f64) -> Vec<HotbarSlotView> {
    let inventory = world
        .player
        .inventory
        .iter()
        .take(HOTBAR_SLOT_COUNT)
        .map(|i| Some(slot_item_of(i)))
        .collect();
    let tools = world
        .player
        .tools
        .iter()
        .filter_map(|(t, tool)| {
            let key = serde_json::to_value(t).ok()?.as_str()?.to_string();
            Some((key, Some(slot_item_of(tool))))
        })
        .collect();
    let items = hotbar_items_from_player(&HotbarPlayer {
        inventory: Some(inventory),
        tools: Some(tools),
    });
    hotbar_layout(&items, selected_index)
}

// ---------------------------------------------------------------- footstep surface

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FootstepSurface {
    Grass,
    Dirt,
    StonePath,
    WoodFloor,
    WaterPuddle,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FootstepRoad {
    pub position: Vector2D,
    #[serde(default)]
    pub grade: Option<String>,
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FootstepPlot {
    pub position: Vector2D,
    #[serde(default)]
    pub tilled: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FootstepQuery {
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub weather: Option<String>,
    #[serde(default)]
    pub roads: Option<Vec<FootstepRoad>>,
    #[serde(default)]
    pub plots: Option<Vec<FootstepPlot>>,
    #[serde(default)]
    pub buildings: Option<Vec<StructureFootprint>>,
}

fn same_tile(x: f64, y: f64, position: Vector2D) -> bool {
    position.x.floor() == x.floor() && position.y.floor() == y.floor()
}

fn covers_footprint(x: f64, y: f64, origin: Vector2D, width: f64, height: f64) -> bool {
    let (tx, ty) = (x.floor(), y.floor());
    let (ox, oy) = (origin.x.floor(), origin.y.floor());
    let w = js_max(1.0, width.floor());
    let h = js_max(1.0, height.floor());
    tx >= ox && tx < ox + w && ty >= oy && ty < oy + h
}

fn road_surface(grade: &str, kind: &str) -> FootstepSurface {
    let hard = |s: &str| s == "paved" || s == "stone";
    if hard(&grade.to_lowercase()) || hard(&kind.to_lowercase()) {
        FootstepSurface::StonePath
    } else {
        FootstepSurface::Dirt
    }
}

fn weather_surface(weather: &str) -> FootstepSurface {
    match weather.trim().to_lowercase().as_str() {
        "rain" | "rainy" | "storm" | "flood" => FootstepSurface::WaterPuddle,
        _ => FootstepSurface::Grass,
    }
}

/// Ground the player is walking on. Rain on open grass is a puddle; floors and paths win.
pub fn footstep_surface_at(query: &FootstepQuery) -> FootstepSurface {
    for b in query.buildings.iter().flatten() {
        let d = b.dimensions.or(b.size);
        let (w, h) = (d.map_or(1.0, |v| v.x), d.map_or(1.0, |v| v.y));
        if covers_footprint(query.x, query.y, b.position, w, h) {
            return FootstepSurface::WoodFloor;
        }
    }
    for road in query.roads.iter().flatten() {
        if same_tile(query.x, query.y, road.position) {
            return road_surface(
                road.grade.as_deref().unwrap_or(""),
                road.kind.as_deref().unwrap_or(""),
            );
        }
    }
    for plot in query.plots.iter().flatten() {
        if plot.tilled == Some(true) && same_tile(query.x, query.y, plot.position) {
            return FootstepSurface::Dirt;
        }
    }
    weather_surface(query.weather.as_deref().unwrap_or(""))
}

fn enum_str<T: Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// Footstep surface at a point of the live game world.
pub fn footstep_surface_of_world(world: &GameWorld, x: f64, y: f64) -> FootstepSurface {
    for b in &world.buildings {
        let d = b.dimensions.or_else(|| size_extra(&b.extra));
        if covers_footprint(
            x,
            y,
            v2(b.position),
            d.map_or(1.0, |v| v.x),
            d.map_or(1.0, |v| v.y),
        ) {
            return FootstepSurface::WoodFloor;
        }
    }
    for h in &world.home_buildings {
        let b = &h.base;
        let d = b.dimensions.or_else(|| size_extra(&b.extra));
        if covers_footprint(
            x,
            y,
            v2(b.position),
            d.map_or(1.0, |v| v.x),
            d.map_or(1.0, |v| v.y),
        ) {
            return FootstepSurface::WoodFloor;
        }
    }
    for road in &world.roads {
        if same_tile(x, y, road.position) {
            return road_surface(&enum_str(&road.grade), &enum_str(&road.kind));
        }
    }
    for plot in &world.farm_plots {
        if plot.tilled && same_tile(x, y, plot.position) {
            return FootstepSurface::Dirt;
        }
    }
    weather_surface(&enum_str(&world.current_weather))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: MovementBounds = MovementBounds {
        min_x: 0.0,
        min_y: 0.0,
        max_x: 100.0,
        max_y: 100.0,
    };

    fn hold(codes: &[&str]) -> MovementKeys {
        let mut k = MovementKeys::default();
        for c in codes {
            match *c {
                "KeyW" => k.key_w = true,
                "KeyA" => k.key_a = true,
                "KeyS" => k.key_s = true,
                "KeyD" => k.key_d = true,
                "ArrowUp" => k.arrow_up = true,
                "ArrowDown" => k.arrow_down = true,
                "ArrowLeft" => k.arrow_left = true,
                "ArrowRight" => k.arrow_right = true,
                _ => panic!("code"),
            }
        }
        k
    }

    fn vec_of(codes: &[&str]) -> (f64, f64) {
        let v = movement_input_vector(&hold(codes));
        (v.input_x, v.input_y)
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} != {b}");
    }

    #[test]
    fn input_vector_cancels_and_shares_axes() {
        assert_eq!(vec_of(&["KeyD"]), (1.0, 0.0));
        assert_eq!(vec_of(&["ArrowRight"]), (1.0, 0.0));
        assert_eq!(vec_of(&["KeyA", "ArrowLeft"]), (-1.0, 0.0));
        assert_eq!(vec_of(&["KeyW", "ArrowUp"]), (0.0, 1.0));
        assert_eq!(vec_of(&["KeyS"]), (0.0, -1.0));
        assert_eq!(vec_of(&["ArrowDown"]), (0.0, -1.0));
        assert_eq!(vec_of(&["KeyW", "KeyS", "KeyA", "KeyD"]), (0.0, 0.0));
        assert_eq!(vec_of(&["KeyW", "KeyD"]), (1.0, 1.0));
        assert_eq!(vec_of(&["KeyW", "ArrowLeft"]), (-1.0, 1.0));
    }

    #[test]
    fn velocity_lerps_at_walk_and_exhausted_speed() {
        let mut walking = PlayerVelocity::default();
        step_player_velocity(&mut walking, 1.0, 0.0);
        close(walking.vx, 0.9);
        close(walking.vy, 0.45);
        step_player_velocity(&mut walking, 1.0, 0.0);
        close(walking.vx, 1.62);
        close(walking.vy, 0.81);

        let mut tired = PlayerVelocity {
            exhausted: true,
            ..Default::default()
        };
        step_player_velocity(&mut tired, 0.0, 1.0);
        close(EXHAUSTED_SPEED, WALK_SPEED * 0.5);
        close(tired.vx, -0.45);
        close(tired.vy, 0.225);
    }

    #[test]
    fn released_keys_decelerate_to_a_full_stop() {
        let mut v = PlayerVelocity {
            vx: 1.62,
            vy: 0.81,
            exhausted: false,
        };
        let before = v.vx.hypot(v.vy);
        step_player_velocity(&mut v, 0.0, 0.0);
        close(v.vx, 1.296);
        close(v.vy, 0.648);
        assert!(v.vx.hypot(v.vy) < before);
        for _ in 0..40 {
            step_player_velocity(&mut v, 0.0, 0.0);
        }
        settle_stopped_velocity(&mut v, false);
        assert_eq!((v.vx, v.vy), (0.0, 0.0));
        let mut held = PlayerVelocity {
            vx: 0.001,
            ..Default::default()
        };
        settle_stopped_velocity(&mut held, true);
        close(held.vx, 0.001);
    }

    #[test]
    fn collision_blocks_walls_and_slides_on_the_free_axis() {
        let world: FootprintWorld = serde_json::from_str(
            r#"{"buildings":[{"position":{"x":11,"y":10},"dimensions":{"x":2,"y":1}}],
                "homeBuildings":[{"position":{"x":4,"y":4}}],
                "damBuildings":[{"position":{"x":20,"y":20},"size":{"x":2,"y":2}}]}"#,
        )
        .unwrap();
        let blocks = movement_blocks(&world);
        assert!(!can_occupy(11.0, 10.0, &blocks, &MAP));
        assert!(!can_occupy(12.2, 10.9, &blocks, &MAP));
        assert!(can_occupy(13.0, 10.0, &blocks, &MAP));
        assert!(!can_occupy(4.1, 4.1, &blocks, &MAP));
        assert!(!can_occupy(21.0, 21.0, &blocks, &MAP));
        assert!(!can_occupy(-0.1, 10.0, &blocks, &MAP));
        assert!(!can_occupy(100.0, 10.0, &blocks, &MAP));

        let p = |x, y| Position3 { x, y, z: 1.0 };
        let v = |vx, vy| PlayerVelocity {
            vx,
            vy,
            exhausted: false,
        };
        assert_eq!(
            next_player_position(p(10.0, 10.0), &v(1.0, 1.0), 1.0, &blocks, &MAP),
            p(10.0, 11.0)
        );
        assert_eq!(
            next_player_position(p(10.0, 12.0), &v(0.9, 0.45), 1.0, &blocks, &MAP),
            p(10.9, 12.45)
        );
        let off = next_player_position(p(99.5, 50.0), &v(4.5, 0.0), 1.0, &[], &MAP);
        assert_eq!((off.x, off.y), (99.5, 50.0));
    }

    #[test]
    fn stick_overrides_keys_only_when_deflected() {
        let k = locomotion_input(0.0, 1.0, 0.0, 0.0);
        assert_eq!((k.input_x, k.input_y), (0.0, 1.0));
        let s = locomotion_input(1.0, 0.0, 0.5, -0.5);
        assert_eq!((s.input_x, s.input_y), (0.5, -0.5));
    }

    #[test]
    fn move_tick_walks_caps_dt_and_stops() {
        let input = |dt: f64, keys: MovementKeys, v: PlayerVelocity| MoveTickInput {
            velocity: v,
            keys,
            stick: StickAxes::default(),
            position: Position3 {
                x: 10.0,
                y: 10.0,
                z: 1.0,
            },
            dt,
        };
        let idle = move_tick(
            &input(0.0, hold(&["KeyD"]), PlayerVelocity::default()),
            &[],
            &MAP,
        );
        assert!(!idle.moved);
        let a = move_tick(
            &input(1.0, hold(&["KeyD"]), PlayerVelocity::default()),
            &[],
            &MAP,
        );
        let b = move_tick(
            &input(0.1, hold(&["KeyD"]), PlayerVelocity::default()),
            &[],
            &MAP,
        );
        assert!(a.moved);
        assert_eq!((a.x, a.y), (b.x, b.y), "dt is capped at 0.1 s");
        close(a.vx, 0.9);
        close(a.traveled, (a.x - 10.0).hypot(a.y - 10.0));
        let still = move_tick(
            &input(0.016, MovementKeys::default(), PlayerVelocity::default()),
            &[],
            &MAP,
        );
        assert!(!still.moved);
        assert_eq!((still.vx, still.vy), (0.0, 0.0));
    }

    #[test]
    fn stamina_gauge_shifts_colour_and_pulses_below_twenty() {
        let full = stamina_gauge_view(100.0, 100.0);
        assert_eq!(full.fill_percent, 100.0);
        assert_eq!(full.fill_height, "100%");
        assert_eq!(full.color_key, "staminaHigh");
        assert!(!full.pulse);
        assert_eq!(full.label, "100 / 100");

        let above = stamina_gauge_view(50.001, 100.0);
        close(above.fill_percent, 50.001);
        assert_eq!(above.fill_height, "50.001%");
        assert_eq!(above.color_key, "staminaHigh");

        let half = stamina_gauge_view(50.0, 100.0);
        assert_eq!((half.color_key, half.pulse), ("staminaMid", false));

        let at20 = stamina_gauge_view(10.0, 50.0);
        assert_eq!(at20.fill_height, "20%");
        assert_eq!((at20.color_key, at20.pulse), ("staminaMid", false));
        assert_eq!(at20.label, "10 / 50");

        let low = stamina_gauge_view(19.6, 100.0);
        assert_eq!(low.fill_height, "19.6%");
        assert_eq!((low.color_key, low.pulse), ("staminaLow", true));
        assert_eq!(low.label, "20 / 100");

        let empty = stamina_gauge_view(0.0, 80.0);
        assert_eq!(empty.fill_height, "0%");
        assert_eq!(empty.color_key, "staminaLow");
        assert_eq!(empty.label, "0 / 80");

        let rounded = stamina_gauge_view(10.6, 40.0);
        close(rounded.fill_percent, 26.5);
        assert_eq!(rounded.label, "11 / 40");
        assert_eq!(stamina_gauge_view(f64::NAN, 0.0).fill_percent, 0.0);
    }

    #[test]
    fn clock_hud_formats_badge_gold_and_time() {
        let hud = clock_hud_view("spring", 360.0, 14.0, 2450.0);
        assert_eq!(hud.weekday_date, "Mon. 14");
        assert_eq!(hud.season_badge, Some("\u{1F338} Spring"));
        assert_eq!(hud.gold, "\u{1F4B0} 2,450g");
        assert_eq!(hud.clock, "6:00 AM");
        assert_eq!(
            clock_hud_view("summer", 360.0, 1.0, 0.0).season_badge,
            Some("\u{2600}\u{FE0F} Summer")
        );
        assert_eq!(
            clock_hud_view("autumn", 360.0, 2.0, 0.0).season_badge,
            Some("\u{1F342} Fall")
        );
        assert_eq!(
            clock_hud_view("winter", 360.0, 3.0, 0.0).season_badge,
            Some("\u{2744}\u{FE0F} Winter")
        );
        assert_eq!(format_day_time(839.0), "1:59 PM");
        assert_eq!(format_day_time(840.0), "2:00 PM");
        assert_eq!(format_day_time(0.0), "12:00 AM");
        assert_eq!(format_day_time(1440.0 + 725.0), "12:05 PM");
        assert_eq!(weekday_date_label(7.0), "Mon. 7");
        assert_eq!(weekday_date_label(-1.0), "Sun. -1");
        assert_eq!(format_gold(1234567.0), "\u{1F4B0} 1,234,567g");
        assert_eq!(format_gold(f64::NAN), "\u{1F4B0} 0g");
        assert_eq!(format_gold(1.5), "\u{1F4B0} 1.5g");
    }

    fn item(json: &str) -> HotbarSlotItem {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn hotbar_keys_wheel_and_selection() {
        let codes = [
            "Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6", "Digit7", "Digit8",
            "Digit9", "Digit0",
        ];
        for (i, c) in codes.iter().enumerate() {
            assert_eq!(hotbar_slot_from_key(c, None), Some(i));
        }
        assert_eq!(hotbar_slot_from_key("Numpad5", None), Some(4));
        assert_eq!(hotbar_slot_from_key("Numpad0", None), Some(9));
        assert_eq!(hotbar_slot_from_key("", Some("1")), Some(0));
        assert_eq!(hotbar_slot_from_key("", Some("0")), Some(9));
        for c in [
            "KeyW",
            "KeyA",
            "KeyS",
            "KeyD",
            "ArrowUp",
            "ArrowDown",
            "ArrowLeft",
            "ArrowRight",
        ] {
            assert_eq!(hotbar_slot_from_key(c, None), None);
        }
        assert_eq!(select_hotbar_slot(4.0), 4);
        assert_eq!(select_hotbar_slot(-3.0), 0);
        assert_eq!(select_hotbar_slot(20.0), 9);
        assert_eq!(select_hotbar_slot(f64::NAN), 0);

        assert_eq!(hotbar_wheel_delta(0.0), 0);
        assert_eq!(hotbar_wheel_delta(120.0), 1);
        assert_eq!(hotbar_wheel_delta(-40.0), -1);
        assert_eq!(cycle_hotbar_slot(0.0, 1.0), 1);
        assert_eq!(cycle_hotbar_slot(0.0, 120.0), 1);
        assert_eq!(cycle_hotbar_slot(9.0, 1.0), 0);
        assert_eq!(cycle_hotbar_slot(0.0, -1.0), 9);
        assert_eq!(cycle_hotbar_slot(3.0, -1.0), 2);
        let mut slot = 2.0;
        for _ in 0..HOTBAR_SLOT_COUNT {
            slot = cycle_hotbar_slot(slot, 1.0) as f64;
        }
        assert_eq!(slot, 2.0);
    }

    #[test]
    fn empty_layout_has_ten_unselected_empty_slots() {
        let slots = hotbar_layout(&[], 0.0);
        assert_eq!(slots.len(), 10);
        let labels: Vec<_> = slots.iter().map(|s| s.key_label).collect();
        assert_eq!(labels, ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"]);
        assert!(slots[0].selected && !slots[1].selected);
        assert!(
            slots
                .iter()
                .all(|s| s.empty && s.icon.is_none() && s.meter.is_none())
        );
        assert_eq!(slots[3].accessibility_label, "Hotbar slot 4, empty");
        assert_eq!(
            slots[0].accessibility_label,
            "Hotbar slot 1, empty, selected"
        );
    }

    #[test]
    fn slots_show_icon_quantity_and_meter_only_when_present() {
        let items = [
            item(r#"{"id":"hay","name":"Hay","quantity":50,"spriteId":"hay"}"#),
            item(
                r#"{"id":"hoe","name":"Wood Hoe","quantity":1,"spriteId":"tool_hoe_wood","toolType":"hoe","durability":25,"maxDurability":50}"#,
            ),
            item(
                r#"{"id":"can","name":"Watering Can","quantity":1,"toolType":"watering_can","durability":40,"maxDurability":80}"#,
            ),
            item(
                r#"{"id":"seeds","name":"Wet Seeds","quantity":3,"spriteId":"🌱","waterLevel":50}"#,
            ),
            item(
                r#"{"id":"pick","name":"Pick","quantity":1,"toolType":"pickaxe","durability":100,"maxDurability":100}"#,
            ),
            item(
                r#"{"id":"axe","name":"Axe","toolType":"axe","durability":0,"maxDurability":40,"quantity":2}"#,
            ),
            item(r#"{"id":"mystery","name":"Mystery","quantity":4,"spriteId":"zzz"}"#),
        ];
        let opt: Vec<_> = items.iter().cloned().map(Some).collect();
        let s = hotbar_layout(&opt, 1.0);
        assert_eq!(s[0].icon.as_deref(), Some("\u{1F33E}"));
        assert_eq!(s[0].quantity_label.as_deref(), Some("50"));
        assert!(s[0].meter.is_none());
        assert!(s[1].selected);
        assert_eq!(s[1].icon.as_deref(), Some("\u{1FAB4}"));
        let m = s[1].meter.as_ref().unwrap();
        assert_eq!(
            (m.kind, m.percent, m.width.as_str(), m.color_key),
            ("durability", 50.0, "50%", "sage")
        );
        assert_eq!(s[2].icon.as_deref(), Some("\u{1F4A7}"));
        let m = s[2].meter.as_ref().unwrap();
        assert_eq!((m.kind, m.percent, m.color_key), ("water", 50.0, "sky"));
        assert_eq!(s[3].icon.as_deref(), Some("\u{1F331}"));
        assert_eq!(s[3].meter.as_ref().unwrap().kind, "water");
        assert_eq!(s[4].meter.as_ref().unwrap().width, "100%");
        assert_eq!(s[5].meter.as_ref().unwrap().width, "0%");
        assert_eq!(s[6].icon.as_deref(), Some("\u{1F4E6}"));
        assert!(s[6].meter.is_none());
        assert!(s[9].empty && s[9].quantity_label.is_none());
        assert_eq!(
            s[1].accessibility_label,
            "Hotbar slot 2, Wood Hoe, stack 1, durability 50%, selected"
        );

        let m = hotbar_meter(&item(r#"{"waterLevel":40,"maxWater":80}"#)).unwrap();
        assert_eq!((m.kind, m.percent), ("water", 50.0));
        let m = hotbar_meter(&item(
            r#"{"durability":80,"maxDurability":40,"toolType":"hoe"}"#,
        ))
        .unwrap();
        assert_eq!(m.percent, 100.0);
        assert_eq!(
            hotbar_item_icon(&item(r#"{"spriteId":"item_hay_starting","name":"Hay"}"#)),
            "\u{1F33E}"
        );
        assert_eq!(
            hotbar_item_icon(&item(r#"{"name":"Gold Hoe","toolType":"hoe"}"#)),
            "\u{1FAB4}"
        );
    }

    #[test]
    fn inventory_keeps_indexes_and_tools_fill_empty_slots() {
        let player: HotbarPlayer = serde_json::from_value(serde_json::json!({
            "inventory": (0..12).map(|i| serde_json::json!({"id": format!("item-{i}"), "name": "Wood", "quantity": i + 1, "spriteId": "wood"})).collect::<Vec<_>>(),
            "tools": {"hoe": {"id": "hoe", "name": "Hoe", "toolType": "hoe", "durability": 10, "maxDurability": 10, "quantity": 1}},
        }))
        .unwrap();
        let full = hotbar_items_from_player(&player);
        assert_eq!(full.len(), 10);
        for (i, it) in full.iter().enumerate() {
            assert_eq!(
                it.as_ref().unwrap().id.as_deref(),
                Some(format!("item-{i}").as_str())
            );
        }

        let player: HotbarPlayer = serde_json::from_value(serde_json::json!({
            "inventory": [{"id": "hay", "name": "Hay", "quantity": 50, "spriteId": "hay"}],
            "tools": {
                "axe": {"id": "axe", "name": "Axe", "toolType": "axe", "durability": 1, "maxDurability": 10, "quantity": 1},
                "watering_can": {"id": "can", "name": "Can", "toolType": "watering_can", "durability": 8, "maxDurability": 10, "quantity": 1},
                "hoe": {"id": "hoe", "name": "Hoe", "toolType": "hoe", "durability": 5, "maxDurability": 10, "quantity": 1},
            },
        }))
        .unwrap();
        let mixed = hotbar_items_from_player(&player);
        let ids: Vec<_> = mixed
            .iter()
            .map(|i| i.as_ref().and_then(|i| i.id.clone()))
            .collect();
        assert_eq!(
            &ids[..5],
            [
                Some("hay".into()),
                Some("hoe".into()),
                Some("can".into()),
                Some("axe".into()),
                None
            ]
        );
        let view = hotbar_layout(&mixed, 2.0);
        assert_eq!(view[0].quantity_label.as_deref(), Some("50"));
        assert_eq!(view[2].meter.as_ref().unwrap().kind, "water");
        assert!(view[2].accessibility_label.contains("selected"));
    }

    fn query(json: serde_json::Value) -> FootstepSurface {
        footstep_surface_at(&serde_json::from_value(json).unwrap())
    }

    #[test]
    fn footstep_surface_priorities() {
        use serde_json::json;
        assert_eq!(query(json!({"x": 1.2, "y": 3.8})), FootstepSurface::Grass);
        assert_eq!(
            query(json!({"x": 1, "y": 1, "weather": "rain"})),
            FootstepSurface::WaterPuddle
        );
        assert_eq!(
            query(json!({"x": 5.5, "y": 5.5, "weather": "rain",
                "buildings": [{"position": {"x": 5, "y": 5}}]})),
            FootstepSurface::WoodFloor
        );
        assert_eq!(
            query(
                json!({"x": 6.5, "y": 5.5, "buildings": [{"position": {"x": 5, "y": 5}, "dimensions": {"x": 2, "y": 1}}]})
            ),
            FootstepSurface::WoodFloor
        );
        assert_eq!(
            query(
                json!({"x": 2.1, "y": 2.1, "roads": [{"position": {"x": 2, "y": 2}, "grade": "paved"}]})
            ),
            FootstepSurface::StonePath
        );
        assert_eq!(
            query(
                json!({"x": 2.1, "y": 2.1, "weather": "rain", "roads": [{"position": {"x": 2, "y": 2}, "grade": "gravel"}]})
            ),
            FootstepSurface::Dirt
        );
        assert_eq!(
            query(
                json!({"x": 7.1, "y": 7.1, "plots": [{"position": {"x": 7, "y": 7}, "tilled": true}]})
            ),
            FootstepSurface::Dirt
        );
        assert_eq!(
            query(
                json!({"x": 7.1, "y": 7.1, "plots": [{"position": {"x": 7, "y": 7}, "tilled": false}]})
            ),
            FootstepSurface::Grass
        );
        assert_eq!(
            query(json!({"x": 0, "y": 0, "weather": " STORM "})),
            FootstepSurface::WaterPuddle
        );
    }
}
