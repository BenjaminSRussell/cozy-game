//! Port of the logic of `src/rendering/ParticleSystem.ts` (WebGL2 seasonal particle system): seasonal
//! config table, `update(dt, season, wind, playerPos)` buffer math and `spawnParticle` RNG usage.
//! GL program/VAO/buffer upload and `render` stay in TypeScript; the CPU-side `positions`, `velocities`,
//! `properties` typed arrays are `Vec<f32>` (every store rounds to f32 exactly like `Float32Array`),
//! and the interleaved upload array is available from [`ParticleSystem::buffer_data`].
//!
//! Constructor: `ParticleSystem::default()` / `ParticleSystem::new()` == TS `new ParticleSystem(gl)` (cap 500).
//!
//! `call(func, args, rng)`: `args` is a JSON array of positional TS arguments. Accepted `func`:
//! setSeason(season), update(dt, season, wind{direction:[x,z],strength}, playerPos[3]) (returns the
//! interleaved upload buffer, 7 f32/particle, as numbers), getBaseColor(season), getBufferData,
//! getActiveParticles, snapshot.
use crate::rng::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticleConfig {
    pub max_particles: f64,
    pub texture_id: String,
    pub size_range: [f64; 2],
    pub speed_range: [f64; 2],
    pub lifetime_range: [f64; 2],
    pub color: [f64; 4],
    pub wind_influence: f64,
    pub gravity: f64,
    pub turbulence: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wind {
    pub direction: [f64; 2],
    pub strength: f64,
}

/// Seasonal configs, keyed like the TS record (`spring`, `summer`, `autumn`, `winter`); unknown -> `summer`.
pub fn season_configs() -> Vec<(&'static str, ParticleConfig)> {
    let c = |max: f64, tex: &str, size, speed, life, color, wind, gravity, turb| ParticleConfig {
        max_particles: max,
        texture_id: tex.into(),
        size_range: size,
        speed_range: speed,
        lifetime_range: life,
        color,
        wind_influence: wind,
        gravity,
        turbulence: turb,
    };
    vec![
        (
            "spring",
            c(
                150.0,
                "petal",
                [0.1, 0.25],
                [0.5, 1.5],
                [5.0, 10.0],
                [1.0, 0.75, 0.8, 1.0],
                0.8,
                0.2,
                0.5,
            ),
        ),
        (
            "summer",
            c(
                40.0,
                "glow",
                [0.1, 0.3],
                [0.2, 0.8],
                [2.0, 5.0],
                [0.9, 1.0, 0.4, 0.8],
                0.1,
                -0.1,
                1.0,
            ),
        ),
        (
            "autumn",
            c(
                100.0,
                "leaf",
                [0.2, 0.4],
                [2.0, 4.0],
                [4.0, 8.0],
                [0.9, 0.5, 0.1, 1.0],
                1.0,
                0.8,
                2.0,
            ),
        ),
        (
            "winter",
            c(
                400.0,
                "snowflake",
                [0.05, 0.1],
                [1.0, 3.0],
                [5.0, 10.0],
                [1.0, 1.0, 1.0, 0.8],
                0.5,
                1.0,
                0.3,
            ),
        ),
    ]
}

#[derive(Debug, Clone)]
pub struct ParticleSystem {
    configs: Vec<(&'static str, ParticleConfig)>,
    /// xyz per particle
    pub positions: Vec<f32>,
    /// xyz + remaining lifetime per particle
    pub velocities: Vec<f32>,
    /// size, rotation, opacity, type per particle
    pub properties: Vec<f32>,
    pub active_particles: usize,
    pub max_particles: usize,
}

impl Default for ParticleSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl ParticleSystem {
    pub fn new() -> Self {
        let max = 500;
        ParticleSystem {
            configs: season_configs(),
            positions: vec![0.0; max * 3],
            velocities: vec![0.0; max * 4],
            properties: vec![0.0; max * 4],
            active_particles: 0,
            max_particles: max,
        }
    }

    /// `this.configs[season] || this.configs['summer']`
    pub fn config_for(&self, season: &str) -> &ParticleConfig {
        let find = |s: &str| self.configs.iter().find(|(k, _)| *k == s).map(|(_, c)| c);
        find(season).or_else(|| find("summer")).unwrap()
    }

    /// TS `setSeason` has no observable effect.
    pub fn set_season(&mut self, _season: &str) {}

    pub fn update(&mut self, dt: f64, season: &str, wind: &Wind, player: [f64; 3], rng: &mut Rng) {
        let config = self.config_for(season).clone();
        let target = config.max_particles;
        if (self.active_particles as f64) < target {
            let spawn = (10.0_f64).min(target - self.active_particles as f64);
            let mut i = 0.0;
            while i < spawn {
                self.spawn_particle(&config, player, rng);
                i += 1.0;
            }
        }
        let add = |a: &mut f32, d: f64| *a = (f64::from(*a) + d) as f32;
        let mut active = 0usize;
        for i in 0..self.active_particles {
            let w = i * 4 + 3;
            self.velocities[w] = (f64::from(self.velocities[w]) - dt) as f32;
            if self.velocities[w] > 0.0 {
                for k in 0..3 {
                    let vel = f64::from(self.velocities[i * 4 + k]);
                    add(&mut self.positions[i * 3 + k], vel * dt);
                }
                add(
                    &mut self.positions[i * 3],
                    wind.direction[0] * wind.strength * config.wind_influence * dt,
                );
                add(
                    &mut self.positions[i * 3 + 2],
                    wind.direction[1] * wind.strength * config.wind_influence * dt,
                );
                add(&mut self.positions[i * 3 + 1], -(config.gravity * dt));
                if self.positions[i * 3 + 1] < 0.0 {
                    self.velocities[w] = -1.0;
                }
                if self.velocities[w] > 0.0 {
                    if i != active {
                        for k in 0..3 {
                            self.positions[active * 3 + k] = self.positions[i * 3 + k];
                        }
                        for k in 0..4 {
                            self.velocities[active * 4 + k] = self.velocities[i * 4 + k];
                            self.properties[active * 4 + k] = self.properties[i * 4 + k];
                        }
                    }
                    active += 1;
                }
            }
        }
        self.active_particles = active;
    }

    fn spawn_particle(&mut self, config: &ParticleConfig, origin: [f64; 3], rng: &mut Rng) {
        let idx = self.active_particles;
        if idx >= self.max_particles {
            return;
        }
        let range = 20.0;
        let x = origin[0] + (rng.next_f64() - 0.5) * range;
        let z = origin[2] + (rng.next_f64() - 0.5) * range;
        let y = origin[1] + 5.0 + rng.next_f64() * 5.0;
        self.positions[idx * 3] = x as f32;
        self.positions[idx * 3 + 1] = y as f32;
        self.positions[idx * 3 + 2] = z as f32;

        let (s0, s1) = (config.speed_range[0], config.speed_range[1]);
        let (l0, l1) = (config.lifetime_range[0], config.lifetime_range[1]);
        self.velocities[idx * 4] = ((rng.next_f64() - 0.5) * config.turbulence) as f32;
        self.velocities[idx * 4 + 1] = (-(s0 + rng.next_f64() * (s1 - s0))) as f32;
        self.velocities[idx * 4 + 2] = ((rng.next_f64() - 0.5) * config.turbulence) as f32;
        self.velocities[idx * 4 + 3] = (l0 + rng.next_f64() * (l1 - l0)) as f32;

        let (z0, z1) = (config.size_range[0], config.size_range[1]);
        self.properties[idx * 4] = (z0 + rng.next_f64() * (z1 - z0)) as f32;
        self.properties[idx * 4 + 1] = (rng.next_f64() * std::f64::consts::PI * 2.0) as f32;
        self.properties[idx * 4 + 2] = 1.0;
        self.active_particles += 1;
    }

    /// The interleaved array TS uploads with `bufferSubData` at the end of `update`
    /// (pos xyz, size, rotation, opacity, 0 placeholder).
    pub fn buffer_data(&self) -> Vec<f32> {
        let mut out = vec![0.0_f32; self.active_particles * 7];
        for i in 0..self.active_particles {
            out[i * 7..i * 7 + 3].copy_from_slice(&self.positions[i * 3..i * 3 + 3]);
            out[i * 7 + 3..i * 7 + 6].copy_from_slice(&self.properties[i * 4..i * 4 + 3]);
        }
        out
    }

    /// `uBaseColor` uniform used by TS `render`.
    pub fn base_color(&self, season: &str) -> [f64; 4] {
        self.config_for(season).color
    }

    pub fn snapshot(&self) -> Value {
        let w = |v: &[f32]| v.iter().map(|x| f64::from(*x)).collect::<Vec<f64>>();
        json!({
            "activeParticles": self.active_particles,
            "positions": w(&self.positions),
            "velocities": w(&self.velocities),
            "properties": w(&self.properties),
        })
    }

    pub fn call(&mut self, func: &str, args: &Value, rng: &mut Rng) -> Result<Value, String> {
        let buf = |s: &Self| {
            json!(
                s.buffer_data()
                    .iter()
                    .map(|x| f64::from(*x))
                    .collect::<Vec<_>>()
            )
        };
        let season = || args.get(0).and_then(Value::as_str).unwrap_or("");
        match func {
            "setSeason" => {
                self.set_season(season());
                Ok(Value::Null)
            }
            "update" => {
                let dt = args
                    .get(0)
                    .and_then(Value::as_f64)
                    .ok_or("update: dt must be a number")?;
                let season = args.get(1).and_then(Value::as_str).unwrap_or("");
                let wind: Wind = serde_json::from_value(args.get(2).cloned().unwrap_or_default())
                    .map_err(|e| format!("update: wind: {e}"))?;
                let p: [f64; 3] = serde_json::from_value(args.get(3).cloned().unwrap_or_default())
                    .map_err(|e| format!("update: playerPos: {e}"))?;
                self.update(dt, season, &wind, p, rng);
                Ok(buf(self))
            }
            "getBaseColor" => Ok(json!(self.base_color(season()))),
            "getBufferData" => Ok(buf(self)),
            "getActiveParticles" => Ok(json!(self.active_particles)),
            "snapshot" => Ok(self.snapshot()),
            _ => Err(format!("ParticleSystem: unknown func {func}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wind() -> Wind {
        Wind {
            direction: [1.0, 0.0],
            strength: 2.0,
        }
    }

    #[test]
    fn spawns_ten_per_update_up_to_config_cap() {
        let mut p = ParticleSystem::new();
        let mut r = Rng::new(1);
        p.update(0.0, "summer", &wind(), [0.0, 0.0, 0.0], &mut r);
        assert_eq!(p.active_particles, 10);
        for _ in 0..10 {
            p.update(0.0, "summer", &wind(), [0.0, 0.0, 0.0], &mut r);
        }
        assert_eq!(p.active_particles, 40);
        assert_eq!(p.buffer_data().len(), 40 * 7);
    }

    #[test]
    fn unknown_season_falls_back_to_summer() {
        let p = ParticleSystem::new();
        assert_eq!(p.config_for("monsoon").texture_id, "glow");
        assert_eq!(p.base_color("winter"), [1.0, 1.0, 1.0, 0.8]);
    }

    #[test]
    fn floor_kills_and_compacts() {
        let mut p = ParticleSystem::new();
        let mut r = Rng::new(5);
        // origin y = -100: all spawn below 0 and die on the first move
        p.update(0.1, "winter", &wind(), [0.0, -100.0, 0.0], &mut r);
        assert_eq!(p.active_particles, 0);
    }

    #[test]
    fn call_update_returns_buffer() {
        let mut p = ParticleSystem::new();
        let mut r = Rng::new(5);
        let out = p
            .call(
                "update",
                &json!([0.016, "spring", {"direction": [0.5, 0.5], "strength": 1}, [0, 0, 0]]),
                &mut r,
            )
            .unwrap();
        assert_eq!(out.as_array().unwrap().len(), 70);
        assert!(p.call("nope", &json!([]), &mut r).is_err());
    }
}
