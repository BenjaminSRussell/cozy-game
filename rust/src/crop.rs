//! Crop growth, personality, sway animation and seasonal modifiers.
//!
//! Port of the deterministic parts of `src/engine/CropSystem.ts`
//! (`AdvancedCropSystem`). Particle generation is intentionally not ported
//! here yet: the TypeScript version draws from `Math.random`, so it needs an
//! injectable RNG before it can be tested deterministically.

/// Personality type for a crop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Temperament {
    Calm,
    Energetic,
    Shy,
    Proud,
    Playful,
}

/// Per-crop animation traits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CropPersonality {
    pub temperament: Temperament,
    pub sway_amount: f64,
    pub bounce_height: f64,
    pub glow_intensity: f64,
    pub animation_speed: f64,
    pub special_effects: &'static [&'static str],
}

/// Animation names used for each interaction state of a stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageAnimations {
    pub idle: &'static str,
    pub growing: &'static str,
    pub watered: &'static str,
    pub harvestable: &'static str,
}

/// One growth stage. `days` is the threshold (or seed duration for stage 0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GrowthStage {
    pub name: &'static str,
    pub days: f64,
    pub size: f64,
    pub color: &'static str,
    pub animations: StageAnimations,
    pub particles: &'static [&'static str],
}

/// Output of [`AdvancedCropSystem::calculate_animation`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Animation {
    pub x: f64,
    pub y: f64,
    pub rotation: f64,
    pub scale: f64,
    pub alpha: f64,
    pub glow_intensity: f64,
}

/// Season names accepted by [`AdvancedCropSystem::seasonal_growth_modifier`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Season {
    Spring,
    Summer,
    Fall,
    Winter,
}

impl Season {
    /// Parses the lowercase season names used by the TypeScript code.
    pub fn from_name(name: &str) -> Option<Season> {
        match name {
            "spring" => Some(Season::Spring),
            "summer" => Some(Season::Summer),
            "fall" => Some(Season::Fall),
            "winter" => Some(Season::Winter),
            _ => None,
        }
    }
}

struct CropDef {
    name: &'static str,
    personality: CropPersonality,
    stages: &'static [GrowthStage],
}

const WHEAT_STAGES: &[GrowthStage] = &[
    GrowthStage {
        name: "seed",
        days: 0.3,
        size: 0.2,
        color: "#D2691E",
        animations: StageAnimations {
            idle: "gentle_bob",
            growing: "sprout_tremble",
            watered: "seed_glow",
            harvestable: "seed_wiggle",
        },
        particles: &["dust_puff"],
    },
    GrowthStage {
        name: "sprouting",
        days: 1.0,
        size: 0.4,
        color: "#90EE90",
        animations: StageAnimations {
            idle: "sprout_sway",
            growing: "growth_spurt",
            watered: "water_droplets",
            harvestable: "leaf_tremble",
        },
        particles: &["water_splash"],
    },
    GrowthStage {
        name: "growing",
        days: 2.0,
        size: 0.6,
        color: "#7CB342",
        animations: StageAnimations {
            idle: "gentle_sway",
            growing: "stem_extend",
            watered: "leaf_shine",
            harvestable: "kernel_form",
        },
        particles: &["leaf_fall"],
    },
    GrowthStage {
        name: "mature",
        days: 3.0,
        size: 0.8,
        color: "#DAA520",
        animations: StageAnimations {
            idle: "wheat_wave",
            growing: "head_form",
            watered: "golden_glow",
            harvestable: "ready_bounce",
        },
        particles: &["pollen", "golden_sparkle"],
    },
    GrowthStage {
        name: "harvestable",
        days: 4.0,
        size: 1.0,
        color: "#FFD700",
        animations: StageAnimations {
            idle: "harvest_sway",
            growing: "final_ripening",
            watered: "harvest_glow",
            harvestable: "harvest_pulse",
        },
        particles: &["harvest_sparkle", "magic_glow"],
    },
];

const CARROT_STAGES: &[GrowthStage] = &[
    GrowthStage {
        name: "seed",
        days: 0.25,
        size: 0.2,
        color: "#8B4513",
        animations: StageAnimations {
            idle: "seed_bob",
            growing: "underground_pulse",
            watered: "seed_glow",
            harvestable: "seed_wiggle",
        },
        particles: &["soil_shift"],
    },
    GrowthStage {
        name: "sprouting",
        days: 1.0,
        size: 0.3,
        color: "#32CD32",
        animations: StageAnimations {
            idle: "leaf_peek",
            growing: "sprout_emerge",
            watered: "leaf_shine",
            harvestable: "top_grow",
        },
        particles: &["dirt_puff"],
    },
    GrowthStage {
        name: "growing",
        days: 1.5,
        size: 0.5,
        color: "#FF8C00",
        animations: StageAnimations {
            idle: "carrot_swirl",
            growing: "root_expand",
            watered: "orange_glow",
            harvestable: "size_pulse",
        },
        particles: &["root_sparkle"],
    },
    GrowthStage {
        name: "mature",
        days: 2.0,
        size: 0.7,
        color: "#FF7F50",
        animations: StageAnimations {
            idle: "proud_stand",
            growing: "final_swelling",
            watered: "vibrant_glow",
            harvestable: "harvest_ready",
        },
        particles: &["carrot_shine"],
    },
    GrowthStage {
        name: "harvestable",
        days: 2.0,
        size: 0.9,
        color: "#FF6347",
        animations: StageAnimations {
            idle: "harvest_bounce",
            growing: "peak_ripeness",
            watered: "ripe_glow",
            harvestable: "harvest_pulse",
        },
        particles: &["harvest_sparkle", "vitamin_glow"],
    },
];

const TOMATO_STAGES: &[GrowthStage] = &[
    GrowthStage {
        name: "seed",
        days: 0.0,
        size: 0.2,
        color: "#654321",
        animations: StageAnimations {
            idle: "seed_roll",
            growing: "seed_pulse",
            watered: "seed_glow",
            harvestable: "seed_wiggle",
        },
        particles: &["soil_particles"],
    },
    GrowthStage {
        name: "sprouting",
        days: 1.0,
        size: 0.3,
        color: "#90EE90",
        animations: StageAnimations {
            idle: "tomato_seedling",
            growing: "stem_rise",
            watered: "leaf_dance",
            harvestable: "first_leaves",
        },
        particles: &["green_sparkle"],
    },
    GrowthStage {
        name: "growing",
        days: 2.0,
        size: 0.5,
        color: "#32CD32",
        animations: StageAnimations {
            idle: "plant_sway",
            growing: "branch_extend",
            watered: "leaf_shimmer",
            harvestable: "flower_bud",
        },
        particles: &["leaf_petal"],
    },
    GrowthStage {
        name: "mature",
        days: 3.0,
        size: 0.7,
        color: "#FF6347",
        animations: StageAnimations {
            idle: "fruit_form",
            growing: "tomato_swelling",
            watered: "red_glow",
            harvestable: "color_deepen",
        },
        particles: &["red_sparkle"],
    },
    GrowthStage {
        name: "harvestable",
        days: 4.0,
        size: 0.9,
        color: "#DC143C",
        animations: StageAnimations {
            idle: "proud_tomato",
            growing: "final_ripening",
            watered: "ripe_shine",
            harvestable: "harvest_pulse",
        },
        particles: &["tomato_glow", "juice_drops"],
    },
];

const CORN_STAGES: &[GrowthStage] = &[
    GrowthStage {
        name: "seed",
        days: 0.0,
        size: 0.2,
        color: "#FFD700",
        animations: StageAnimations {
            idle: "corn_kernel",
            growing: "seed_pulse",
            watered: "golden_glow",
            harvestable: "kernel_shine",
        },
        particles: &["golden_dust"],
    },
    GrowthStage {
        name: "sprouting",
        days: 2.0,
        size: 0.4,
        color: "#7CFC00",
        animations: StageAnimations {
            idle: "corn_seedling",
            growing: "rapid_growth",
            watered: "emerald_glow",
            harvestable: "height_boost",
        },
        particles: &["growth_energy"],
    },
    GrowthStage {
        name: "growing",
        days: 3.0,
        size: 0.6,
        color: "#228B22",
        animations: StageAnimations {
            idle: "corn_stand",
            growing: "stalk_thicken",
            watered: "green_glow",
            harvestable: "tassel_form",
        },
        particles: &["leaf_wind"],
    },
    GrowthStage {
        name: "mature",
        days: 4.0,
        size: 0.8,
        color: "#DAA520",
        animations: StageAnimations {
            idle: "corn_proud",
            growing: "ear_form",
            watered: "gold_glow",
            harvestable: "silk_emerge",
        },
        particles: &["corn_pollen"],
    },
    GrowthStage {
        name: "harvestable",
        days: 5.0,
        size: 1.0,
        color: "#FFD700",
        animations: StageAnimations {
            idle: "harvest_ready",
            growing: "kernel_plump",
            watered: "harvest_glow",
            harvestable: "harvest_pulse",
        },
        particles: &["harvest_sparkle", "corn_magic"],
    },
];

const WHEAT: CropDef = CropDef {
    name: "wheat",
    personality: CropPersonality {
        temperament: Temperament::Calm,
        sway_amount: 0.3,
        bounce_height: 2.0,
        glow_intensity: 0.2,
        animation_speed: 0.02,
        special_effects: &["gentle_sway", "wind_response"],
    },
    stages: WHEAT_STAGES,
};

const CARROT: CropDef = CropDef {
    name: "carrot",
    personality: CropPersonality {
        temperament: Temperament::Shy,
        sway_amount: 0.1,
        bounce_height: 1.0,
        glow_intensity: 0.4,
        animation_speed: 0.015,
        special_effects: &["peek_animation", "growth_spurt"],
    },
    stages: CARROT_STAGES,
};

const TOMATO: CropDef = CropDef {
    name: "tomato",
    personality: CropPersonality {
        temperament: Temperament::Proud,
        sway_amount: 0.2,
        bounce_height: 3.0,
        glow_intensity: 0.6,
        animation_speed: 0.025,
        special_effects: &["ripe_glow", "weight_bounce"],
    },
    stages: TOMATO_STAGES,
};

const CORN: CropDef = CropDef {
    name: "corn",
    personality: CropPersonality {
        temperament: Temperament::Energetic,
        sway_amount: 0.2,
        bounce_height: 4.0,
        glow_intensity: 0.3,
        animation_speed: 0.025,
        special_effects: &["dramatic_sway", "height_growth"],
    },
    stages: CORN_STAGES,
};

const CROPS: &[&CropDef] = &[&WHEAT, &CARROT, &TOMATO, &CORN];

/// Crop growth and animation logic. Stateless: all tables are static.
#[derive(Debug, Default, Clone, Copy)]
pub struct AdvancedCropSystem;

impl AdvancedCropSystem {
    pub fn new() -> Self {
        AdvancedCropSystem
    }

    fn def(crop: &str) -> Option<&'static CropDef> {
        CROPS.iter().copied().find(|d| d.name == crop)
    }

    /// Personality for a crop; unknown crops use wheat's, as the TypeScript does.
    pub fn crop_personality(&self, crop: &str) -> CropPersonality {
        Self::def(crop).unwrap_or(&WHEAT).personality
    }

    /// Growth stage for a crop after `days` of growth.
    ///
    /// A positive seed duration keeps the crop at stage 0 until that many days
    /// have passed. Later stages match on absolute day thresholds. Unknown
    /// crops return wheat's first stage.
    pub fn growth_stage(&self, crop: &str, days: f64) -> GrowthStage {
        let stages = Self::def(crop).unwrap_or(&WHEAT).stages;

        let seed_days = stages[0].days;
        if seed_days > 0.0 && days < seed_days {
            return stages[0];
        }

        let earliest = if seed_days > 0.0 { 1 } else { 0 };
        for i in (earliest..stages.len()).rev() {
            if days >= stages[i].days {
                return stages[i];
            }
        }

        // Past the seed duration but before the next threshold.
        if earliest == 1 && stages.len() > 1 {
            return stages[1];
        }
        stages[0]
    }

    /// Sway, bounce, rotation, scale, alpha and glow for one frame.
    pub fn calculate_animation(
        &self,
        crop: &str,
        days: f64,
        health: f64,
        water_level: f64,
        time: f64,
    ) -> Animation {
        let personality = self.crop_personality(crop);
        let stage = self.growth_stage(crop, days);
        let speed = personality.animation_speed;

        let sway_x = (time * speed).sin() * personality.sway_amount * stage.size;
        let sway_y = (time * speed * 0.7).cos() * personality.sway_amount * 0.3 * stage.size;

        let bounce = if health > 70.0 {
            (time * speed * 2.0).sin() * personality.bounce_height * (health / 100.0)
        } else {
            0.0
        };

        let rotation = (time * speed * 0.5).sin() * personality.sway_amount * 0.1;

        let health_scale = 0.8 + (health / 100.0) * 0.2;
        let water_scale = if water_level > 50.0 { 1.05 } else { 0.95 };
        let scale = stage.size * health_scale * water_scale;

        let alpha = f64::max(0.4, health / 100.0);

        let glow_intensity = if stage.name == "harvestable" {
            personality.glow_intensity * (1.0 + (time * 0.1).sin() * 0.3)
        } else {
            personality.glow_intensity * (water_level / 100.0)
        };

        Animation {
            x: sway_x,
            y: sway_y + bounce,
            rotation,
            scale,
            alpha,
            glow_intensity,
        }
    }

    /// Multiplier for growth in a season. Unknown crops or seasons give 1.0.
    pub fn seasonal_growth_modifier(&self, crop: &str, season: &str) -> f64 {
        let Some(season) = Season::from_name(season) else {
            return 1.0;
        };
        let row = match season {
            Season::Spring => (1.2, 1.1, 0.9, 0.8),
            Season::Summer => (0.9, 1.0, 1.3, 1.4),
            Season::Fall => (1.1, 1.2, 0.8, 1.0),
            Season::Winter => (0.5, 0.6, 0.3, 0.4),
        };
        match crop {
            "wheat" => row.0,
            "carrot" => row.1,
            "tomato" => row.2,
            "corn" => row.3,
            _ => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crops() -> AdvancedCropSystem {
        AdvancedCropSystem::new()
    }

    // Mirrors the "seed day advance" block in CropSystem.test.ts.
    #[test]
    fn wheat_stays_seed_for_0_3_days_then_sprouts() {
        let c = crops();
        assert_eq!(c.growth_stage("wheat", 0.0).name, "seed");
        assert_eq!(c.growth_stage("wheat", 0.0).days, 0.3);
        assert_eq!(c.growth_stage("wheat", 0.29).name, "seed");
        let s = c.growth_stage("wheat", 0.3);
        assert_eq!(s.name, "sprouting");
        assert_eq!(s.days, 1.0);
    }

    #[test]
    fn carrot_sprouts_after_0_25_days_without_changing_later_days() {
        let c = crops();
        assert_eq!(c.growth_stage("carrot", 0.0).name, "seed");
        assert_eq!(c.growth_stage("carrot", 0.0).days, 0.25);
        assert_eq!(c.growth_stage("carrot", 0.24).name, "seed");
        let s = c.growth_stage("carrot", 0.25);
        assert_eq!(s.name, "sprouting");
        assert_eq!(s.days, 1.0);
        assert_eq!(c.growth_stage("carrot", 1.5).days, 1.5);
        assert_eq!(c.growth_stage("carrot", 2.0).days, 2.0);
    }

    #[test]
    fn later_stages_and_zero_day_seeds_are_unchanged() {
        let c = crops();
        assert_eq!(c.growth_stage("wheat", 1.0).days, 1.0);
        assert_eq!(c.growth_stage("wheat", 2.0).days, 2.0);
        assert_eq!(c.growth_stage("wheat", 3.0).days, 3.0);
        assert_eq!(c.growth_stage("wheat", 4.0).days, 4.0);

        let t0 = c.growth_stage("tomato", 0.0);
        assert_eq!((t0.name, t0.days), ("seed", 0.0));
        assert_eq!(c.growth_stage("tomato", 1.0).name, "sprouting");

        let c0 = c.growth_stage("corn", 0.0);
        assert_eq!((c0.name, c0.days), ("seed", 0.0));
        assert_eq!(c.growth_stage("corn", 1.0).name, "seed");
        assert_eq!(c.growth_stage("corn", 2.0).name, "sprouting");
    }

    #[test]
    fn wheat_between_seed_and_first_threshold_is_sprouting() {
        // 0.5 days is past the 0.3 seed duration but below the 1-day threshold.
        assert_eq!(crops().growth_stage("wheat", 0.5).name, "sprouting");
    }

    #[test]
    fn unknown_crop_uses_wheat_stages_and_personality() {
        let c = crops();
        assert_eq!(c.growth_stage("pumpkin", 0.0), c.growth_stage("wheat", 0.0));
        assert_eq!(c.crop_personality("pumpkin"), c.crop_personality("wheat"));
    }

    // Mirrors the personality checks in CropSystem.test.ts.
    #[test]
    fn personalities_match_typescript_values() {
        let c = crops();
        assert_eq!(
            c.crop_personality("wheat"),
            CropPersonality {
                temperament: Temperament::Calm,
                sway_amount: 0.3,
                bounce_height: 2.0,
                glow_intensity: 0.2,
                animation_speed: 0.02,
                special_effects: &["gentle_sway", "wind_response"],
            }
        );
        assert_eq!(
            c.crop_personality("carrot"),
            CropPersonality {
                temperament: Temperament::Shy,
                sway_amount: 0.1,
                bounce_height: 1.0,
                glow_intensity: 0.4,
                animation_speed: 0.015,
                special_effects: &["peek_animation", "growth_spurt"],
            }
        );
        assert_eq!(
            c.crop_personality("tomato"),
            CropPersonality {
                temperament: Temperament::Proud,
                sway_amount: 0.2,
                bounce_height: 3.0,
                glow_intensity: 0.6,
                animation_speed: 0.025,
                special_effects: &["ripe_glow", "weight_bounce"],
            }
        );
        assert_eq!(
            c.crop_personality("corn"),
            CropPersonality {
                temperament: Temperament::Energetic,
                sway_amount: 0.2,
                bounce_height: 4.0,
                glow_intensity: 0.3,
                animation_speed: 0.025,
                special_effects: &["dramatic_sway", "height_growth"],
            }
        );
    }

    // Mirrors "keeps the corn sprite within half a tile after 10000 ticks".
    #[test]
    fn corn_sway_stays_within_half_a_tile_over_10000_ticks() {
        let c = crops();
        let mut farthest: f64 = 0.0;
        for tick in 0..=10_000 {
            let a = c.calculate_animation("corn", 5.0, 100.0, 100.0, tick as f64);
            farthest = farthest.max(a.x.abs());
        }
        assert!(farthest < 0.5, "farthest sway was {farthest}");
    }

    #[test]
    fn bounce_only_applies_when_health_above_70() {
        let c = crops();
        // At t where sin(time * speed * 2) is 1, the bounce term is maximal.
        let t = std::f64::consts::FRAC_PI_2 / (0.025 * 2.0);
        let healthy = c.calculate_animation("corn", 5.0, 80.0, 100.0, t);
        let sick = c.calculate_animation("corn", 5.0, 70.0, 100.0, t);
        // Both calls share the same sway_y, so the difference is the bounce term.
        let expected_bounce = 4.0 * (80.0 / 100.0);
        assert!((healthy.y - sick.y - expected_bounce).abs() < 1e-9);
        // At health 70 (not above 70) the bounce is zero, so y is only the sway term.
        let expected_sway_y = (t * 0.025 * 0.7).cos() * 0.2 * 0.3 * 1.0;
        assert!((sick.y - expected_sway_y).abs() < 1e-9);
    }

    #[test]
    fn health_and_water_drive_scale_and_alpha() {
        let c = crops();
        // Wheat at 1 day is "sprouting" with size 0.4.
        let a = c.calculate_animation("wheat", 1.0, 100.0, 60.0, 0.0);
        assert!((a.scale - 0.4 * 1.0 * 1.05).abs() < 1e-9);
        assert_eq!(a.alpha, 1.0);

        let b = c.calculate_animation("wheat", 1.0, 0.0, 10.0, 0.0);
        assert!((b.scale - 0.4 * 0.8 * 0.95).abs() < 1e-9);
        assert_eq!(b.alpha, 0.4);
    }

    #[test]
    fn non_harvestable_glow_scales_with_water() {
        let c = crops();
        let a = c.calculate_animation("tomato", 1.0, 100.0, 50.0, 3.0);
        assert!((a.glow_intensity - 0.6 * 0.5).abs() < 1e-9);
    }

    #[test]
    fn harvestable_glow_pulses_with_time() {
        let c = crops();
        // time = 0 gives sin(0) = 0, so the factor is exactly 1.
        let a = c.calculate_animation("tomato", 4.0, 100.0, 0.0, 0.0);
        assert!((a.glow_intensity - 0.6).abs() < 1e-9);
    }

    #[test]
    fn seasonal_modifiers_match_table() {
        let c = crops();
        assert_eq!(c.seasonal_growth_modifier("wheat", "spring"), 1.2);
        assert_eq!(c.seasonal_growth_modifier("tomato", "summer"), 1.3);
        assert_eq!(c.seasonal_growth_modifier("corn", "summer"), 1.4);
        assert_eq!(c.seasonal_growth_modifier("carrot", "fall"), 1.2);
        assert_eq!(c.seasonal_growth_modifier("tomato", "winter"), 0.3);
    }

    #[test]
    fn unknown_season_or_crop_is_neutral() {
        let c = crops();
        assert_eq!(c.seasonal_growth_modifier("wheat", "monsoon"), 1.0);
        assert_eq!(c.seasonal_growth_modifier("pumpkin", "spring"), 1.0);
    }
}
