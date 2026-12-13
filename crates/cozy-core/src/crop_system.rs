//! Port of `src/engine/CropSystem.ts` (AdvancedCropSystem): personalities, growth-stage table, animation math,
//! particle spawning (explicit rng), seasonal modifiers. Stateless: the tables are constants.
use serde::{Deserialize, Serialize};

type Rand<'a> = &'a mut dyn FnMut() -> f64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CropPersonality {
    #[serde(rename = "type")]
    pub kind: String,
    pub sway_amount: f64,
    pub bounce_height: f64,
    pub glow_intensity: f64,
    pub animation_speed: f64,
    pub special_effects: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageAnimations {
    pub idle: String,
    pub growing: String,
    pub watered: String,
    pub harvestable: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CropGrowthStage {
    pub name: String,
    pub days: f64,
    pub size: f64,
    pub color: String,
    pub animations: StageAnimations,
    pub particles: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CropAnimation {
    pub x: f64,
    pub y: f64,
    pub rotation: f64,
    pub scale: f64,
    pub alpha: f64,
    #[serde(rename = "glowIntensity")]
    pub glow_intensity: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CropParticle {
    #[serde(rename = "type")]
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub life: f64,
    pub color: String,
}

fn st(
    name: &str,
    days: f64,
    size: f64,
    color: &str,
    a: [&str; 4],
    particles: &[&str],
) -> CropGrowthStage {
    CropGrowthStage {
        name: name.into(),
        days,
        size,
        color: color.into(),
        animations: StageAnimations {
            idle: a[0].into(),
            growing: a[1].into(),
            watered: a[2].into(),
            harvestable: a[3].into(),
        },
        particles: particles.iter().map(|s| (*s).to_string()).collect(),
    }
}

fn pers(
    kind: &str,
    sway: f64,
    bounce: f64,
    glow: f64,
    speed: f64,
    fx: [&str; 2],
) -> CropPersonality {
    CropPersonality {
        kind: kind.into(),
        sway_amount: sway,
        bounce_height: bounce,
        glow_intensity: glow,
        animation_speed: speed,
        special_effects: fx.iter().map(|s| (*s).to_string()).collect(),
    }
}

fn wheat_personality() -> CropPersonality {
    pers(
        "calm",
        0.3,
        2.0,
        0.2,
        0.02,
        ["gentle_sway", "wind_response"],
    )
}

/// Unknown crop types fall back to wheat.
pub fn get_crop_personality(crop_type: &str) -> CropPersonality {
    match crop_type {
        "wheat" => wheat_personality(),
        "carrot" => pers(
            "shy",
            0.1,
            1.0,
            0.4,
            0.015,
            ["peek_animation", "growth_spurt"],
        ),
        "tomato" => pers(
            "proud",
            0.2,
            3.0,
            0.6,
            0.025,
            ["ripe_glow", "weight_bounce"],
        ),
        "corn" => pers(
            "energetic",
            0.2,
            4.0,
            0.3,
            0.025,
            ["dramatic_sway", "height_growth"],
        ),
        _ => wheat_personality(),
    }
}

fn stage_table(crop: &str) -> Option<Vec<CropGrowthStage>> {
    Some(match crop {
        "wheat" => vec![
            st(
                "seed",
                0.3,
                0.2,
                "#D2691E",
                ["gentle_bob", "sprout_tremble", "seed_glow", "seed_wiggle"],
                &["dust_puff"],
            ),
            st(
                "sprouting",
                1.0,
                0.4,
                "#90EE90",
                [
                    "sprout_sway",
                    "growth_spurt",
                    "water_droplets",
                    "leaf_tremble",
                ],
                &["water_splash"],
            ),
            st(
                "growing",
                2.0,
                0.6,
                "#7CB342",
                ["gentle_sway", "stem_extend", "leaf_shine", "kernel_form"],
                &["leaf_fall"],
            ),
            st(
                "mature",
                3.0,
                0.8,
                "#DAA520",
                ["wheat_wave", "head_form", "golden_glow", "ready_bounce"],
                &["pollen", "golden_sparkle"],
            ),
            st(
                "harvestable",
                4.0,
                1.0,
                "#FFD700",
                [
                    "harvest_sway",
                    "final_ripening",
                    "harvest_glow",
                    "harvest_pulse",
                ],
                &["harvest_sparkle", "magic_glow"],
            ),
        ],
        "carrot" => vec![
            st(
                "seed",
                0.25,
                0.2,
                "#8B4513",
                ["seed_bob", "underground_pulse", "seed_glow", "seed_wiggle"],
                &["soil_shift"],
            ),
            st(
                "sprouting",
                1.0,
                0.3,
                "#32CD32",
                ["leaf_peek", "sprout_emerge", "leaf_shine", "top_grow"],
                &["dirt_puff"],
            ),
            st(
                "growing",
                1.5,
                0.5,
                "#FF8C00",
                ["carrot_swirl", "root_expand", "orange_glow", "size_pulse"],
                &["root_sparkle"],
            ),
            st(
                "mature",
                2.0,
                0.7,
                "#FF7F50",
                [
                    "proud_stand",
                    "final_swelling",
                    "vibrant_glow",
                    "harvest_ready",
                ],
                &["carrot_shine"],
            ),
            st(
                "harvestable",
                2.0,
                0.9,
                "#FF6347",
                [
                    "harvest_bounce",
                    "peak_ripeness",
                    "ripe_glow",
                    "harvest_pulse",
                ],
                &["harvest_sparkle", "vitamin_glow"],
            ),
        ],
        "tomato" => vec![
            st(
                "seed",
                0.0,
                0.2,
                "#654321",
                ["seed_roll", "seed_pulse", "seed_glow", "seed_wiggle"],
                &["soil_particles"],
            ),
            st(
                "sprouting",
                1.0,
                0.3,
                "#90EE90",
                ["tomato_seedling", "stem_rise", "leaf_dance", "first_leaves"],
                &["green_sparkle"],
            ),
            st(
                "growing",
                2.0,
                0.5,
                "#32CD32",
                ["plant_sway", "branch_extend", "leaf_shimmer", "flower_bud"],
                &["leaf_petal"],
            ),
            st(
                "mature",
                3.0,
                0.7,
                "#FF6347",
                ["fruit_form", "tomato_swelling", "red_glow", "color_deepen"],
                &["red_sparkle"],
            ),
            st(
                "harvestable",
                4.0,
                0.9,
                "#DC143C",
                [
                    "proud_tomato",
                    "final_ripening",
                    "ripe_shine",
                    "harvest_pulse",
                ],
                &["tomato_glow", "juice_drops"],
            ),
        ],
        "corn" => vec![
            st(
                "seed",
                0.0,
                0.2,
                "#FFD700",
                ["corn_kernel", "seed_pulse", "golden_glow", "kernel_shine"],
                &["golden_dust"],
            ),
            st(
                "sprouting",
                2.0,
                0.4,
                "#7CFC00",
                [
                    "corn_seedling",
                    "rapid_growth",
                    "emerald_glow",
                    "height_boost",
                ],
                &["growth_energy"],
            ),
            st(
                "growing",
                3.0,
                0.6,
                "#228B22",
                ["corn_stand", "stalk_thicken", "green_glow", "tassel_form"],
                &["leaf_wind"],
            ),
            st(
                "mature",
                4.0,
                0.8,
                "#DAA520",
                ["corn_proud", "ear_form", "gold_glow", "silk_emerge"],
                &["corn_pollen"],
            ),
            st(
                "harvestable",
                5.0,
                1.0,
                "#FFD700",
                [
                    "harvest_ready",
                    "kernel_plump",
                    "harvest_glow",
                    "harvest_pulse",
                ],
                &["harvest_sparkle", "corn_magic"],
            ),
        ],
        _ => return None,
    })
}

/// Growth stage for a crop. Positive seed `days` is how long the crop stays a seed before sprouting;
/// later stages match on their absolute day thresholds. Unknown crops use wheat's seed stage.
pub fn get_growth_stage(crop_type: &str, days: f64) -> CropGrowthStage {
    let Some(stages) = stage_table(crop_type) else {
        return stage_table("wheat").unwrap().remove(0);
    };
    let seed_days = stages[0].days;
    if seed_days > 0.0 && days < seed_days {
        return stages[0].clone();
    }
    let earliest = if seed_days > 0.0 { 1 } else { 0 };
    for i in (earliest..stages.len()).rev() {
        if days >= stages[i].days {
            return stages[i].clone();
        }
    }
    if earliest == 1 && stages.len() > 1 {
        return stages[1].clone();
    }
    stages[0].clone()
}

pub fn calculate_animation(
    crop_type: &str,
    days: f64,
    health: f64,
    water_level: f64,
    time: f64,
) -> CropAnimation {
    let p = get_crop_personality(crop_type);
    let stage = get_growth_stage(crop_type, days);
    let sway_x = (time * p.animation_speed).sin() * p.sway_amount * stage.size;
    let sway_y = (time * p.animation_speed * 0.7).cos() * p.sway_amount * 0.3 * stage.size;
    let bounce = if health > 70.0 {
        (time * p.animation_speed * 2.0).sin() * p.bounce_height * (health / 100.0)
    } else {
        0.0
    };
    let rotation = (time * p.animation_speed * 0.5).sin() * p.sway_amount * 0.1;
    let health_scale = 0.8 + (health / 100.0) * 0.2;
    let water_scale = if water_level > 50.0 { 1.05 } else { 0.95 };
    let scale = stage.size * health_scale * water_scale;
    let alpha = (health / 100.0).max(0.4);
    let glow = if stage.name == "harvestable" {
        p.glow_intensity * (1.0 + (time * 0.1).sin() * 0.3)
    } else {
        p.glow_intensity * (water_level / 100.0)
    };
    CropAnimation {
        x: sway_x,
        y: sway_y + bounce,
        rotation,
        scale,
        alpha,
        glow_intensity: glow,
    }
}

/// `rng` call order per stage particle: gate, then x, y, vx, vy (only when the gate passes).
pub fn generate_crop_particles(
    crop_type: &str,
    days: f64,
    _health: f64,
    _water_level: f64,
    x: f64,
    y: f64,
    rng: Rand,
) -> Vec<CropParticle> {
    let stage = get_growth_stage(crop_type, days);
    let mut out = Vec::new();
    for kind in &stage.particles {
        if rng() < 0.1 {
            let (color, life) = match kind.as_str() {
                "pollen" => ("#FFFFE0", 120.0),
                "water_splash" => ("#87CEEB", 30.0),
                "harvest_sparkle" => ("#FFD700", 90.0),
                "growth_energy" => ("#00FF00", 45.0),
                _ => ("#FFFFFF", 60.0),
            };
            let px = x + (rng() - 0.5) * 20.0;
            let py = y + (rng() - 0.5) * 20.0;
            let vx = (rng() - 0.5) * 0.5;
            let vy = -rng() * 0.5 - 0.2;
            out.push(CropParticle {
                kind: kind.clone(),
                x: px,
                y: py,
                vx,
                vy,
                life,
                color: color.into(),
            });
        }
    }
    out
}

/// Note: the original keys autumn as `fall`, so `autumn` always yields 1.0. Preserved.
pub fn get_seasonal_growth_modifier(crop_type: &str, season: &str) -> f64 {
    let v = match (season, crop_type) {
        ("spring", "wheat") => 1.2,
        ("spring", "carrot") => 1.1,
        ("spring", "tomato") => 0.9,
        ("spring", "corn") => 0.8,
        ("summer", "wheat") => 0.9,
        ("summer", "carrot") => 1.0,
        ("summer", "tomato") => 1.3,
        ("summer", "corn") => 1.4,
        ("fall", "wheat") => 1.1,
        ("fall", "carrot") => 1.2,
        ("fall", "tomato") => 0.8,
        ("fall", "corn") => 1.0,
        ("winter", "wheat") => 0.5,
        ("winter", "carrot") => 0.6,
        ("winter", "tomato") => 0.3,
        ("winter", "corn") => 0.4,
        _ => 1.0,
    };
    if v == 0.0 { 1.0 } else { v }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheat_seed_then_sprout() {
        let s = get_growth_stage("wheat", 0.0);
        assert_eq!((s.name.as_str(), s.days), ("seed", 0.3));
        assert_eq!(get_growth_stage("wheat", 0.29).name, "seed");
        let s = get_growth_stage("wheat", 0.3);
        assert_eq!((s.name.as_str(), s.days), ("sprouting", 1.0));
    }

    #[test]
    fn carrot_sprouts_after_quarter_day() {
        let s = get_growth_stage("carrot", 0.0);
        assert_eq!((s.name.as_str(), s.days), ("seed", 0.25));
        assert_eq!(get_growth_stage("carrot", 0.24).name, "seed");
        let s = get_growth_stage("carrot", 0.25);
        assert_eq!((s.name.as_str(), s.days), ("sprouting", 1.0));
        assert_eq!(get_growth_stage("carrot", 1.5).days, 1.5);
        assert_eq!(get_growth_stage("carrot", 2.0).days, 2.0);
    }

    #[test]
    fn later_stages_and_zero_day_seeds_unchanged() {
        for d in [1.0, 2.0, 3.0, 4.0] {
            assert_eq!(get_growth_stage("wheat", d).days, d);
        }
        let s = get_growth_stage("tomato", 0.0);
        assert_eq!((s.name.as_str(), s.days), ("seed", 0.0));
        assert_eq!(get_growth_stage("tomato", 1.0).name, "sprouting");
        assert_eq!(get_growth_stage("corn", 0.0).days, 0.0);
        assert_eq!(get_growth_stage("corn", 1.0).name, "seed");
        assert_eq!(get_growth_stage("corn", 2.0).name, "sprouting");
        assert_eq!(get_growth_stage("unknown", 5.0).name, "seed");
    }

    #[test]
    fn personalities() {
        let w = get_crop_personality("wheat");
        assert_eq!(
            (
                w.kind.as_str(),
                w.sway_amount,
                w.bounce_height,
                w.animation_speed
            ),
            ("calm", 0.3, 2.0, 0.02)
        );
        assert_eq!(get_crop_personality("carrot").kind, "shy");
        assert_eq!(
            get_crop_personality("tomato").special_effects,
            vec!["ripe_glow", "weight_bounce"]
        );
        let c = get_crop_personality("corn");
        assert_eq!(
            (
                c.kind.as_str(),
                c.sway_amount,
                c.bounce_height,
                c.glow_intensity
            ),
            ("energetic", 0.2, 4.0, 0.3)
        );
        assert_eq!(get_crop_personality("nope"), w);
    }

    #[test]
    fn corn_sway_stays_within_half_tile() {
        let mut farthest: f64 = 0.0;
        for tick in 0..=10_000 {
            farthest = farthest.max(
                calculate_animation("corn", 5.0, 100.0, 100.0, f64::from(tick))
                    .x
                    .abs(),
            );
        }
        assert!(farthest < 0.5);
    }

    #[test]
    fn particles_and_seasons() {
        let mut always = || 0.0;
        let p = generate_crop_particles("wheat", 3.0, 100.0, 100.0, 10.0, 10.0, &mut always);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].kind, "pollen");
        assert_eq!(p[0].life, 120.0);
        let mut never = || 0.9;
        assert!(
            generate_crop_particles("wheat", 3.0, 100.0, 100.0, 0.0, 0.0, &mut never).is_empty()
        );
        assert_eq!(get_seasonal_growth_modifier("corn", "summer"), 1.4);
        assert_eq!(get_seasonal_growth_modifier("corn", "autumn"), 1.0);
        assert_eq!(get_seasonal_growth_modifier("potato", "winter"), 1.0);
    }
}
