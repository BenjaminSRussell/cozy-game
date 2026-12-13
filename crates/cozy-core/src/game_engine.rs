//! Port of the logic in `src/engine/GameEngine.ts`.
//! Stays in TypeScript: rAF scheduling, canvas listeners / input callbacks, `Renderer2D5` queueing,
//! debug overlay drawing, `useGameStore` calls (the glue calls these methods, then the store actions).
//! Clocks (`performance.now`, `Date.now`, rAF timestamps) are explicit arguments.
use crate::rng::Rng;
use crate::types::{Vector2D, Vector3D};
use serde::{Deserialize, Serialize};

pub const FIXED_STEP: f64 = 1.0 / 60.0;
pub const MINUTES_PER_SECOND: f64 = 0.1;
const MAX_FRAME_TIME: f64 = 0.25;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameEngineConfig {
    pub target_fps: f64,
    pub time_scale: f64,
    pub enable_debug: bool,
    pub enable_physics: bool,
}

impl Default for GameEngineConfig {
    fn default() -> Self {
        Self {
            target_fps: 60.0,
            time_scale: 1.0,
            enable_debug: false,
            enable_physics: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStats {
    pub fps: f64,
    pub delta_time: f64,
    pub total_elapsed_time: f64,
    pub rendered_objects: f64,
    pub memory_usage: f64,
}

/// Squared Euclidean distance; compare against `radius * radius` to skip `sqrt`.
pub fn distance_sq(a: Vector2D, b: Vector2D) -> f64 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    dx * dx + dy * dy
}

/// Result of the accumulator phase of a frame: run `steps` fixed updates, then render with `alpha`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FrameBegin {
    pub steps: u32,
    pub alpha: f64,
}

/// Result of the bookkeeping phase after rendering.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameEnd {
    /// True when the frame counter hit a multiple of 3600 (auto-save if a world exists).
    pub autosave_due: bool,
    pub fps_updated: bool,
}

/// What the glue must apply to the store for one fixed step.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepOutput {
    pub step: f64,
    /// Argument for `store.advanceTime`.
    pub game_minutes: f64,
    pub update_camera: bool,
    pub update_physics: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameEngineCore {
    pub config: GameEngineConfig,
    pub stats: EngineStats,
    pub is_running: bool,
    pub last_timestamp: f64,
    pub frame_count: f64,
    pub fps_update_time: f64,
    pub accumulator: f64,
    pub interpolation_alpha: f64,
    pub terrain_seed: f64,
    pub game_time: f64,
    pub real_time_at_start: f64,
    pub paused_time: f64,
    pub camera_target: Option<Vector3D>,
    pub camera_lerp_speed: f64,
}

impl GameEngineCore {
    /// `terrain_seed` is `Math.random()` in the original (pass one value from the rng).
    pub fn new(config: Option<GameEngineConfig>, terrain_seed: f64) -> Self {
        Self {
            config: config.unwrap_or_default(),
            stats: EngineStats::default(),
            is_running: false,
            last_timestamp: 0.0,
            frame_count: 0.0,
            fps_update_time: 0.0,
            accumulator: 0.0,
            interpolation_alpha: 0.0,
            terrain_seed,
            game_time: 0.0,
            real_time_at_start: 0.0,
            paused_time: 0.0,
            camera_target: None,
            camera_lerp_speed: 0.1,
        }
    }

    /// Returns false (and does nothing) if already running. `perf_now` = performance.now(), `date_now` = Date.now().
    pub fn start(&mut self, perf_now: f64, date_now: f64) -> bool {
        if self.is_running {
            return false;
        }
        self.is_running = true;
        self.last_timestamp = perf_now;
        self.real_time_at_start = date_now;
        self.fps_update_time = perf_now;
        self.accumulator = 0.0;
        true
    }

    pub fn stop(&mut self) {
        self.is_running = false;
    }

    pub fn pause(&mut self, date_now: f64) {
        self.paused_time = date_now;
    }

    pub fn resume(&mut self, date_now: f64) {
        self.real_time_at_start += date_now - self.paused_time;
        self.paused_time = 0.0;
    }

    /// First half of the rAF loop. `None` if stopped (the frame is ignored).
    /// A late frame is capped at 0.25 s so a hidden tab cannot dump seconds of game time.
    pub fn begin_frame(&mut self, timestamp: f64) -> Option<FrameBegin> {
        if !self.is_running {
            return None;
        }
        let frame_time = ((timestamp - self.last_timestamp) / 1000.0).min(MAX_FRAME_TIME);
        self.last_timestamp = timestamp;
        self.accumulator += frame_time;
        self.stats.delta_time = frame_time;
        let mut steps = 0;
        while self.accumulator >= FIXED_STEP {
            steps += 1;
            self.accumulator -= FIXED_STEP;
        }
        let alpha = self.accumulator / FIXED_STEP;
        self.interpolation_alpha = alpha;
        Some(FrameBegin { steps, alpha })
    }

    /// One fixed step. `has_world` mirrors `store.world` being set: game time still advances without one.
    pub fn fixed_update(&mut self, step: f64, has_world: bool) -> Option<StepOutput> {
        self.game_time += step * self.config.time_scale;
        self.stats.total_elapsed_time = self.game_time;
        if !has_world {
            return None;
        }
        Some(StepOutput {
            step,
            game_minutes: step * MINUTES_PER_SECOND * self.config.time_scale,
            update_camera: self.camera_target.is_some(),
            update_physics: self.config.enable_physics,
        })
    }

    /// Second half of the loop (after render): auto-save cadence and FPS counter.
    pub fn end_frame(&mut self, timestamp: f64) -> FrameEnd {
        let autosave_due = self.frame_count % 3600.0 == 0.0;
        self.frame_count += 1.0;
        let mut fps_updated = false;
        if timestamp - self.fps_update_time >= 1000.0 {
            self.stats.fps = self.frame_count;
            self.frame_count = 0.0;
            self.fps_update_time = timestamp;
            fps_updated = true;
        }
        FrameEnd {
            autosave_due,
            fps_updated,
        }
    }

    pub fn set_camera_target(&mut self, target: Vector3D, lerp_speed: f64) {
        self.camera_target = Some(target);
        self.camera_lerp_speed = lerp_speed;
    }

    /// Smooth follow; returns the new camera (x, y), or `None` when no target is set.
    pub fn update_camera(&self, cam_x: f64, cam_y: f64) -> Option<(f64, f64)> {
        let t = self.camera_target?;
        Some((
            lerp(cam_x, t.x, self.camera_lerp_speed),
            lerp(cam_y, t.y, self.camera_lerp_speed),
        ))
    }

    pub fn get_game_time(&self) -> f64 {
        self.game_time
    }

    pub fn get_stats(&self) -> EngineStats {
        self.stats
    }

    /// `Math.random()` replacement; only the seed changes.
    pub fn regenerate_terrain(&mut self, seed: f64) {
        self.terrain_seed = seed;
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Mulberry32 seeded from a JS number via `seed >>> 0`. For a `Math.random()` seed in [0, 1) that is always 0
/// (original behavior preserved).
pub fn seeded_random(seed: f64) -> Rng {
    Rng::new(js_to_u32(seed))
}

/// `x >>> 0`.
pub fn js_to_u32(x: f64) -> u32 {
    if !x.is_finite() {
        return 0;
    }
    (x.trunc().rem_euclid(4_294_967_296.0)) as u32
}

/// Sprite id for a crop at a growth stage. Stage is floored and clamped to 0..=5 (so there is always a suffix).
pub fn get_crop_sprite_for_stage(crop_type: &str, stage: f64) -> String {
    if stage.is_nan() {
        // TS: `stageSuffixes[NaN]` is undefined, so the bare crop type comes back.
        return crop_type.to_string();
    }
    let safe = stage.floor().clamp(0.0, 5.0) as usize;
    let suffix = [
        "_seed", "_sprout", "_growing", "_mature", "_harvest", "_dead",
    ][safe];
    format!("{crop_type}{suffix}")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerrainTile {
    pub id: String,
    pub sprite_id: String,
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    pub rotation: f64,
    pub opacity: f64,
}

/// Grass tile variation for the terrain layer (32 px grid), drawing order x-major.
/// Random draw order per tile: variation, rotation gate, [rotation pick], scale, opacity.
pub fn terrain_tiles(seed: f64, map_w: f64, map_h: f64) -> Vec<TerrainTile> {
    let mut rng = seeded_random(if seed == 0.0 { 0.0 } else { seed });
    let mut out = Vec::new();
    let mut x = 0.0;
    while x < map_w {
        let mut y = 0.0;
        while y < map_h {
            let variation = (rng.next_f64() * 3.0).floor() as i32;
            let sprite = match variation {
                0 => "grass",
                1 => "grass_variant1",
                _ => "grass_variant2",
            };
            let rotation = if rng.next_f64() > 0.8 {
                (std::f64::consts::PI / 2.0) * (rng.next_f64() * 4.0).floor()
            } else {
                0.0
            };
            let scale = 0.95 + rng.next_f64() * 0.1;
            let opacity = 0.9 + rng.next_f64() * 0.1;
            out.push(TerrainTile {
                id: format!("tile_{}_{}", crate::js_fmt::num(x), crate::js_fmt::num(y)),
                sprite_id: sprite.into(),
                x,
                y,
                scale,
                rotation,
                opacity,
            });
            y += 32.0;
        }
        x += 32.0;
    }
    out
}

/// (sprite id, opacity, tint) for a weather overlay; `None` for normal weather.
pub fn weather_overlay(kind: &str) -> Option<(&'static str, f64, &'static str)> {
    match kind {
        "drought" => Some(("heat_wave", 0.2, "#FFA500")),
        "flood" => Some(("water_overlay", 0.4, "#4169E1")),
        "rain" => Some(("rain_effect", 0.3, "#87CEEB")),
        "storm" => Some(("storm_cloud", 0.5, "#696969")),
        _ => None,
    }
}

pub fn dam_sprite(dam_type: &str) -> &'static str {
    match dam_type {
        "small_dam" => "small_dam_sprite",
        "medium_dam" => "medium_dam_sprite",
        _ => "large_dam_sprite",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(stamps: &[f64]) -> Vec<u32> {
        let mut e = GameEngineCore::new(None, 0.5);
        e.start(stamps[0], 0.0);
        stamps
            .iter()
            .map(|&t| e.begin_frame(t).unwrap().steps)
            .collect()
    }

    #[test]
    fn clamps_late_frame() {
        let mut e = GameEngineCore::new(None, 0.5);
        e.start(1000.0, 0.0);
        e.begin_frame(1000.0).unwrap();
        let f = e.begin_frame(1050.0).unwrap();
        assert!((e.get_stats().delta_time - 0.05).abs() < 1e-12);
        for _ in 0..f.steps {
            e.fixed_update(FIXED_STEP, false);
        }
        let f = e.begin_frame(6050.0).unwrap();
        assert!((e.get_stats().delta_time - 0.25).abs() < 1e-12);
        for _ in 0..f.steps {
            e.fixed_update(FIXED_STEP, false);
        }
        assert!((e.get_game_time() - 0.3).abs() < 0.02);
    }

    #[test]
    fn stopped_engine_ignores_frames() {
        let mut e = GameEngineCore::new(None, 0.5);
        e.start(1000.0, 0.0);
        e.stop();
        assert!(e.begin_frame(20_000.0).is_none());
        assert_eq!(e.get_stats().delta_time, 0.0);
    }

    #[test]
    fn frame_gap_runs_as_fixed_steps() {
        let mut e = GameEngineCore::new(None, 0.5);
        e.start(1000.0, 0.0);
        e.begin_frame(1000.0);
        assert_eq!(e.begin_frame(1100.0).unwrap().steps, 6);
        assert_eq!(e.begin_frame(1600.0).unwrap().steps, 15);
    }

    #[test]
    fn step_counts_at_30_and_120_fps() {
        assert_eq!(&run(&[0.0, 1000.0 / 30.0])[1..], &[2]);
        assert_eq!(
            &run(&[
                0.0,
                1000.0 / 120.0,
                2000.0 / 120.0,
                3000.0 / 120.0,
                4000.0 / 120.0
            ])[1..],
            &[0, 1, 0, 1]
        );
    }

    #[test]
    fn game_minutes_per_step() {
        let mut e = GameEngineCore::new(None, 0.5);
        e.start(5000.0, 0.0);
        e.begin_frame(5000.0);
        let n = e.begin_frame(6000.0).unwrap().steps;
        let mut minutes = 0.0;
        for _ in 0..n {
            minutes += e.fixed_update(FIXED_STEP, true).unwrap().game_minutes;
        }
        assert!((minutes - 0.025).abs() < 1e-3);
        assert!(e.fixed_update(FIXED_STEP, false).is_none());
    }

    #[test]
    fn crop_sprites() {
        assert_eq!(get_crop_sprite_for_stage("wheat", -3.0), "wheat_seed");
        assert_eq!(get_crop_sprite_for_stage("wheat", 9.0), "wheat_dead");
        assert_eq!(get_crop_sprite_for_stage("carrot", 2.0), "carrot_growing");
        assert_eq!(get_crop_sprite_for_stage("corn", 3.7), "corn_mature");
    }

    #[test]
    fn seeded_random_is_stable() {
        assert_eq!(seeded_random(42.0).next_f64(), 0.6011037519201636);
        let (mut a, mut b) = (seeded_random(42.0), seeded_random(42.0));
        for _ in 0..16 {
            assert_eq!(a.next_f64(), b.next_f64());
        }
        assert_eq!(js_to_u32(0.7), 0);
        assert_eq!(js_to_u32(-1.0), u32::MAX);
    }

    #[test]
    fn distance_sq_is_not_length() {
        let (a, b) = (Vector2D { x: 0.0, y: 0.0 }, Vector2D { x: 3.0, y: 4.0 });
        assert_eq!(distance_sq(a, b), 25.0);
        assert!(distance_sq(a, b) < 5.0 * 5.0 + 1.0);
        assert!(distance_sq(a, b) >= 25.0);
    }

    #[test]
    fn camera_follow_and_autosave_cadence() {
        let mut e = GameEngineCore::new(None, 0.5);
        assert!(e.update_camera(0.0, 0.0).is_none());
        e.set_camera_target(
            Vector3D {
                x: 10.0,
                y: 20.0,
                z: 0.0,
            },
            0.5,
        );
        assert_eq!(e.update_camera(0.0, 0.0), Some((5.0, 10.0)));
        e.start(0.0, 0.0);
        assert!(e.end_frame(10.0).autosave_due);
        assert!(!e.end_frame(20.0).autosave_due);
        let r = e.end_frame(1500.0);
        assert!(r.fps_updated);
        assert_eq!(e.get_stats().fps, 3.0);
        e.pause(100.0);
        e.resume(160.0);
        assert_eq!(e.real_time_at_start, 60.0);
    }

    #[test]
    fn terrain_is_deterministic() {
        let t = terrain_tiles(0.4, 64.0, 64.0);
        assert_eq!(t.len(), 4);
        assert_eq!(t, terrain_tiles(0.9, 64.0, 64.0)); // fractional seeds all truncate to 0
        assert_eq!(t[0].id, "tile_0_0");
    }
}
