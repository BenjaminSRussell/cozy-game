//! Port of `src/engine/LightingSystem.ts` (all logic; canvas drawing lives elsewhere).
//! `Date.now()` (star twinkle) is an explicit `now_ms` argument; `Math.random` is an explicit `rng` closure.
use crate::types::Season;
use serde::{Deserialize, Serialize};

type Rand<'a> = &'a mut dyn FnMut() -> f64;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeOfDay {
    pub hour: f64,
    pub minute: f64,
    pub total_minutes: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Xyz {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkyGradient {
    pub top: String,
    pub bottom: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LightingState {
    pub sun_position: Xyz,
    pub moon_position: Xyz,
    pub ambient_color: Rgb,
    pub sun_color: Rgb,
    pub moon_color: Rgb,
    pub shadow_intensity: f64,
    pub shadow_length: f64,
    pub shadow_direction: f64,
    pub fog_intensity: f64,
    pub sky_gradient: SkyGradient,
    pub is_night: bool,
    pub is_golden_hour: bool,
    pub is_blue_hour: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShadowCaster {
    pub id: String,
    pub position: Pt,
    pub size: Size,
    pub height: f64,
    #[serde(rename = "type")]
    pub kind: String,
    pub shadow_quality: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Star {
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub brightness: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Cloud {
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub opacity: f64,
    pub speed: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CloudView {
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub opacity: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shadow {
    pub visible: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub opacity: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointLighting {
    pub ambient: Rgb,
    pub direct: Rgb,
    pub total: Rgb,
    pub intensity: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherLightingModification {
    pub ambient_modifier: Rgb,
    pub shadow_modifier: f64,
    pub fog_modifier: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lightning {
    pub active: bool,
    pub intensity: f64,
    pub duration: f64,
    pub position: Pt,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DynamicLightingSystem {
    pub current_time: TimeOfDay,
    pub current_season: Season,
    pub lighting_state: LightingState,
    pub shadow_casters: Vec<ShadowCaster>,
    pub stars: Vec<Star>,
    pub clouds: Vec<Cloud>,
    pub time_speed: f64,
}

fn rgb(r: f64, g: f64, b: f64) -> Rgb {
    Rgb { r, g, b }
}

fn sky(top: &str, bottom: &str) -> SkyGradient {
    SkyGradient {
        top: top.into(),
        bottom: bottom.into(),
    }
}

pub fn get_sunrise_sunset(season: Season) -> (f64, f64) {
    match season {
        Season::Spring => (6.0, 19.5),
        Season::Summer => (5.5, 20.5),
        Season::Autumn => (6.5, 18.5),
        Season::Winter => (7.5, 16.5),
    }
}

pub fn calculate_lighting_state(time: &TimeOfDay, season: Season) -> LightingState {
    let hour = time.hour + time.minute / 60.0;
    let (sunrise, sunset) = get_sunrise_sunset(season);
    let sun_angle = ((hour - sunrise) / (sunset - sunrise)) * std::f64::consts::PI;
    let sun_height = sun_angle.sin();
    let sun_x = sun_angle.cos();
    let moon_angle = sun_angle + std::f64::consts::PI;
    let moon_height = moon_angle.sin();
    let moon_x = moon_angle.cos();

    let is_night = hour < sunrise || hour > sunset;
    let is_golden_hour = (5.0..=7.0).contains(&hour) || (17.0..=19.0).contains(&hour);
    let is_blue_hour = (4.0..=5.0).contains(&hour) || (19.0..=20.0).contains(&hour);

    let mut ambient = rgb(255.0, 255.0, 255.0);
    let mut sun_color = rgb(255.0, 255.0, 200.0);
    let moon_color = rgb(200.0, 200.0, 255.0);
    let mut sky_gradient = sky("#87CEEB", "#E0F6FF");

    if is_night {
        ambient = rgb(50.0, 50.0, 80.0);
        sky_gradient = sky("#0C1445", "#183059");
    } else if is_golden_hour {
        ambient = rgb(255.0, 200.0, 150.0);
        sun_color = rgb(255.0, 150.0, 100.0);
        sky_gradient = sky("#FF6B35", "#F7931E");
    } else if is_blue_hour {
        ambient = rgb(150.0, 150.0, 200.0);
        sky_gradient = sky("#4A5568", "#718096");
    } else if (10.0..=14.0).contains(&hour) {
        ambient = rgb(255.0, 255.0, 255.0);
        sky_gradient = sky("#00BFFF", "#87CEEB");
    }

    let shadow_intensity = sun_height.max(0.0);
    let shadow_length = if sun_height > 0.0 {
        (1.0 - sun_height) * 200.0
    } else {
        0.0
    };
    let shadow_direction = if sun_x > 0.0 {
        sun_height.atan2(sun_x)
    } else {
        std::f64::consts::PI
    };
    let fog_intensity = if (4.0..=7.0).contains(&hour) {
        0.3
    } else {
        0.1
    };

    LightingState {
        sun_position: Xyz {
            x: sun_x * 100.0,
            y: sun_height * 100.0,
            z: sun_height * 100.0,
        },
        moon_position: Xyz {
            x: moon_x * 100.0,
            y: moon_height * 100.0,
            z: moon_height * 100.0,
        },
        ambient_color: ambient,
        sun_color,
        moon_color,
        shadow_intensity,
        shadow_length,
        shadow_direction,
        fog_intensity,
        sky_gradient,
        is_night,
        is_golden_hour,
        is_blue_hour,
    }
}

impl DynamicLightingSystem {
    pub fn new(rng: Rand) -> Self {
        let current_time = TimeOfDay {
            hour: 6.0,
            minute: 0.0,
            total_minutes: 360.0,
        };
        let current_season = Season::Spring;
        let lighting_state = calculate_lighting_state(&current_time, current_season);
        let mut s = Self {
            current_time,
            current_season,
            lighting_state,
            shadow_casters: Vec::new(),
            stars: Vec::new(),
            clouds: Vec::new(),
            time_speed: 1.0,
        };
        s.generate_stars(rng);
        s.generate_clouds(rng);
        s
    }

    /// `delta_time` in milliseconds; `now_ms` replaces `Date.now()` in the star twinkle.
    pub fn update(&mut self, delta_time: f64, now_ms: f64) {
        self.current_time.total_minutes += delta_time * self.time_speed / 1000.0;
        self.current_time.total_minutes %= 1440.0;
        self.current_time.hour = (self.current_time.total_minutes / 60.0).floor();
        self.current_time.minute = (self.current_time.total_minutes % 60.0).floor();
        self.lighting_state = calculate_lighting_state(&self.current_time, self.current_season);
        self.update_stars(now_ms);
        self.update_clouds(delta_time);
    }

    fn generate_stars(&mut self, rng: Rand) {
        self.stars = (0..200)
            .map(|_| Star {
                x: rng() * 2000.0 - 1000.0,
                y: rng() * 1000.0,
                size: rng() * 2.0 + 0.5,
                brightness: rng() * 0.8 + 0.2,
            })
            .collect();
    }

    fn generate_clouds(&mut self, rng: Rand) {
        self.clouds = (0..8)
            .map(|_| Cloud {
                x: rng() * 2000.0 - 1000.0,
                y: rng() * 200.0 + 50.0,
                size: rng() * 100.0 + 50.0,
                opacity: rng() * 0.3 + 0.1,
                speed: rng() * 0.5 + 0.1,
            })
            .collect();
    }

    fn update_stars(&mut self, now_ms: f64) {
        for s in &mut self.stars {
            s.brightness = 0.2 + (now_ms * 0.001 + s.x).sin() * 0.3 + 0.5;
        }
    }

    fn update_clouds(&mut self, delta_time: f64) {
        for c in &mut self.clouds {
            c.x += c.speed * delta_time / 1000.0;
            if c.x > 1200.0 {
                c.x = -1200.0;
            }
        }
    }

    pub fn add_shadow_caster(&mut self, caster: ShadowCaster) {
        // Map.set semantics: replace in place, else append.
        if let Some(slot) = self.shadow_casters.iter_mut().find(|c| c.id == caster.id) {
            *slot = caster;
        } else {
            self.shadow_casters.push(caster);
        }
    }

    pub fn remove_shadow_caster(&mut self, id: &str) {
        self.shadow_casters.retain(|c| c.id != id);
    }

    pub fn calculate_shadow(&self, x: f64, y: f64, height: f64) -> Option<Shadow> {
        let ls = &self.lighting_state;
        if ls.shadow_intensity <= 0.0 {
            return None;
        }
        let len = height * ls.shadow_length / 100.0;
        Some(Shadow {
            visible: true,
            x: x + ls.shadow_direction.cos() * len,
            y: y + ls.shadow_direction.sin() * len * 0.3,
            width: len.abs(),
            height: height * 0.3,
            opacity: ls.shadow_intensity * 0.6,
        })
    }

    pub fn get_lighting_state(&self) -> &LightingState {
        &self.lighting_state
    }

    pub fn get_current_time(&self) -> TimeOfDay {
        self.current_time
    }

    pub fn set_time_speed(&mut self, speed: f64) {
        self.time_speed = speed;
    }

    pub fn set_time(&mut self, hour: f64, minute: f64) {
        self.current_time = TimeOfDay {
            hour: hour.clamp(0.0, 23.0),
            minute: minute.clamp(0.0, 59.0),
            total_minutes: hour * 60.0 + minute,
        };
        self.lighting_state = calculate_lighting_state(&self.current_time, self.current_season);
    }

    pub fn set_season(&mut self, season: Season) {
        self.current_season = season;
        self.lighting_state = calculate_lighting_state(&self.current_time, season);
    }

    pub fn get_shadow_casters(&self) -> &[ShadowCaster] {
        &self.shadow_casters
    }

    pub fn get_stars(&self) -> &[Star] {
        if self.lighting_state.is_night {
            &self.stars
        } else {
            &[]
        }
    }

    pub fn get_clouds(&self) -> Vec<CloudView> {
        let k = if self.lighting_state.is_night {
            0.3
        } else {
            0.6
        };
        self.clouds
            .iter()
            .map(|c| CloudView {
                x: c.x,
                y: c.y,
                size: c.size,
                opacity: c.opacity * k,
            })
            .collect()
    }

    /// (sunVisible, moonVisible)
    pub fn get_sun_moon_visibility(&self) -> (bool, bool) {
        (
            self.lighting_state.sun_position.y > 0.0,
            self.lighting_state.moon_position.y > 0.0,
        )
    }

    pub fn calculate_point_lighting(&self) -> PointLighting {
        let ls = &self.lighting_state;
        let ambient = ls.ambient_color;
        let mut direct = rgb(0.0, 0.0, 0.0);
        let mut intensity = 0.3;
        if ls.sun_position.y > 0.0 {
            let s = ls.shadow_intensity;
            direct = rgb(ls.sun_color.r * s, ls.sun_color.g * s, ls.sun_color.b * s);
            intensity += s * 0.7;
        } else if ls.moon_position.y > 0.0 {
            let m = 0.2;
            direct = rgb(
                ls.moon_color.r * m,
                ls.moon_color.g * m,
                ls.moon_color.b * m,
            );
            intensity += m * 0.3;
        }
        let total = rgb(
            (ambient.r * 0.3 + direct.r).min(255.0),
            (ambient.g * 0.3 + direct.g).min(255.0),
            (ambient.b * 0.3 + direct.b).min(255.0),
        );
        PointLighting {
            ambient,
            direct,
            total,
            intensity,
        }
    }

    pub fn get_weather_lighting_modification(weather: &str) -> WeatherLightingModification {
        let (r, g, b, s, f) = match weather {
            "rain" => (0.7, 0.7, 0.8, 0.3, 2.0),
            "fog" => (0.9, 0.9, 0.95, 0.1, 5.0),
            "cloudy" => (0.8, 0.8, 0.85, 0.5, 1.5),
            "snow" => (1.1, 1.1, 1.2, 0.4, 1.8),
            _ => (1.0, 1.0, 1.0, 1.0, 1.0),
        };
        WeatherLightingModification {
            ambient_modifier: rgb(r, g, b),
            shadow_modifier: s,
            fog_modifier: f,
        }
    }

    pub fn create_lightning(rng: Rand) -> Lightning {
        if rng() < 0.001 {
            let intensity = rng() * 0.5 + 0.5;
            let duration = 100.0 + rng() * 200.0;
            let x = rng() * 800.0;
            let y = rng() * 200.0;
            return Lightning {
                active: true,
                intensity,
                duration,
                position: Pt { x, y },
            };
        }
        Lightning {
            active: false,
            intensity: 0.0,
            duration: 0.0,
            position: Pt { x: 0.0, y: 0.0 },
        }
    }
}

// ---------------------------------------------------------------- four-stage canvas tint

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AmbientColor {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
    pub css: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlacedLightKind {
    Lantern,
    Torch,
    Lamp,
}

pub fn placed_light_radius(kind: PlacedLightKind) -> f64 {
    match kind {
        PlacedLightKind::Lantern => 120.0,
        PlacedLightKind::Torch => 72.0,
        PlacedLightKind::Lamp => 96.0,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacedLightSource {
    pub kind: PlacedLightKind,
    pub radius: f64,
    pub grid_x: f64,
    pub grid_y: f64,
    pub grid_z: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LightPlacement {
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub sprite_id: Option<String>,
    #[serde(default)]
    pub position: Option<LightPosition>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct LightPosition {
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub z: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LightPlacementWorld {
    #[serde(default)]
    pub buildings: Option<Vec<LightPlacement>>,
    #[serde(default)]
    pub home_buildings: Option<Vec<LightPlacement>>,
}

const MINUTES_PER_DAY: f64 = 1440.0;
const DAWN_START: f64 = 6.0 * 60.0;
const DAY_START: f64 = 8.0 * 60.0;
const SUNSET_START: f64 = 17.0 * 60.0;
const NIGHT_START: f64 = 20.0 * 60.0;
const NIGHT_FULL: f64 = 2.0 * 60.0;

#[derive(Clone, Copy)]
struct Tint {
    r: f64,
    g: f64,
    b: f64,
    a: f64,
}

const CLEAR_TINT: Tint = Tint {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.0,
};
const DAWN_TINT: Tint = Tint {
    r: 255.0,
    g: 200.0,
    b: 150.0,
    a: 0.2,
};
const SUNSET_TINT: Tint = Tint {
    r: 255.0,
    g: 120.0,
    b: 50.0,
    a: 0.25,
};
const NIGHT_TINT: Tint = Tint {
    r: 15.0,
    g: 20.0,
    b: 60.0,
    a: 0.6,
};

use crate::js_fmt::round as js_round;

fn with_css(c: Tint) -> AmbientColor {
    let a = js_round(c.a * 1000.0) / 1000.0;
    let css = format!(
        "rgba({}, {}, {}, {})",
        crate::js_fmt::num(js_round(c.r)),
        crate::js_fmt::num(js_round(c.g)),
        crate::js_fmt::num(js_round(c.b)),
        crate::js_fmt::num(a)
    );
    AmbientColor {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
        css,
    }
}

fn lerp_ambient(from: Tint, to: Tint, t: f64) -> Tint {
    Tint {
        r: from.r + (to.r - from.r) * t,
        g: from.g + (to.g - from.g) * t,
        b: from.b + (to.b - from.b) * t,
        a: from.a + (to.a - from.a) * t,
    }
}

fn normalize_minutes(m: f64) -> Option<f64> {
    if !m.is_finite() {
        return None;
    }
    let w = m % MINUTES_PER_DAY;
    Some(if w < 0.0 { w + MINUTES_PER_DAY } else { w })
}

/// Four-stage day/night tint (static API of TS `LightingSystem`).
pub fn get_ambient_color(in_game_minutes: f64) -> AmbientColor {
    let Some(m) = normalize_minutes(in_game_minutes) else {
        return with_css(CLEAR_TINT);
    };
    if (DAWN_START..DAY_START).contains(&m) {
        let t = (m - DAWN_START) / (DAY_START - DAWN_START);
        return with_css(lerp_ambient(DAWN_TINT, CLEAR_TINT, t));
    }
    if (DAY_START..SUNSET_START).contains(&m) {
        return with_css(CLEAR_TINT);
    }
    if (SUNSET_START..NIGHT_START).contains(&m) {
        let t = (m - SUNSET_START) / (NIGHT_START - SUNSET_START);
        return with_css(lerp_ambient(CLEAR_TINT, SUNSET_TINT, t));
    }
    if m >= NIGHT_START || m < NIGHT_FULL {
        let elapsed = if m >= NIGHT_START {
            m - NIGHT_START
        } else {
            m + (MINUTES_PER_DAY - NIGHT_START)
        };
        let span = NIGHT_FULL + MINUTES_PER_DAY - NIGHT_START;
        return with_css(lerp_ambient(SUNSET_TINT, NIGHT_TINT, elapsed / span));
    }
    with_css(NIGHT_TINT)
}

fn light_token(label: Option<&str>) -> Option<PlacedLightKind> {
    let label = label?;
    if label.is_empty() {
        return None;
    }
    let lower = label.trim().to_lowercase();
    let mut norm = String::with_capacity(lower.len());
    let mut in_sep = false;
    for ch in lower.chars() {
        if ch.is_whitespace() || ch == '-' {
            if !in_sep {
                norm.push('_');
            }
            in_sep = true;
        } else {
            norm.push(ch);
            in_sep = false;
        }
    }
    let tokens: Vec<&str> = norm.split('_').collect();
    if tokens.contains(&"lantern") {
        Some(PlacedLightKind::Lantern)
    } else if tokens.contains(&"torch") {
        Some(PlacedLightKind::Torch)
    } else if tokens.contains(&"lamp") {
        Some(PlacedLightKind::Lamp)
    } else {
        None
    }
}

/// Lanterns, torches, and lamps already placed on the farm.
pub fn placed_light_sources(world: Option<&LightPlacementWorld>) -> Vec<PlacedLightSource> {
    let Some(world) = world else {
        return Vec::new();
    };
    let mut lights = Vec::new();
    for group in [&world.buildings, &world.home_buildings]
        .into_iter()
        .flatten()
    {
        for p in group {
            let kind =
                light_token(p.kind.as_deref()).or_else(|| light_token(p.sprite_id.as_deref()));
            let (Some(kind), Some(pos)) = (kind, p.position) else {
                continue;
            };
            if !pos.x.is_finite() || !pos.y.is_finite() {
                continue;
            }
            lights.push(PlacedLightSource {
                kind,
                radius: placed_light_radius(kind),
                grid_x: pos.x,
                grid_y: pos.y,
                grid_z: pos.z.filter(|z| z.is_finite()).unwrap_or(0.0),
            });
        }
    }
    lights
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rng() -> impl FnMut() -> f64 {
        let mut s = 0.5_f64;
        move || {
            s = (s * 9301.0 + 0.49297).fract();
            s
        }
    }

    #[test]
    fn ambient_stages() {
        assert_eq!(get_ambient_color(12.0 * 60.0).a, 0.0);
        assert_eq!(get_ambient_color(12.0 * 60.0).css, "rgba(0, 0, 0, 0)");
        let dawn = get_ambient_color(6.0 * 60.0);
        assert_eq!((dawn.r, dawn.g, dawn.b, dawn.a), (255.0, 200.0, 150.0, 0.2));
        assert_eq!(dawn.css, "rgba(255, 200, 150, 0.2)");
        let night = get_ambient_color(3.0 * 60.0);
        assert_eq!((night.r, night.a), (15.0, 0.6));
        let mid = get_ambient_color(18.5 * 60.0);
        assert!(mid.a > 0.0 && mid.a < 0.25);
        // wraps and invalid input
        assert_eq!(get_ambient_color(12.0 * 60.0 + 1440.0).a, 0.0);
        assert_eq!(get_ambient_color(-12.0 * 60.0).a, 0.0);
        assert_eq!(get_ambient_color(f64::NAN).a, 0.0);
    }

    #[test]
    fn placed_lights_filter() {
        let json = r#"{"buildings":[{"type":"Wall-Lantern","position":{"x":1,"y":2,"z":3}},
            {"type":"barn","spriteId":"street_lamp","position":{"x":4,"y":5}},
            {"type":"lanterns","position":{"x":0,"y":0}},
            {"type":"torch"}],
            "homeBuildings":[{"spriteId":"torch","position":{"x":7,"y":8}}]}"#;
        let w: LightPlacementWorld = serde_json::from_str(json).unwrap();
        let l = placed_light_sources(Some(&w));
        assert_eq!(l.len(), 3);
        assert_eq!(
            (l[0].kind, l[0].radius, l[0].grid_z),
            (PlacedLightKind::Lantern, 120.0, 3.0)
        );
        assert_eq!(
            (l[1].kind, l[1].radius, l[1].grid_z),
            (PlacedLightKind::Lamp, 96.0, 0.0)
        );
        assert_eq!((l[2].kind, l[2].radius), (PlacedLightKind::Torch, 72.0));
        assert!(placed_light_sources(None).is_empty());
    }

    #[test]
    fn dynamic_lighting_basic() {
        let mut r = rng();
        let mut s = DynamicLightingSystem::new(&mut r);
        assert_eq!(s.stars.len(), 200);
        assert_eq!(s.clouds.len(), 8);
        s.set_time(12.0, 0.0);
        assert!(!s.get_lighting_state().is_night);
        assert!(s.get_stars().is_empty());
        assert!(s.calculate_shadow(0.0, 0.0, 10.0).is_some());
        s.set_time(23.0, 0.0);
        assert!(s.get_lighting_state().is_night);
        assert_eq!(s.get_stars().len(), 200);
        assert!(s.calculate_shadow(0.0, 0.0, 10.0).is_none());
        s.update(1000.0, 0.0);
        assert_eq!(s.get_current_time().total_minutes, 1380.0 + 1.0);
        s.set_season(Season::Winter);
        assert_eq!(get_sunrise_sunset(Season::Winter), (7.5, 16.5));
    }

    #[test]
    fn shadow_caster_set_semantics() {
        let mut r = rng();
        let mut s = DynamicLightingSystem::new(&mut r);
        let mk = |id: &str, h: f64| ShadowCaster {
            id: id.into(),
            position: Pt { x: 0.0, y: 0.0 },
            size: Size {
                width: 1.0,
                height: 1.0,
            },
            height: h,
            kind: "tree".into(),
            shadow_quality: "low".into(),
        };
        s.add_shadow_caster(mk("a", 1.0));
        s.add_shadow_caster(mk("b", 2.0));
        s.add_shadow_caster(mk("a", 3.0));
        assert_eq!(s.get_shadow_casters().len(), 2);
        assert_eq!(s.get_shadow_casters()[0].height, 3.0);
        s.remove_shadow_caster("a");
        assert_eq!(s.get_shadow_casters().len(), 1);
    }
}
