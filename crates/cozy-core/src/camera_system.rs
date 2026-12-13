//! Port of `src/rendering/CameraSystem.ts` (pure camera state/math; it has no canvas drawing).
//! `RenderObject` is reduced to the fields culling reads ([`CullObject`]); culling returns indices into the input.
use crate::math::{js_max, js_min, lerp};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraBounds {
    pub min: Vec2,
    pub max: Vec2,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraShake {
    pub intensity: f64,
    pub duration: f64,
    pub frequency: f64,
    pub current_time: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct CameraFollowTarget {
    pub position: Vec2,
    pub offset: Option<Vec2>,
    pub smoothing: Option<f64>,
    pub bounds: Option<CameraBounds>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FarmMapBounds {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

/// The fields of `RenderObject` that visibility culling reads.
#[derive(Debug, Clone, Copy)]
pub struct CullObject {
    pub position: Vec2,
    pub size: Vec2,
    pub scale: Option<Vec2>,
    pub visible: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ViewportCullingResult {
    pub visible: Vec<usize>,
    pub culled: Vec<usize>,
    pub total_objects: usize,
    pub culling_ratio: f64,
}

const DEADZONE_WIDTH: f64 = 80.0;
const DEADZONE_HEIGHT: f64 = 60.0;
const DEADZONE_FOLLOW: f64 = 0.08;

#[derive(Debug, Clone)]
pub struct CameraSystem {
    pub position: Vec2,
    pub zoom: f64,
    pub rotation: f64,
    pub viewport: Vec2,
    pub bounds: CameraBounds,
    pub target_position: Vec2,
    pub target_zoom: f64,
    pub target_rotation: f64,
    pub follow_target: Option<CameraFollowTarget>,
    pub tracked_player: Option<Vec2>,
    pub farm_map: Option<FarmMapBounds>,
    pub shake: Option<CameraShake>,
    pub shake_offset: Vec2,
    pub smoothing: f64,
    pub min_zoom: f64,
    pub max_zoom: f64,
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    js_max(lo, js_min(hi, v))
}

impl CameraSystem {
    pub fn new(viewport_width: f64, viewport_height: f64) -> Self {
        Self {
            position: Vec2::new(0.0, 0.0),
            zoom: 1.0,
            rotation: 0.0,
            viewport: Vec2::new(viewport_width, viewport_height),
            bounds: CameraBounds {
                min: Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
                max: Vec2::new(f64::INFINITY, f64::INFINITY),
                enabled: false,
            },
            target_position: Vec2::new(0.0, 0.0),
            target_zoom: 1.0,
            target_rotation: 0.0,
            follow_target: None,
            tracked_player: None,
            farm_map: None,
            shake: None,
            shake_offset: Vec2::new(0.0, 0.0),
            smoothing: 0.1,
            min_zoom: 0.5,
            max_zoom: 3.0,
        }
    }

    pub fn update(&mut self, delta_time: f64) {
        self.position.x -= self.shake_offset.x;
        self.position.y -= self.shake_offset.y;
        self.shake_offset = Vec2::new(0.0, 0.0);

        let t = 1.0 - (1.0 - self.smoothing).powf(delta_time * 60.0);
        let dx = self.target_position.x - self.position.x;
        let dy = self.target_position.y - self.position.y;
        self.position.x = if dx.abs() < 0.5 {
            self.target_position.x
        } else {
            lerp(self.position.x, self.target_position.x, t)
        };
        self.position.y = if dy.abs() < 0.5 {
            self.target_position.y
        } else {
            lerp(self.position.y, self.target_position.y, t)
        };

        let zoom_delta = self.target_zoom - self.zoom;
        self.zoom = if zoom_delta.abs() < 0.001 {
            self.target_zoom
        } else {
            lerp(self.zoom, self.target_zoom, t)
        };

        self.rotation = lerp(self.rotation, self.target_rotation, self.smoothing);

        if self.follow_target.is_some() {
            self.update_follow_target();
        }
        self.apply_deadzone_follow();
        if self.shake.is_some() {
            self.update_shake(delta_time);
        }
        self.enforce_bounds();
    }

    pub fn set_position(&mut self, p: Vec2) {
        self.position = p;
        self.target_position = p;
        self.shake_offset = Vec2::new(0.0, 0.0);
    }

    pub fn move_to(&mut self, p: Vec2) {
        self.target_position = p;
    }

    pub fn move_by(&mut self, o: Vec2) {
        self.target_position.x += o.x;
        self.target_position.y += o.y;
    }

    pub fn set_zoom(&mut self, zoom: f64) {
        self.target_zoom = clamp(zoom, self.min_zoom, self.max_zoom);
        self.zoom = self.target_zoom;
    }

    pub fn zoom_to(&mut self, zoom: f64) {
        self.target_zoom = clamp(zoom, self.min_zoom, self.max_zoom);
    }

    pub fn zoom_by(&mut self, factor: f64) {
        self.target_zoom = clamp(self.target_zoom * factor, self.min_zoom, self.max_zoom);
    }

    pub fn set_rotation(&mut self, r: f64) {
        self.rotation = r;
        self.target_rotation = r;
    }

    pub fn rotate_to(&mut self, r: f64) {
        self.target_rotation = r;
    }

    pub fn rotate_by(&mut self, a: f64) {
        self.target_rotation += a;
    }

    pub fn set_follow_target(&mut self, target: CameraFollowTarget) {
        if let Some(b) = target.bounds {
            self.bounds = b;
        }
        self.follow_target = Some(target);
    }

    pub fn clear_follow_target(&mut self) {
        self.follow_target = None;
    }

    pub fn follow_player(&mut self, player: Vec2, farm_map: FarmMapBounds) {
        self.tracked_player = Some(player);
        self.farm_map = Some(farm_map);
    }

    pub fn clear_player_follow(&mut self) {
        self.tracked_player = None;
        self.farm_map = None;
    }

    fn apply_deadzone_follow(&mut self) {
        let (Some(player), Some(farm)) = (self.tracked_player, self.farm_map) else {
            return;
        };
        let screen = self.world_to_screen(player);
        let mid_x = self.viewport.x / 2.0;
        let mid_y = self.viewport.y / 2.0;
        let outside = (screen.x - mid_x).abs() > DEADZONE_WIDTH / 2.0
            || (screen.y - mid_y).abs() > DEADZONE_HEIGHT / 2.0;
        if outside {
            self.position.x = lerp(self.position.x, player.x, DEADZONE_FOLLOW);
            self.position.y = lerp(self.position.y, player.y, DEADZONE_FOLLOW);
        }
        self.clamp_view_to_farm_map(farm);
        self.target_position = self.position;
    }

    fn clamp_view_to_farm_map(&mut self, farm: FarmMapBounds) {
        let half_w = self.viewport.x / (2.0 * self.zoom);
        let half_h = self.viewport.y / (2.0 * self.zoom);
        let mut min_x = farm.min_x + half_w;
        let mut max_x = farm.max_x - half_w;
        if min_x > max_x {
            let mid = (farm.min_x + farm.max_x) / 2.0;
            min_x = mid;
            max_x = mid;
        }
        let mut min_y = farm.min_y + half_h;
        let mut max_y = farm.max_y - half_h;
        if min_y > max_y {
            let mid = (farm.min_y + farm.max_y) / 2.0;
            min_y = mid;
            max_y = mid;
        }
        self.position.x = js_max(min_x, js_min(max_x, self.position.x));
        self.position.y = js_max(min_y, js_min(max_y, self.position.y));
    }

    fn update_follow_target(&mut self) {
        let Some(target) = self.follow_target else {
            return;
        };
        let offset = target.offset.unwrap_or(Vec2::new(0.0, 0.0));
        // `target.smoothing || this.smoothing`: 0 and NaN fall back.
        let smoothing = match target.smoothing {
            Some(s) if s != 0.0 && !s.is_nan() => s,
            _ => self.smoothing,
        };
        let dx = target.position.x + offset.x;
        let dy = target.position.y + offset.y;
        self.target_position.x = lerp(self.target_position.x, dx, smoothing);
        self.target_position.y = lerp(self.target_position.y, dy, smoothing);
    }

    pub fn start_shake(&mut self, intensity: f64, duration: f64, frequency: f64) {
        self.shake = Some(CameraShake {
            intensity,
            duration,
            frequency,
            current_time: 0.0,
        });
    }

    fn update_shake(&mut self, delta_time: f64) {
        let Some(mut s) = self.shake else { return };
        s.current_time += delta_time;
        if s.current_time >= s.duration {
            self.shake = None;
            return;
        }
        let progress = s.current_time / s.duration;
        let decay = 1.0 - progress;
        let ox = (s.current_time * s.frequency).sin() * s.intensity * decay;
        let oy = (s.current_time * s.frequency * 1.3).cos() * s.intensity * decay;
        self.position.x += ox;
        self.position.y += oy;
        self.shake_offset = Vec2::new(ox, oy);
        self.shake = Some(s);
    }

    pub fn world_to_screen(&self, w: Vec2) -> Vec2 {
        let cos = (-self.rotation).cos();
        let sin = (-self.rotation).sin();
        let tx = w.x - self.position.x;
        let ty = w.y - self.position.y;
        let rx = tx * cos - ty * sin;
        let ry = tx * sin + ty * cos;
        Vec2::new(
            rx * self.zoom + self.viewport.x / 2.0,
            ry * self.zoom + self.viewport.y / 2.0,
        )
    }

    pub fn screen_to_world(&self, s: Vec2) -> Vec2 {
        let ux = (s.x - self.viewport.x / 2.0) / self.zoom;
        let uy = (s.y - self.viewport.y / 2.0) / self.zoom;
        let cos = self.rotation.cos();
        let sin = self.rotation.sin();
        let rx = ux * cos - uy * sin;
        let ry = ux * sin + uy * cos;
        Vec2::new(rx + self.position.x, ry + self.position.y)
    }

    /// (min, max) of the four viewport corners in world space.
    pub fn get_world_bounds(&self) -> (Vec2, Vec2) {
        let corners = [
            Vec2::new(0.0, 0.0),
            Vec2::new(self.viewport.x, 0.0),
            Vec2::new(self.viewport.x, self.viewport.y),
            Vec2::new(0.0, self.viewport.y),
        ];
        let w: Vec<Vec2> = corners.iter().map(|c| self.screen_to_world(*c)).collect();
        let fold = |f: fn(f64, f64) -> f64, g: fn(&Vec2) -> f64| {
            w.iter().skip(1).fold(g(&w[0]), |a, c| f(a, g(c)))
        };
        (
            Vec2::new(fold(js_min, |c| c.x), fold(js_min, |c| c.y)),
            Vec2::new(fold(js_max, |c| c.x), fold(js_max, |c| c.y)),
        )
    }

    pub fn is_visible(&self, o: &CullObject, padding: f64) -> bool {
        let (omin, omax) = object_bounds(o);
        let (mut vmin, mut vmax) = self.get_world_bounds();
        vmin.x -= padding;
        vmin.y -= padding;
        vmax.x += padding;
        vmax.y += padding;
        !(omax.x < vmin.x || omin.x > vmax.x || omax.y < vmin.y || omin.y > vmax.y)
    }

    pub fn cull_objects(&self, objects: &[CullObject], padding: f64) -> ViewportCullingResult {
        let mut visible = Vec::new();
        let mut culled = Vec::new();
        for (i, o) in objects.iter().enumerate() {
            if o.visible == Some(false) || !self.is_visible(o, padding) {
                culled.push(i);
            } else {
                visible.push(i);
            }
        }
        let ratio = culled.len() as f64 / objects.len() as f64;
        ViewportCullingResult {
            visible,
            culled,
            total_objects: objects.len(),
            culling_ratio: ratio,
        }
    }

    pub fn set_bounds(&mut self, b: CameraBounds) {
        self.bounds = b;
    }

    pub fn set_bounds_enabled(&mut self, enabled: bool) {
        self.bounds.enabled = enabled;
    }

    fn enforce_bounds(&mut self) {
        if !self.bounds.enabled {
            return;
        }
        let (wmin, wmax) = self.get_world_bounds();
        let b = self.bounds;
        if wmin.x < b.min.x {
            self.target_position.x += b.min.x - wmin.x;
        }
        if wmax.x > b.max.x {
            self.target_position.x -= wmax.x - b.max.x;
        }
        if wmin.y < b.min.y {
            self.target_position.y += b.min.y - wmin.y;
        }
        if wmax.y > b.max.y {
            self.target_position.y -= wmax.y - b.max.y;
        }
    }

    pub fn set_smoothing(&mut self, s: f64) {
        self.smoothing = clamp(s, 0.0, 1.0);
    }

    pub fn set_zoom_limits(&mut self, min_zoom: f64, max_zoom: f64) {
        self.min_zoom = js_max(0.5, min_zoom);
        self.max_zoom = js_max(self.min_zoom, max_zoom);
    }

    pub fn resize(&mut self, w: f64, h: f64) {
        self.viewport = Vec2::new(w, h);
    }

    pub fn get_matrix(&self) -> [f64; 9] {
        let cos = (-self.rotation).cos();
        let sin = (-self.rotation).sin();
        let z = self.zoom;
        [
            cos * z,
            sin * z,
            0.0,
            -sin * z,
            cos * z,
            0.0,
            -self.position.x * z + self.viewport.x / 2.0,
            -self.position.y * z + self.viewport.y / 2.0,
            1.0,
        ]
    }

    pub fn reset(&mut self) {
        self.position = Vec2::new(0.0, 0.0);
        self.target_position = Vec2::new(0.0, 0.0);
        self.zoom = 1.0;
        self.target_zoom = 1.0;
        self.rotation = 0.0;
        self.target_rotation = 0.0;
        self.follow_target = None;
        self.tracked_player = None;
        self.farm_map = None;
        self.shake = None;
        self.shake_offset = Vec2::new(0.0, 0.0);
    }
}

fn object_bounds(o: &CullObject) -> (Vec2, Vec2) {
    let s = o.scale.unwrap_or(Vec2::new(1.0, 1.0));
    let hw = (o.size.x * s.x) / 2.0;
    let hh = (o.size.y * s.y) / 2.0;
    (
        Vec2::new(o.position.x - hw, o.position.y - hh),
        Vec2::new(o.position.x + hw, o.position.y + hh),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(c: &mut CameraSystem, n: usize) {
        for _ in 0..n {
            c.update(1.0 / 60.0);
        }
    }

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() < tol, "{a} vs {b}");
    }

    #[test]
    fn arrival_snap() {
        let mut c = CameraSystem::new(800.0, 600.0);
        c.move_to(Vec2::new(240.0, -80.0));
        step(&mut c, 1);
        assert!(c.position.x != 240.0 && c.position.y != -80.0);
        step(&mut c, 999);
        assert_eq!(c.position, Vec2::new(240.0, -80.0));

        let mut c = CameraSystem::new(800.0, 600.0);
        c.move_to(Vec2::new(0.4, -0.49));
        step(&mut c, 1);
        assert_eq!(c.position, Vec2::new(0.4, -0.49));

        let mut c = CameraSystem::new(800.0, 600.0);
        c.zoom_to(2.0);
        step(&mut c, 1);
        assert!(c.zoom != 2.0);
        step(&mut c, 999);
        assert_eq!(c.zoom, 2.0);
        c.set_zoom(1.0);
        c.zoom_to(1.0005);
        step(&mut c, 1);
        assert_eq!(c.zoom, 1.0005);
    }

    #[test]
    fn frame_rate_independent() {
        let at = |dt: f64| {
            let mut c = CameraSystem::new(800.0, 600.0);
            c.move_to(Vec2::new(200.0, -80.0));
            c.zoom_to(2.0);
            c.update(dt);
            (c.position.x, c.position.y, c.zoom)
        };
        let a60 = at(0.0167);
        close(a60.0 / 200.0, 0.1, 5e-4);
        close(a60.1 / -80.0, 0.1, 5e-4);
        close(a60.2 - 1.0, 0.1, 5e-4);
        let a120 = at(0.0083);
        close(a120.0 / 200.0, 0.053, 5e-3);
        close(a120.2 - 1.0, 0.053, 5e-3);
        assert!(a120.0 < a60.0 / 1.5);

        let travel = |dt: f64, secs: f64| {
            let mut c = CameraSystem::new(800.0, 600.0);
            c.move_to(Vec2::new(1000.0, -400.0));
            c.zoom_to(3.0);
            for _ in 0..(secs / dt).round() as usize {
                c.update(dt);
            }
            c
        };
        let slow = travel(1.0 / 30.0, 0.5);
        let fast = travel(1.0 / 120.0, 0.5);
        close(fast.position.x, slow.position.x, 5e-5);
        close(fast.position.y, slow.position.y, 5e-5);
        close(fast.zoom, slow.zoom, 5e-5);
        assert!(slow.position.x > 900.0 && slow.position.x < 1000.0);
    }

    #[test]
    fn zoom_limits() {
        let mut c = CameraSystem::new(800.0, 600.0);
        c.set_zoom(0.1);
        assert_eq!((c.zoom, c.target_zoom), (0.5, 0.5));
        c.set_zoom(10.0);
        assert_eq!((c.zoom, c.target_zoom), (3.0, 3.0));
        c.set_zoom(1.5);
        assert_eq!((c.zoom, c.target_zoom), (1.5, 1.5));
        c.zoom_to(0.01);
        assert_eq!(c.target_zoom, 0.5);
        step(&mut c, 1000);
        assert_eq!(c.zoom, 0.5);
        c.set_zoom_limits(0.1, 5.0);
        c.set_zoom(0.1);
        assert_eq!((c.zoom, c.target_zoom), (0.5, 0.5));
    }

    #[test]
    fn shake_offsets_and_clears() {
        let mut c = CameraSystem::new(800.0, 600.0);
        c.start_shake(10.0, 0.5, 20.0);
        let dt = 0.1;
        let mut elapsed = 0.0;
        while elapsed + dt < 0.5 {
            c.update(dt);
            let time = elapsed + dt;
            let decay = 1.0 - time / 0.5;
            close(c.position.x, (time * 20.0).sin() * 10.0 * decay, 1e-8);
            close(c.position.y, (time * 20.0 * 1.3).cos() * 10.0 * decay, 1e-8);
            assert!(c.shake.is_some());
            elapsed += dt;
        }
        c.update(dt);
        assert!(c.shake.is_none());
        assert_eq!(c.position, Vec2::new(0.0, 0.0));
    }

    #[test]
    fn shake_keeps_follow_on_unshaken_position() {
        let mut shaken = CameraSystem::new(800.0, 600.0);
        let mut calm = CameraSystem::new(800.0, 600.0);
        shaken.move_to(Vec2::new(240.0, -80.0));
        calm.move_to(Vec2::new(240.0, -80.0));
        shaken.start_shake(10.0, 0.5, 20.0);
        let dt = 0.1;
        let mut elapsed = 0.0;
        while elapsed + dt < 0.5 {
            shaken.update(dt);
            calm.update(dt);
            assert!(shaken.position.x != calm.position.x);
            elapsed += dt;
        }
        shaken.update(dt);
        calm.update(dt);
        assert!(shaken.shake.is_none());
        close(shaken.position.x, calm.position.x, 1e-6);
        close(shaken.position.y, calm.position.y, 1e-6);
        step(&mut shaken, 1000);
        step(&mut calm, 1000);
        assert_eq!(shaken.position, Vec2::new(240.0, -80.0));
        assert_eq!(calm.position, Vec2::new(240.0, -80.0));
    }

    const OPEN: FarmMapBounds = FarmMapBounds {
        min_x: -100000.0,
        min_y: -100000.0,
        max_x: 100000.0,
        max_y: 100000.0,
    };

    #[test]
    fn deadzone_follow() {
        let mut c = CameraSystem::new(800.0, 600.0);
        c.set_position(Vec2::new(0.0, 0.0));
        c.follow_player(Vec2::new(40.0, -30.0), OPEN);
        step(&mut c, 30);
        assert_eq!(c.position, Vec2::new(0.0, 0.0));

        let mut c = CameraSystem::new(800.0, 600.0);
        c.set_position(Vec2::new(0.0, 0.0));
        c.follow_player(Vec2::new(80.0, -80.0), OPEN);
        c.update(1.0 / 60.0);
        close(c.position.x, 80.0 * 0.08, 1e-8);
        close(c.position.y, -80.0 * 0.08, 1e-8);
        let after = c.position;
        c.update(1.0 / 60.0);
        close(c.position.x, after.x + (80.0 - after.x) * 0.08, 1e-8);
        assert!(c.position.x > after.x && c.position.y < after.y);

        let mut z = CameraSystem::new(800.0, 600.0);
        z.set_zoom(2.0);
        z.set_position(Vec2::new(0.0, 0.0));
        z.follow_player(Vec2::new(25.0, 0.0), OPEN);
        z.update(1.0 / 60.0);
        close(z.position.x, 25.0 * 0.08, 1e-8);
        assert_eq!(z.position.y, 0.0);
    }

    #[test]
    fn clamps_to_farm_map() {
        let mut c = CameraSystem::new(800.0, 600.0);
        let farm = FarmMapBounds {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 800.0,
            max_y: 600.0,
        };
        c.set_zoom(2.0);
        c.set_position(Vec2::new(400.0, 300.0));
        c.follow_player(Vec2::new(10000.0, -10000.0), farm);
        c.update(1.0 / 60.0);
        close(c.position.x, 600.0, 1e-8);
        close(c.position.y, 150.0, 1e-8);
        let (min, max) = c.get_world_bounds();
        assert!(min.x >= -1e-6 && max.x <= 800.0 + 1e-6 && min.y >= -1e-6 && max.y <= 600.0 + 1e-6);
        step(&mut c, 30);
        close(c.position.x, 600.0, 1e-8);
        close(c.position.y, 150.0, 1e-8);
    }

    #[test]
    fn culling_and_transforms() {
        let mut c = CameraSystem::new(800.0, 600.0);
        c.set_rotation(0.7);
        c.set_position(Vec2::new(12.0, -5.0));
        let w = c.screen_to_world(Vec2::new(100.0, 50.0));
        let s = c.world_to_screen(w);
        close(s.x, 100.0, 1e-9);
        close(s.y, 50.0, 1e-9);
        let mut c = CameraSystem::new(800.0, 600.0);
        let o = |x: f64, vis| CullObject {
            position: Vec2::new(x, 0.0),
            size: Vec2::new(10.0, 10.0),
            scale: None,
            visible: vis,
        };
        let r = c.cull_objects(&[o(0.0, None), o(5000.0, None), o(0.0, Some(false))], 0.0);
        assert_eq!((r.visible, r.culled), (vec![0], vec![1, 2]));
        c.resize(100.0, 100.0);
        assert_eq!(c.get_matrix()[6], 50.0);
    }
}
