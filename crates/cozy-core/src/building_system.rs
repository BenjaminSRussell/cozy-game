//! Port of `src/engine/BuildingSystem.ts` (InteractiveBuildingSystem): animation state, building state machine,
//! particle-effect gating. `Math.random` -> explicit rng; `Date.now` -> explicit `now_ms`.
//! Quirk kept from the original: templates are stored under `"barn"`, `"house"`, ... but `create_building`
//! looks up `"{type}_template"`, so it always fails; `get_all_buildings` filters out the (template-id) entries.
use serde::{Deserialize, Serialize};

type Rand<'a> = &'a mut dyn FnMut() -> f64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Keyframe {
    pub time: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildingAnimation {
    pub name: String,
    pub duration: f64,
    #[serde(rename = "loop")]
    pub looping: bool,
    pub keyframes: Vec<Keyframe>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildingState {
    pub health: f64,
    pub level: f64,
    pub is_occupied: bool,
    pub lights_on: bool,
    pub door_open: bool,
    pub smoke_active: bool,
    pub weather_effects: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PixelSize {
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParticleEffect {
    #[serde(rename = "type")]
    pub kind: String,
    pub position: Pt,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InteractiveBuilding {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub position: Pt,
    pub dimensions: Pt,
    pub size: PixelSize,
    pub state: BuildingState,
    /// Insertion-ordered `Map<string, BuildingAnimation>`; the key equals the animation's `name`.
    pub animations: Vec<BuildingAnimation>,
    pub particle_effects: Vec<ParticleEffect>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimationState {
    pub transform: String,
    /// `null` when the keyframe progress is NaN (never for the shipped templates).
    pub opacity: f64,
    pub filter: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildingParticle {
    #[serde(rename = "type")]
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub building_type: String,
}

fn kf(time: f64, transform: Option<&str>, opacity: Option<f64>, filter: Option<&str>) -> Keyframe {
    Keyframe {
        time,
        transform: transform.map(Into::into),
        opacity,
        filter: filter.map(Into::into),
    }
}
fn tf(time: f64, t: &str) -> Keyframe {
    kf(time, Some(t), None, None)
}
fn op(time: f64, o: f64) -> Keyframe {
    kf(time, None, Some(o), None)
}
fn both(time: f64, t: &str, o: f64) -> Keyframe {
    kf(time, Some(t), Some(o), None)
}
fn anim(name: &str, duration: f64, looping: bool, keyframes: Vec<Keyframe>) -> BuildingAnimation {
    BuildingAnimation {
        name: name.into(),
        duration,
        looping,
        keyframes,
    }
}
fn fx(kind: &str, x: f64, y: f64, active: bool) -> ParticleEffect {
    ParticleEffect {
        kind: kind.into(),
        position: Pt { x, y },
        active,
    }
}
fn state(occupied: bool, lights: bool, door: bool, smoke: bool) -> BuildingState {
    BuildingState {
        health: 100.0,
        level: 1.0,
        is_occupied: occupied,
        lights_on: lights,
        door_open: door,
        smoke_active: smoke,
        weather_effects: true,
    }
}

fn templates() -> Vec<(String, InteractiveBuilding)> {
    let barn = InteractiveBuilding {
        id: "barn_template".into(),
        kind: "barn".into(),
        position: Pt { x: 0.0, y: 0.0 },
        dimensions: Pt { x: 2.0, y: 3.0 },
        size: PixelSize {
            width: 128.0,
            height: 192.0,
        },
        state: state(true, false, false, false),
        animations: vec![
            anim(
                "door_open",
                1000.0,
                false,
                vec![
                    tf(0.0, "rotateY(0deg)"),
                    tf(0.5, "rotateY(45deg)"),
                    tf(1.0, "rotateY(90deg)"),
                ],
            ),
            anim(
                "door_close",
                1000.0,
                false,
                vec![
                    tf(0.0, "rotateY(90deg)"),
                    tf(0.5, "rotateY(45deg)"),
                    tf(1.0, "rotateY(0deg)"),
                ],
            ),
            anim("lights_on", 500.0, false, vec![op(0.0, 0.0), op(1.0, 1.0)]),
            anim(
                "smoke_rise",
                3000.0,
                true,
                vec![
                    both(0.0, "translateY(0px) scale(1)", 0.8),
                    both(0.5, "translateY(-20px) scale(1.5)", 0.6),
                    both(1.0, "translateY(-40px) scale(2)", 0.0),
                ],
            ),
        ],
        particle_effects: vec![
            fx("smoke", 64.0, 32.0, false),
            fx("window_light", 32.0, 48.0, false),
            fx("door_light", 64.0, 96.0, false),
        ],
    };
    let house = InteractiveBuilding {
        id: "house_template".into(),
        kind: "house".into(),
        position: Pt { x: 0.0, y: 0.0 },
        dimensions: Pt { x: 2.0, y: 2.0 },
        size: PixelSize {
            width: 128.0,
            height: 128.0,
        },
        state: state(true, true, false, true),
        animations: vec![
            anim(
                "door_open",
                800.0,
                false,
                vec![tf(0.0, "rotateY(0deg)"), tf(1.0, "rotateY(85deg)")],
            ),
            anim(
                "window_glow",
                2000.0,
                true,
                vec![op(0.0, 0.6), op(0.5, 1.0), op(1.0, 0.6)],
            ),
            anim(
                "chimney_smoke",
                4000.0,
                true,
                vec![
                    both(0.0, "translateY(0px) scale(0.5)", 0.0),
                    both(0.25, "translateY(-10px) scale(1)", 0.7),
                    both(0.75, "translateY(-30px) scale(2)", 0.3),
                    both(1.0, "translateY(-50px) scale(3)", 0.0),
                ],
            ),
        ],
        particle_effects: vec![
            fx("chimney_smoke", 48.0, 24.0, true),
            fx("window_warm_light", 24.0, 48.0, true),
            fx("window_warm_light", 72.0, 48.0, true),
        ],
    };
    let greenhouse = InteractiveBuilding {
        id: "greenhouse_template".into(),
        kind: "greenhouse".into(),
        position: Pt { x: 0.0, y: 0.0 },
        dimensions: Pt { x: 2.0, y: 2.0 },
        size: PixelSize {
            width: 128.0,
            height: 128.0,
        },
        state: state(false, false, true, false),
        animations: vec![
            anim(
                "glass_shimmer",
                3000.0,
                true,
                vec![
                    op(0.0, 0.9),
                    kf(0.5, None, Some(1.0), Some("brightness(1.2)")),
                    op(1.0, 0.9),
                ],
            ),
            anim(
                "plant_grow",
                5000.0,
                false,
                vec![tf(0.0, "scale(0.8)"), tf(1.0, "scale(1.2)")],
            ),
            anim(
                "ventilation",
                2000.0,
                true,
                vec![
                    tf(0.0, "translateY(0px)"),
                    tf(0.5, "translateY(-2px)"),
                    tf(1.0, "translateY(0px)"),
                ],
            ),
        ],
        particle_effects: vec![
            fx("water_droplets", 56.0, 40.0, false),
            fx("plant_sparkle", 28.0, 60.0, false),
            fx("plant_sparkle", 84.0, 60.0, false),
        ],
    };
    let windmill = InteractiveBuilding {
        id: "windmill_template".into(),
        kind: "windmill".into(),
        position: Pt { x: 0.0, y: 0.0 },
        dimensions: Pt { x: 1.0, y: 1.0 },
        size: PixelSize {
            width: 64.0,
            height: 128.0,
        },
        state: state(false, false, false, false),
        animations: vec![
            anim(
                "blades_rotate",
                4000.0,
                true,
                vec![tf(0.0, "rotate(0deg)"), tf(1.0, "rotate(360deg)")],
            ),
            anim(
                "wind_response",
                1000.0,
                true,
                vec![
                    tf(0.0, "rotate(0deg) translateY(0px)"),
                    tf(0.25, "rotate(90deg) translateY(-1px)"),
                    tf(0.5, "rotate(180deg) translateY(0px)"),
                    tf(0.75, "rotate(270deg) translateY(1px)"),
                    tf(1.0, "rotate(360deg) translateY(0px)"),
                ],
            ),
            anim(
                "sail_adjust",
                2000.0,
                false,
                vec![
                    tf(0.0, "scaleX(1)"),
                    tf(0.5, "scaleX(0.8)"),
                    tf(1.0, "scaleX(1)"),
                ],
            ),
        ],
        particle_effects: vec![
            fx("wind_trail", 48.0, 24.0, true),
            fx("grain_dust", 48.0, 120.0, false),
        ],
    };
    vec![
        ("barn".into(), barn),
        ("house".into(), house),
        ("greenhouse".into(), greenhouse),
        ("windmill".into(), windmill),
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractiveBuildingSystem {
    /// Insertion-ordered `Map<string, InteractiveBuilding>`.
    pub buildings: Vec<(String, InteractiveBuilding)>,
    pub animation_frame: f64,
    pub time: f64,
}

impl Default for InteractiveBuildingSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl InteractiveBuildingSystem {
    pub fn new() -> Self {
        Self {
            buildings: templates(),
            animation_frame: 0.0,
            time: 0.0,
        }
    }

    fn find(&self, id: &str) -> Option<&InteractiveBuilding> {
        self.buildings.iter().find(|(k, _)| k == id).map(|(_, b)| b)
    }

    fn find_mut(&mut self, id: &str) -> Option<&mut InteractiveBuilding> {
        self.buildings
            .iter_mut()
            .find(|(k, _)| k == id)
            .map(|(_, b)| b)
    }

    pub fn create_building(
        &mut self,
        kind: &str,
        position: Pt,
        now_ms: f64,
        rng: Rand,
    ) -> Result<InteractiveBuilding, String> {
        let template = self
            .find(&format!("{kind}_template"))
            .cloned()
            .ok_or_else(|| format!("Building type {kind} not found"))?;
        let id = format!(
            "{kind}_{}_{}",
            crate::js_fmt::num(now_ms),
            crate::js_fmt::num(rng())
        );
        let nb = InteractiveBuilding {
            id: id.clone(),
            position,
            ..template
        };
        // Map.set: replace in place if the key exists, else append.
        if let Some(slot) = self.buildings.iter_mut().find(|(k, _)| *k == id) {
            slot.1 = nb.clone();
        } else {
            self.buildings.push((id, nb.clone()));
        }
        Ok(nb)
    }

    pub fn update(&mut self, delta_time: f64, wind_speed: f64, time_of_day: f64, rng: Rand) {
        self.time += delta_time;
        self.animation_frame += 1.0;
        for (_, b) in &mut self.buildings {
            update_building_states(b, time_of_day, wind_speed);
            update_particle_effects(b, rng);
            // processAnimations only marks animations active (no state change in the original).
        }
    }

    pub fn get_animation_state(
        &self,
        building_id: &str,
        animation_name: &str,
    ) -> Option<AnimationState> {
        let b = self.find(building_id)?;
        let a = b.animations.iter().find(|a| a.name == animation_name)?;
        let progress = (self.time % a.duration) / a.duration;
        let mut cur = &a.keyframes[0];
        let mut next = &a.keyframes[0];
        for i in 0..a.keyframes.len() - 1 {
            if progress >= a.keyframes[i].time && progress <= a.keyframes[i + 1].time {
                cur = &a.keyframes[i];
                next = &a.keyframes[i + 1];
                break;
            }
        }
        let kp = (progress - cur.time) / (next.time - cur.time);
        let from = cur.transform.as_deref().unwrap_or("");
        let to = next.transform.as_deref().unwrap_or("");
        let opacity = match (cur.opacity, next.opacity) {
            (Some(c), Some(n)) if c != 0.0 && n != 0.0 => c + (n - c) * kp,
            _ => 1.0,
        };
        let filter = cur
            .filter
            .as_deref()
            .filter(|s| !s.is_empty())
            .or(next.filter.as_deref().filter(|s| !s.is_empty()))
            .unwrap_or("none");
        Some(AnimationState {
            transform: if kp < 0.5 { from } else { to }.to_string(),
            opacity,
            filter: filter.to_string(),
        })
    }

    pub fn get_particle_effects(&self, building_id: &str) -> Vec<BuildingParticle> {
        let Some(b) = self.find(building_id) else {
            return Vec::new();
        };
        b.particle_effects
            .iter()
            .filter(|e| e.active)
            .map(|e| BuildingParticle {
                kind: e.kind.clone(),
                x: b.position.x + e.position.x,
                y: b.position.y + e.position.y,
                building_type: b.kind.clone(),
            })
            .collect()
    }

    pub fn open_door(&mut self, id: &str) {
        if let Some(b) = self.find_mut(id) {
            b.state.door_open = true;
        }
    }

    pub fn close_door(&mut self, id: &str) {
        if let Some(b) = self.find_mut(id) {
            b.state.door_open = false;
        }
    }

    pub fn toggle_lights(&mut self, id: &str) {
        if let Some(b) = self.find_mut(id) {
            b.state.lights_on = !b.state.lights_on;
        }
    }

    pub fn upgrade_building(&mut self, id: &str) {
        if let Some(b) = self.find_mut(id)
            && b.state.level < 3.0
        {
            b.state.level += 1.0;
        }
    }

    pub fn get_building(&self, id: &str) -> Option<&InteractiveBuilding> {
        self.find(id)
    }

    pub fn get_all_buildings(&self) -> Vec<&InteractiveBuilding> {
        self.buildings
            .iter()
            .map(|(_, b)| b)
            .filter(|b| !b.id.contains("_template"))
            .collect()
    }
}

fn update_building_states(b: &mut InteractiveBuilding, time_of_day: f64, wind_speed: f64) {
    let is_night = time_of_day < 6.0 || time_of_day > 20.0;
    if b.kind == "house" || b.kind == "barn" {
        b.state.lights_on = is_night;
    }
    if b.kind == "windmill"
        && let Some(a) = b.animations.iter_mut().find(|a| a.name == "blades_rotate")
    {
        a.duration = (4000.0 - wind_speed * 100.0).max(1000.0);
    }
    if b.state.weather_effects && wind_speed > 8.0 {
        b.state.door_open = false;
    }
}

fn update_particle_effects(b: &mut InteractiveBuilding, rng: Rand) {
    let kind = b.kind.clone();
    let (smoke, lights) = (b.state.smoke_active, b.state.lights_on);
    for e in &mut b.particle_effects {
        match e.kind.as_str() {
            "chimney_smoke" => e.active = smoke && kind == "house",
            "window_light" | "window_warm_light" | "door_light" => e.active = lights,
            "water_droplets" => e.active = kind == "greenhouse" && rng() < 0.01,
            "plant_sparkle" => e.active = kind == "greenhouse" && rng() < 0.02,
            "wind_trail" => e.active = kind == "windmill",
            "grain_dust" => e.active = kind == "windmill" && rng() < 0.005,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_building_fails_like_the_original() {
        let mut s = InteractiveBuildingSystem::new();
        let e = s
            .create_building("barn", Pt { x: 1.0, y: 2.0 }, 0.0, &mut || 0.5)
            .unwrap_err();
        assert_eq!(e, "Building type barn not found");
        assert!(s.get_all_buildings().is_empty());
        assert!(s.get_building("barn").is_some());
    }

    #[test]
    fn lights_follow_night_and_storm_closes_doors() {
        let mut s = InteractiveBuildingSystem::new();
        let mut r = || 0.5;
        s.update(16.0, 0.0, 22.0, &mut r);
        assert!(s.get_building("barn").unwrap().state.lights_on);
        s.open_door("greenhouse");
        s.update(16.0, 9.0, 12.0, &mut r);
        assert!(!s.get_building("barn").unwrap().state.lights_on);
        assert!(!s.get_building("greenhouse").unwrap().state.door_open);
        let w = s.get_building("windmill").unwrap();
        let d = w
            .animations
            .iter()
            .find(|a| a.name == "blades_rotate")
            .unwrap()
            .duration;
        assert_eq!(d, 3100.0);
        s.update(16.0, 100.0, 12.0, &mut r);
        let d = s.get_building("windmill").unwrap().animations[0].duration;
        assert_eq!(d, 1000.0);
    }

    #[test]
    fn short_circuit_random_only_for_greenhouse_and_windmill() {
        let mut s = InteractiveBuildingSystem::new();
        let mut calls = 0;
        s.update(16.0, 0.0, 12.0, &mut || {
            calls += 1;
            0.9
        });
        // greenhouse: water_droplets + 2 plant_sparkle; windmill: grain_dust
        assert_eq!(calls, 4);
    }

    #[test]
    fn upgrade_caps_at_three_and_toggle() {
        let mut s = InteractiveBuildingSystem::new();
        for _ in 0..5 {
            s.upgrade_building("house");
        }
        assert_eq!(s.get_building("house").unwrap().state.level, 3.0);
        s.toggle_lights("barn");
        assert!(s.get_building("barn").unwrap().state.lights_on);
        s.upgrade_building("nope");
    }

    #[test]
    fn animation_state_and_particles() {
        let mut s = InteractiveBuildingSystem::new();
        s.time = 100.0;
        let st = s.get_animation_state("barn", "door_open").unwrap();
        assert_eq!(st.transform, "rotateY(0deg)");
        assert_eq!(st.opacity, 1.0);
        assert_eq!(st.filter, "none");
        s.time = 750.0;
        assert_eq!(
            s.get_animation_state("barn", "door_open")
                .unwrap()
                .transform,
            "rotateY(90deg)"
        );
        assert!(s.get_animation_state("barn", "nope").is_none());
        assert!(s.get_animation_state("zzz", "door_open").is_none());
        let p = s.get_particle_effects("house");
        assert_eq!(p.len(), 3);
        assert_eq!((p[0].x, p[0].y), (48.0, 24.0));
        assert!(s.get_particle_effects("zzz").is_empty());
    }
}
