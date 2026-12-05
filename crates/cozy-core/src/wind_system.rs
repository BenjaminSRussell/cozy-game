//! Port of `src/systems/WindSystem.ts` (logic only).
//! Audio (AudioContext loop synthesis) stays in TypeScript: `enable`/`disable`/`stop`
//! only flip the `active` flag here; TS starts/stops the Web Audio node.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindVector {
    pub x: f64,
    pub y: f64,
    pub strength: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindParticleType {
    Dandelion,
    Leaf,
    Pollen,
    Exhaust,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindParticle {
    pub id: u64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub life: f64,
    pub max_life: f64,
    #[serde(rename = "type")]
    pub kind: WindParticleType,
    pub scale: f64,
    pub rotation: f64,
    pub rotation_speed: f64,
}

/// A particle as supplied by callers (id is assigned by the system).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewWindParticle {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub life: f64,
    pub max_life: f64,
    #[serde(rename = "type")]
    pub kind: WindParticleType,
    pub scale: f64,
    pub rotation: f64,
    pub rotation_speed: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindSystem {
    pub time: f64,
    pub particles: Vec<WindParticle>,
    pub particle_id_counter: u64,
    pub active: bool,
}

const MAX_PARTICLES: usize = 25;
const MAX_X: f64 = 40.0;
const MAX_Y: f64 = 40.0;

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

impl Default for WindSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl WindSystem {
    pub fn new() -> Self {
        Self {
            time: 0.0,
            particles: Vec::new(),
            particle_id_counter: 0,
            active: true,
        }
    }

    pub fn enable(&mut self) {
        self.active = true;
    }

    pub fn disable(&mut self) {
        self.active = false;
    }

    pub fn stop(&mut self) {
        self.disable();
    }

    /// `dt` in seconds. `rng` yields uniform [0, 1) values in the same order as the TS `Math.random` calls.
    pub fn update(&mut self, dt: f64, rng: &mut dyn FnMut() -> f64) {
        if !self.active {
            return;
        }
        self.time += dt;
        self.update_particles(dt);
        self.spawn_particles(dt, rng);
    }

    pub fn add_particle(&mut self, p: NewWindParticle) {
        let id = self.particle_id_counter;
        self.particle_id_counter += 1;
        self.particles.push(WindParticle {
            id,
            x: p.x,
            y: p.y,
            z: p.z,
            vx: p.vx,
            vy: p.vy,
            vz: p.vz,
            life: p.life,
            max_life: p.max_life,
            kind: p.kind,
            scale: p.scale,
            rotation: p.rotation,
            rotation_speed: p.rotation_speed,
        });
    }

    pub fn get_wind_at(&self, x: f64, y: f64) -> WindVector {
        let t = self.time;
        let w1 = (t * 0.2 + x * 0.05 + y * 0.05).sin();
        let w2 = (t * 0.4 + x * 0.1).sin() * (t * 0.3 + y * 0.1).cos() * 0.3;
        let w3 = (t * 0.8 + x * 0.2 + y * 0.2).sin() * 0.1;
        let combined = (w1 + w2 + w3) / 1.4;
        let strength = (combined + 1.0) / 2.0;
        let gust = strength.powf(1.5);
        WindVector {
            x: 0.8 * gust,
            y: 0.4 * gust,
            strength: gust,
        }
    }

    pub fn get_particles(&self) -> &[WindParticle] {
        &self.particles
    }

    fn update_particles(&mut self, dt: f64) {
        let time = self.time;
        // Snapshot wind per particle uses &self; compute inside loop via a copy of time.
        let probe = WindSystem {
            time,
            particles: Vec::new(),
            particle_id_counter: 0,
            active: true,
        };
        // TS iterates backwards; each particle's update is independent so order only matters for removal.
        let mut i = self.particles.len();
        while i > 0 {
            i -= 1;
            let p = &mut self.particles[i];
            p.life -= dt;
            let wind = probe.get_wind_at(p.x, p.y);
            p.vx = lerp(p.vx, wind.x * 0.8, dt);
            p.vy = lerp(p.vy, wind.y * 0.8, dt);
            let lift = (time * 0.5 + p.id as f64).sin() * 0.2;
            p.vz = lerp(p.vz, lift, dt);
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.z += p.vz * dt;
            p.rotation += (p.rotation_speed * 0.3) * dt;
            if p.life <= 0.0 || p.x > MAX_X || p.y > MAX_Y || p.z < 0.0 {
                self.particles.remove(i);
            }
        }
    }

    fn spawn_particles(&mut self, dt: f64, rng: &mut dyn FnMut() -> f64) {
        if self.particles.len() >= MAX_PARTICLES {
            return;
        }
        if rng() < 0.5 * dt {
            self.spawn_particle(rng);
        }
    }

    fn spawn_particle(&mut self, rng: &mut dyn FnMut() -> f64) {
        let start_x = rng() * 30.0;
        let start_y = rng() * 30.0;
        let start_z = 2.0 + rng() * 3.0;
        let r = rng();
        let kind = if r > 0.8 {
            WindParticleType::Leaf
        } else if r > 0.5 {
            WindParticleType::Dandelion
        } else {
            WindParticleType::Pollen
        };
        let id = self.particle_id_counter;
        self.particle_id_counter += 1;
        // Object-literal fields evaluate in source order: life, scale, rotation, rotationSpeed.
        let life = 10.0 + rng() * 5.0;
        let scale = 0.5 + rng() * 0.5;
        let rotation = rng() * std::f64::consts::PI * 2.0;
        let rotation_speed = (rng() - 0.5) * 2.0;
        self.particles.push(WindParticle {
            id,
            x: start_x - 10.0,
            y: start_y - 10.0,
            z: start_z,
            vx: 1.0,
            vy: 0.5,
            vz: 0.0,
            life,
            max_life: 15.0,
            kind,
            scale,
            rotation,
            rotation_speed,
        });
    }
}

/// One second of looping ambient wind (`WindSystem.startWindAudio` fill): one-pole low-passed noise.
pub fn render_ambient_wind(data: &mut [f32], rng: &mut dyn FnMut() -> f64) {
    let mut low = 0.0_f64;
    for out in data.iter_mut() {
        let white = rng() * 2.0 - 1.0;
        low += 0.02 * (white - low);
        *out = (low * 8.0).clamp(-1.0, 1.0) as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counter() -> impl FnMut() -> f64 {
        let mut s = 0.123_f64;
        move || {
            s = (s * 9301.0 + 0.49297).fract();
            s
        }
    }

    #[test]
    fn disable_freezes_sway_until_enable() {
        let mut w = WindSystem::new();
        let mut r = counter();
        w.enable();
        w.update(2.0, &mut r);
        let moving = w.get_wind_at(1.0, 2.0);
        let count = w.get_particles().len();
        w.disable();
        w.update(10.0, &mut r);
        assert_eq!(w.get_wind_at(1.0, 2.0), moving);
        assert_eq!(w.get_particles().len(), count);
        w.enable();
        w.update(2.0, &mut r);
        assert_ne!(w.get_wind_at(1.0, 2.0), moving);
    }

    #[test]
    fn stop_twice_is_harmless() {
        let mut w = WindSystem::new();
        w.enable();
        w.stop();
        w.stop();
        w.disable();
        assert!(!w.active);
    }

    #[test]
    fn wind_is_bounded() {
        let w = WindSystem::new();
        for i in 0..50 {
            let v = w.get_wind_at(i as f64, (i * 3) as f64);
            assert!((0.0..=1.0).contains(&v.strength));
        }
    }

    #[test]
    fn particles_capped() {
        let mut w = WindSystem::new();
        let mut always = || 0.0;
        for _ in 0..200 {
            w.update(0.1, &mut always);
        }
        assert!(w.particles.len() <= MAX_PARTICLES);
    }
}
