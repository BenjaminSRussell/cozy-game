//! Port of the logic of `src/engine/ParticleSystem.ts` (`AdvancedParticleSystem`, canvas-2D particles):
//! spawning per type, physics `update`, seasonal spawning, player interaction, config.
//! `Math.random` -> explicit `&mut Rng` (same call order); `Date.now()` -> explicit `now_ms`; the canvas
//! is represented only by its `width`/`height` (read at spawn/update time); `render`/`drawStar` stay in TS and
//! read particles through [`AdvancedParticleSystem::particles`] / `getParticles`.
//!
//! Constructors: `AdvancedParticleSystem::new(width, height, PartialConfig)` == TS
//! `new AdvancedParticleSystem(canvas, partialConfig)`; `AdvancedParticleSystem::default()` ==
//! `new(800.0, 600.0, PartialConfig::default())` (defaults maxParticles 200, spawnRate 2,
//! windForce {0.1, 0}, gravity 0.05, enabled true).
//!
//! `call(func, args, rng)`: `args` is a JSON array of positional TS args. Accepted `func`:
//! spawnParticle(type, x?, y?), update(dt), spawnSeasonalParticles(season, weather, nowMs),
//! setPlayerPosition(x, y), updateConfig(partial), clear, getParticleCount, plus helpers
//! setCanvasSize(w, h), getParticles, getConfig, snapshot.
use crate::rng::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Particle {
    pub id: u32,
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub size: f64,
    pub color: String,
    pub alpha: f64,
    pub life: f64,
    pub max_life: f64,
    #[serde(rename = "type")]
    pub kind: String,
    pub rotation: f64,
    pub rotation_speed: f64,
    pub wiggle: f64,
    pub wiggle_speed: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow_intensity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pulse_speed: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vec2f {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticleSystemConfig {
    pub max_particles: f64,
    pub spawn_rate: f64,
    pub wind_force: Vec2f,
    pub gravity: f64,
    pub enabled: bool,
}

/// `Partial<ParticleSystemConfig>`
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartialConfig {
    #[serde(default)]
    pub max_particles: Option<f64>,
    #[serde(default)]
    pub spawn_rate: Option<f64>,
    #[serde(default)]
    pub wind_force: Option<Vec2f>,
    #[serde(default)]
    pub gravity: Option<f64>,
    #[serde(default)]
    pub enabled: Option<bool>,
}

impl ParticleSystemConfig {
    fn apply(&mut self, p: &PartialConfig) {
        if let Some(v) = p.max_particles {
            self.max_particles = v;
        }
        if let Some(v) = p.spawn_rate {
            self.spawn_rate = v;
        }
        if let Some(v) = p.wind_force {
            self.wind_force = v;
        }
        if let Some(v) = p.gravity {
            self.gravity = v;
        }
        if let Some(v) = p.enabled {
            self.enabled = v;
        }
    }
}

#[derive(Debug, Clone)]
pub struct AdvancedParticleSystem {
    particles: Vec<Particle>,
    particle_id_counter: u32,
    pub config: ParticleSystemConfig,
    pub canvas_width: f64,
    pub canvas_height: f64,
    last_spawn_time: f64,
    player_position: Vec2f,
    time: f64,
}

impl Default for AdvancedParticleSystem {
    fn default() -> Self {
        Self::new(800.0, 600.0, &PartialConfig::default())
    }
}

impl AdvancedParticleSystem {
    pub fn new(width: f64, height: f64, config: &PartialConfig) -> Self {
        let mut c = ParticleSystemConfig {
            max_particles: 200.0,
            spawn_rate: 2.0,
            wind_force: Vec2f { x: 0.1, y: 0.0 },
            gravity: 0.05,
            enabled: true,
        };
        c.apply(config);
        AdvancedParticleSystem {
            particles: Vec::new(),
            particle_id_counter: 0,
            config: c,
            canvas_width: width,
            canvas_height: height,
            last_spawn_time: 0.0,
            player_position: Vec2f { x: 0.0, y: 0.0 },
            time: 0.0,
        }
    }

    pub fn particles(&self) -> &[Particle] {
        &self.particles
    }

    pub fn set_canvas_size(&mut self, width: f64, height: f64) {
        self.canvas_width = width;
        self.canvas_height = height;
    }

    pub fn spawn_particle(&mut self, kind: &str, x: Option<f64>, y: Option<f64>, rng: &mut Rng) {
        if self.particles.len() as f64 >= self.config.max_particles {
            return;
        }
        let id = self.particle_id_counter;
        self.particle_id_counter += 1;
        let px = x.unwrap_or_else(|| rng.next_f64() * self.canvas_width);
        let mut p = Particle {
            id,
            x: px,
            y: y.unwrap_or(-10.0),
            vx: 0.0,
            vy: 0.0,
            size: 0.0,
            color: String::new(),
            alpha: 1.0,
            life: 0.0,
            max_life: 0.0,
            kind: kind.to_string(),
            rotation: rng.next_f64() * std::f64::consts::PI * 2.0,
            rotation_speed: 0.0,
            wiggle: 0.0,
            wiggle_speed: 0.0,
            glow_intensity: None,
            pulse_speed: None,
        };
        match kind {
            "firefly" => {
                p.size = 2.0 + rng.next_f64() * 2.0;
                p.color = "#FFFF00".into();
                p.max_life = 300.0 + rng.next_f64() * 200.0;
                p.vx = (rng.next_f64() - 0.5) * 0.5;
                p.vy = (rng.next_f64() - 0.5) * 0.5;
                p.glow_intensity = Some(0.5 + rng.next_f64() * 0.5);
                p.pulse_speed = Some(0.02 + rng.next_f64() * 0.03);
                p.wiggle = 0.5;
                p.wiggle_speed = 0.05;
            }
            "leaf" => {
                p.size = 4.0 + rng.next_f64() * 4.0;
                const COLORS: [&str; 4] = ["#D2691E", "#FF8C00", "#FFD700", "#DC143C"];
                p.color = COLORS[(rng.next_f64() * 4.0).floor() as usize].into();
                p.max_life = 200.0 + rng.next_f64() * 100.0;
                p.vx = (rng.next_f64() - 0.5) * 1.0;
                p.vy = 0.5 + rng.next_f64() * 0.5;
                p.rotation_speed = (rng.next_f64() - 0.5) * 0.1;
                p.wiggle = 2.0;
                p.wiggle_speed = 0.02;
            }
            "snow" => {
                p.size = 1.0 + rng.next_f64() * 3.0;
                p.color = "#FFFFFF".into();
                p.max_life = 400.0 + rng.next_f64() * 200.0;
                p.vx = (rng.next_f64() - 0.5) * 0.3;
                p.vy = 0.5 + rng.next_f64() * 0.3;
                p.wiggle = 0.3;
                p.wiggle_speed = 0.03;
            }
            "rain" => {
                p.size = 1.0 + rng.next_f64() * 2.0;
                p.color = "#87CEEB".into();
                p.max_life = 100.0 + rng.next_f64() * 50.0;
                p.vx = self.config.wind_force.x;
                p.vy = 5.0 + rng.next_f64() * 3.0;
            }
            "pollen" => {
                p.size = 1.0 + rng.next_f64() * 1.5;
                p.color = "#FFFFE0".into();
                p.max_life = 150.0 + rng.next_f64() * 100.0;
                p.vx = (rng.next_f64() - 0.5) * 0.8;
                p.vy = (rng.next_f64() - 0.5) * 0.2;
                p.wiggle = 1.0;
                p.wiggle_speed = 0.08;
            }
            "sparkle" => {
                p.size = 1.0 + rng.next_f64() * 2.0;
                p.color = "#FFFFFF".into();
                p.max_life = 30.0 + rng.next_f64() * 30.0;
                p.vx = 0.0;
                p.vy = 0.0;
                p.glow_intensity = Some(1.0);
                p.pulse_speed = Some(0.1);
            }
            "dust" => {
                p.size = 0.5 + rng.next_f64() * 1.5;
                p.color = "#D2B48C".into();
                p.max_life = 100.0 + rng.next_f64() * 50.0;
                p.vx = (rng.next_f64() - 0.5) * 0.5;
                p.vy = (rng.next_f64() - 0.5) * 0.5;
                p.wiggle = 0.2;
                p.wiggle_speed = 0.04;
            }
            _ => {}
        }
        self.particles.push(p);
    }

    pub fn update(&mut self, delta_time: f64) {
        if !self.config.enabled {
            return;
        }
        self.time += delta_time;
        let (time, cfg, pl) = (self.time, self.config.clone(), self.player_position);
        let (w, h) = (self.canvas_width, self.canvas_height);
        self.particles.retain_mut(|p| {
            p.life += 1.0;
            p.vx += cfg.wind_force.x;
            p.vy += cfg.gravity;
            if p.wiggle > 0.0 {
                p.vx += (time * p.wiggle_speed + f64::from(p.id)).sin() * p.wiggle;
            }
            p.x += p.vx;
            p.y += p.vy;
            p.rotation += p.rotation_speed;
            let life_ratio = p.life / p.max_life;
            p.alpha = (1.0 - life_ratio).max(0.0);
            let dx = p.x - pl.x;
            let dy = p.y - pl.y;
            let distance = (dx * dx + dy * dy).sqrt();
            if distance < 50.0 && p.kind == "firefly" {
                p.vx -= dx * 0.001;
                p.vy -= dy * 0.001;
            } else if distance < 30.0 {
                let force = (30.0 - distance) / 30.0;
                p.vx += (dx / distance) * force * 0.5;
                p.vy += (dy / distance) * force * 0.5;
            }
            p.life < p.max_life && p.y < h + 10.0 && p.x > -10.0 && p.x < w + 10.0
        });
    }

    pub fn spawn_seasonal_particles(
        &mut self,
        season: &str,
        weather: &str,
        now_ms: f64,
        rng: &mut Rng,
    ) {
        if now_ms - self.last_spawn_time < 1000.0 / self.config.spawn_rate {
            return;
        }
        self.last_spawn_time = now_ms;
        match season {
            "spring" => {
                if rng.next_f64() < 0.3 {
                    self.spawn_particle("pollen", None, None, rng);
                }
                if rng.next_f64() < 0.1 {
                    self.spawn_particle("firefly", None, None, rng);
                }
            }
            "summer" => {
                if rng.next_f64() < 0.2 {
                    self.spawn_particle("firefly", None, None, rng);
                }
                if weather == "rain" && rng.next_f64() < 0.8 {
                    self.spawn_particle("rain", None, None, rng);
                }
            }
            "fall" => {
                if rng.next_f64() < 0.4 {
                    self.spawn_particle("leaf", None, None, rng);
                }
                if rng.next_f64() < 0.05 {
                    self.spawn_particle("firefly", None, None, rng);
                }
            }
            "winter" if weather == "snow" && rng.next_f64() < 0.9 => {
                self.spawn_particle("snow", None, None, rng);
            }
            _ => {}
        }
        if rng.next_f64() < 0.1 {
            self.spawn_particle("dust", None, None, rng);
        }
    }

    pub fn set_player_position(&mut self, x: f64, y: f64) {
        self.player_position = Vec2f { x, y };
    }

    pub fn update_config(&mut self, c: &PartialConfig) {
        self.config.apply(c);
    }

    pub fn clear(&mut self) {
        self.particles.clear();
    }

    pub fn get_particle_count(&self) -> usize {
        self.particles.len()
    }

    /// Full private state (for parity tests).
    pub fn snapshot(&self) -> Value {
        json!({
            "particles": self.particles,
            "particleIdCounter": self.particle_id_counter,
            "config": self.config,
            "lastSpawnTime": self.last_spawn_time,
            "playerPosition": self.player_position,
            "time": self.time,
        })
    }

    pub fn call(&mut self, func: &str, args: &Value, rng: &mut Rng) -> Result<Value, String> {
        let f = |i: usize| {
            args.get(i)
                .and_then(Value::as_f64)
                .ok_or_else(|| format!("{func}: arg {i} must be a number"))
        };
        let s = |i: usize| {
            args.get(i)
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{func}: arg {i} must be a string"))
        };
        let of = |i: usize| args.get(i).and_then(Value::as_f64);
        match func {
            "spawnParticle" => {
                self.spawn_particle(s(0)?, of(1), of(2), rng);
                Ok(Value::Null)
            }
            "update" => {
                self.update(f(0)?);
                Ok(Value::Null)
            }
            "spawnSeasonalParticles" => {
                self.spawn_seasonal_particles(s(0)?, s(1)?, f(2)?, rng);
                Ok(Value::Null)
            }
            "setPlayerPosition" => {
                self.set_player_position(f(0)?, f(1)?);
                Ok(Value::Null)
            }
            "updateConfig" => {
                let c: PartialConfig =
                    serde_json::from_value(args.get(0).cloned().unwrap_or_default())
                        .map_err(|e| format!("updateConfig: {e}"))?;
                self.update_config(&c);
                Ok(Value::Null)
            }
            "clear" => {
                self.clear();
                Ok(Value::Null)
            }
            "getParticleCount" => Ok(json!(self.get_particle_count())),
            "setCanvasSize" => {
                self.set_canvas_size(f(0)?, f(1)?);
                Ok(Value::Null)
            }
            "getParticles" => serde_json::to_value(&self.particles).map_err(|e| e.to_string()),
            "getConfig" => serde_json::to_value(&self.config).map_err(|e| e.to_string()),
            "snapshot" => Ok(self.snapshot()),
            _ => Err(format!("AdvancedParticleSystem: unknown func {func}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_respects_cap_and_ids() {
        let mut p = AdvancedParticleSystem::new(
            100.0,
            100.0,
            &PartialConfig {
                max_particles: Some(2.0),
                ..Default::default()
            },
        );
        let mut r = Rng::new(1);
        for _ in 0..5 {
            p.spawn_particle("snow", None, None, &mut r);
        }
        assert_eq!(p.get_particle_count(), 2);
        assert_eq!(p.particles()[1].id, 1);
        assert_eq!(p.particles()[0].color, "#FFFFFF");
        assert_eq!(p.particles()[0].y, -10.0);
    }

    #[test]
    fn explicit_position_skips_x_random() {
        let mut a = AdvancedParticleSystem::default();
        let mut b = AdvancedParticleSystem::default();
        let (mut ra, mut rb) = (Rng::new(3), Rng::new(3));
        a.spawn_particle("dust", Some(5.0), Some(6.0), &mut ra);
        b.spawn_particle("dust", None, Some(6.0), &mut rb);
        assert_eq!(a.particles()[0].x, 5.0);
        // `b` consumed one extra random for x, so rotation differs.
        assert_ne!(a.particles()[0].rotation, b.particles()[0].rotation);
    }

    #[test]
    fn update_expires_and_disabled_is_noop() {
        let mut p = AdvancedParticleSystem::default();
        let mut r = Rng::new(2);
        p.spawn_particle("sparkle", Some(400.0), Some(300.0), &mut r);
        p.update_config(&PartialConfig {
            enabled: Some(false),
            ..Default::default()
        });
        p.update(1.0);
        assert_eq!(p.particles()[0].life, 0.0);
        p.update_config(&PartialConfig {
            enabled: Some(true),
            ..Default::default()
        });
        for _ in 0..70 {
            p.update(1.0);
        }
        assert_eq!(p.get_particle_count(), 0);
    }

    #[test]
    fn seasonal_spawn_is_rate_limited() {
        let mut p = AdvancedParticleSystem::default();
        let mut r = Rng::new(8);
        p.spawn_seasonal_particles("fall", "clear", 10_000.0, &mut r);
        let n = r.clone().next_f64();
        p.spawn_seasonal_particles("fall", "clear", 10_100.0, &mut r);
        assert_eq!(r.next_f64(), n, "throttled call must not consume rng");
    }

    #[test]
    fn call_dispatch() {
        let mut p = AdvancedParticleSystem::default();
        let mut r = Rng::new(4);
        p.call("spawnParticle", &json!(["firefly", 10, 10]), &mut r)
            .unwrap();
        p.call("setPlayerPosition", &json!([10, 10]), &mut r)
            .unwrap();
        p.call("update", &json!([0.016]), &mut r).unwrap();
        assert_eq!(p.call("getParticleCount", &json!([]), &mut r).unwrap(), 1);
        assert!(p.call("bogus", &json!([]), &mut r).is_err());
    }
}
