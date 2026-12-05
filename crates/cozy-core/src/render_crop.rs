//! Port of the logic of `src/rendering/CropSystem.ts` (isometric voxel `CropSystem`): config table, planting,
//! growth/health/water ticks, multi-harvest regrowth, seasonal withering, harvest yield, stats, import/export.
//! TS `Date.now()` (initial `currentTime`) -> explicit `now_ms` in [`CropSystem::new`]. No RNG is used.
//! `call(func, args, rng)`: `args` is a JSON object keyed by the TS parameter names.
use crate::rng::Rng;
use crate::types::CropStage;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Frame delta that counts as one day while a multi-harvest crop regrows.
pub const REGROWTH_DAY_MS: f64 = 60_000.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CropVoxel {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub crop_type: String,
    pub stage: CropStage,
    pub health: f64,
    pub water_level: f64,
    pub growth: f64,
    pub planted_time: f64,
    pub last_watered: f64,
    pub height: f64,
    pub quality: String,
    pub regrowth_days: f64,
    pub regrowth_stage: CropStage,
    pub days_until_next_harvest: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CropConfig {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub name: &'static str,
    pub growth_stages: f64,
    pub growth_time: f64,
    pub water_need: f64,
    pub max_health: f64,
    pub base_yield: f64,
    pub sell_value: f64,
    pub seasons: &'static [&'static str],
    #[serde(serialize_with = "ser_colors")]
    pub colors: [&'static str; 6],
    #[serde(serialize_with = "ser_heights")]
    pub voxel_height: [f64; 5],
    pub regrowth_days: f64,
    pub regrowth_stage: CropStage,
}

fn ser_colors<S: serde::Serializer>(c: &[&'static str; 6], s: S) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeMap;
    let mut m = s.serialize_map(Some(6))?;
    for (k, v) in [
        "seed",
        "sprouting",
        "growing",
        "mature",
        "harvestable",
        "dead",
    ]
    .iter()
    .zip(c)
    {
        m.serialize_entry(k, v)?;
    }
    m.end()
}

fn ser_heights<S: serde::Serializer>(c: &[f64; 5], s: S) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeMap;
    let mut m = s.serialize_map(Some(5))?;
    for (k, v) in ["seed", "sprouting", "growing", "mature", "harvestable"]
        .iter()
        .zip(c)
    {
        m.serialize_entry(k, v)?;
    }
    m.end()
}

const SPR_SUM_AUT: &[&str] = &["spring", "summer", "autumn"];
const SPR_SUM: &[&str] = &["spring", "summer"];

/// colors order: seed, sprouting, growing, mature, harvestable, dead.
#[allow(clippy::too_many_arguments)]
const fn cfg(
    kind: &'static str,
    name: &'static str,
    growth_stages: f64,
    growth_time: f64,
    water_need: f64,
    max_health: f64,
    base_yield: f64,
    sell_value: f64,
    seasons: &'static [&'static str],
    colors: [&'static str; 6],
    voxel_height: [f64; 5],
    regrowth_days: f64,
) -> CropConfig {
    CropConfig {
        kind,
        name,
        growth_stages,
        growth_time,
        water_need,
        max_health,
        base_yield,
        sell_value,
        seasons,
        colors,
        voxel_height,
        regrowth_days,
        regrowth_stage: CropStage::Mature,
    }
}

fn configs() -> Vec<CropConfig> {
    vec![
        cfg(
            "wheat",
            "Wheat",
            8.0,
            180.0,
            2.0,
            100.0,
            5.0,
            50.0,
            SPR_SUM_AUT,
            [
                "#F4E4C1", "#90EE90", "#7CB342", "#DAA520", "#FFD700", "#8B4513",
            ],
            [1.0, 2.0, 3.0, 4.0, 5.0],
            0.0,
        ),
        cfg(
            "carrot",
            "Carrot",
            6.0,
            120.0,
            1.5,
            90.0,
            3.0,
            40.0,
            SPR_SUM_AUT,
            [
                "#FFE4B5", "#90EE90", "#FF8C00", "#FF6347", "#FF4500", "#8B4513",
            ],
            [1.0, 1.0, 2.0, 2.0, 2.0],
            0.0,
        ),
        cfg(
            "tomato",
            "Tomato",
            7.0,
            240.0,
            3.0,
            80.0,
            4.0,
            60.0,
            SPR_SUM_AUT,
            [
                "#FFF8DC", "#90EE90", "#32CD32", "#DC143C", "#FF0000", "#8B4513",
            ],
            [1.0, 2.0, 3.0, 4.0, 4.0],
            3.0,
        ),
        cfg(
            "corn",
            "Corn",
            6.0,
            300.0,
            4.0,
            100.0,
            6.0,
            75.0,
            SPR_SUM,
            [
                "#FFFACD", "#90EE90", "#ADFF2F", "#FFD700", "#FFA500", "#8B4513",
            ],
            [1.0, 2.0, 4.0, 6.0, 6.0],
            0.0,
        ),
        cfg(
            "strawberry",
            "Strawberry",
            5.0,
            150.0,
            2.0,
            70.0,
            8.0,
            80.0,
            SPR_SUM,
            [
                "#FFE4E1", "#90EE90", "#228B22", "#FF1493", "#DC143C", "#8B4513",
            ],
            [1.0, 1.0, 1.0, 2.0, 2.0],
            2.0,
        ),
        cfg(
            "blueberry",
            "Blueberry",
            5.0,
            160.0,
            2.0,
            70.0,
            8.0,
            85.0,
            SPR_SUM,
            [
                "#E6E6FA", "#90EE90", "#228B22", "#6A5ACD", "#4169E1", "#8B4513",
            ],
            [1.0, 1.0, 2.0, 2.0, 2.0],
            3.0,
        ),
        cfg(
            "cranberry",
            "Cranberry",
            5.0,
            180.0,
            2.0,
            75.0,
            8.0,
            90.0,
            SPR_SUM_AUT,
            [
                "#FFE4E1", "#90EE90", "#2E8B57", "#CD5C5C", "#B22222", "#8B4513",
            ],
            [1.0, 1.0, 1.0, 2.0, 2.0],
            2.0,
        ),
    ]
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarvestResult {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop_type: Option<String>,
    #[serde(rename = "yield", skip_serializing_if = "Option::is_none")]
    pub yield_: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
}

impl HarvestResult {
    fn fail() -> Self {
        HarvestResult {
            success: false,
            crop_type: None,
            yield_: None,
            quality: None,
            value: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CropSystem {
    /// Insertion-ordered (JS `Map`): (id, crop).
    crops: Vec<(String, CropVoxel)>,
    configs: Vec<CropConfig>,
    pub current_time: f64,
    pub observed_season: Option<String>,
}

impl Default for CropSystem {
    fn default() -> Self {
        CropSystem::new(0.0)
    }
}

fn stage_key(stage: CropStage) -> usize {
    stage as usize
}

fn season_ok(s: &str) -> bool {
    matches!(s, "spring" | "summer" | "autumn" | "winter")
}

fn quality_mult(q: &str) -> f64 {
    match q {
        "poor" => 0.5,
        "normal" => 1.0,
        "good" => 1.5,
        _ => 2.0,
    }
}

impl CropSystem {
    /// TS `new CropSystem()`; `now_ms` is the `Date.now()` the TS field initialiser reads.
    pub fn new(now_ms: f64) -> Self {
        CropSystem {
            crops: Vec::new(),
            configs: configs(),
            current_time: now_ms,
            observed_season: None,
        }
    }

    pub fn get_crop_config(&self, crop_type: &str) -> Option<&CropConfig> {
        self.configs.iter().find(|c| c.kind == crop_type)
    }

    fn config_idx(&self, crop_type: &str) -> Option<usize> {
        self.configs.iter().position(|c| c.kind == crop_type)
    }

    pub fn plant_crop(&mut self, x: f64, y: f64, crop_type: &str) -> bool {
        let id = format!(
            "{crop_type}_{}_{}",
            crate::js_fmt::num(x),
            crate::js_fmt::num(y)
        );
        if self.crops.iter().any(|(i, _)| *i == id) {
            return false;
        }
        let Some(cfg) = self.get_crop_config(crop_type) else {
            return false;
        };
        let crop = CropVoxel {
            x,
            y,
            z: 1.0,
            crop_type: crop_type.to_string(),
            stage: CropStage::Seed,
            health: 100.0,
            water_level: 50.0,
            growth: 0.0,
            planted_time: self.current_time,
            last_watered: self.current_time,
            height: cfg.voxel_height[0],
            quality: "normal".into(),
            regrowth_days: cfg.regrowth_days,
            regrowth_stage: cfg.regrowth_stage,
            days_until_next_harvest: 0.0,
        };
        self.crops.push((id, crop));
        true
    }

    fn stage_height(&self, crop_type: &str, stage: CropStage) -> Option<f64> {
        let cfg = self.get_crop_config(crop_type)?;
        let k = stage_key(stage);
        let h = if k < 5 { cfg.voxel_height[k] } else { 0.0 };
        Some(if h == 0.0 { 1.0 } else { h })
    }

    pub fn update_crops(&mut self, delta_time: f64, season: &str) {
        self.current_time += delta_time;
        if self
            .observed_season
            .as_deref()
            .is_some_and(|prev| prev != season)
        {
            self.wither_on_season_advance(season);
        }
        self.observed_season = Some(season.to_string());

        for i in 0..self.crops.len() {
            let Some(ci) = self.config_idx(&self.crops[i].1.crop_type) else {
                continue;
            };
            let (seasons, water_need, grow_time, max_health) = {
                let c = &self.configs[ci];
                (c.seasons, c.water_need, c.growth_time, c.max_health)
            };
            let crop_type = self.crops[i].1.crop_type.clone();
            if !seasons.contains(&season) {
                damage(&mut self.crops[i].1, max_health, 5.0 * delta_time / 1000.0);
                continue;
            }
            {
                let crop = &mut self.crops[i].1;
                crop.water_level =
                    f64::max(0.0, crop.water_level - water_need * delta_time / 60000.0);
                if crop.water_level < 20.0 {
                    damage(crop, max_health, 10.0 * delta_time / 1000.0);
                } else if crop.water_level > 80.0 {
                    let h = f64::min(max_health, crop.health + 5.0 * delta_time / 1000.0);
                    crop.health = h;
                    update_quality(crop, max_health);
                }
                if crop.stage != CropStage::Dead && crop.days_until_next_harvest > 0.0 {
                    if crop.health > 30.0 && crop.water_level > 30.0 {
                        crop.growth += (delta_time / REGROWTH_DAY_MS) * 100.0;
                        while crop.growth >= 100.0 && crop.days_until_next_harvest > 0.0 {
                            crop.growth -= 100.0;
                            crop.days_until_next_harvest -= 1.0;
                        }
                        if crop.days_until_next_harvest <= 0.0 {
                            crop.days_until_next_harvest = 0.0;
                            crop.stage = CropStage::Harvestable;
                            crop.growth = 0.0;
                        }
                    }
                } else if crop.health > 30.0
                    && crop.water_level > 30.0
                    && crop.stage != CropStage::Harvestable
                {
                    crop.growth += (delta_time / 1000.0) / grow_time * 100.0;
                    if crop.growth >= 100.0 && crop.stage != CropStage::Dead {
                        // advanceCropStage: next enum member, if any
                        if let Some(n) = CropStage::from_u8(crop.stage as u8 + 1) {
                            crop.stage = n;
                            crop.growth = 0.0;
                        }
                    }
                }
            }
            let h = self
                .stage_height(&crop_type, self.crops[i].1.stage)
                .unwrap_or(1.0);
            let crop = &mut self.crops[i].1;
            crop.height = h;
            if crop.health <= 0.0 {
                crop.stage = CropStage::Dead;
                crop.height = 1.0;
            }
        }
    }

    pub fn wither_on_season_advance(&mut self, season: &str) {
        if !season_ok(season) {
            return;
        }
        let cfgs = &self.configs;
        for (_, crop) in &mut self.crops {
            if crop.stage == CropStage::Dead {
                continue;
            }
            let Some(c) = cfgs.iter().find(|c| c.kind == crop.crop_type) else {
                continue;
            };
            if c.seasons.contains(&season) {
                continue;
            }
            crop.stage = CropStage::Dead;
            crop.height = 1.0;
        }
    }

    fn find_crop_at(&self, x: f64, y: f64) -> Option<usize> {
        self.crops.iter().position(|(_, c)| c.x == x && c.y == y)
    }

    pub fn water_crop(&mut self, x: f64, y: f64, amount: f64) -> bool {
        let Some(i) = self.find_crop_at(x, y) else {
            return false;
        };
        let now = self.current_time;
        let c = &mut self.crops[i].1;
        c.water_level = f64::min(100.0, c.water_level + amount);
        c.last_watered = now;
        true
    }

    pub fn harvest_crop(&mut self, x: f64, y: f64) -> HarvestResult {
        let Some(i) = self.find_crop_at(x, y) else {
            return HarvestResult::fail();
        };
        if self.crops[i].1.stage != CropStage::Harvestable {
            return HarvestResult::fail();
        }
        let Some(cfg) = self.get_crop_config(&self.crops[i].1.crop_type).cloned() else {
            return HarvestResult::fail();
        };
        let crop = &self.crops[i].1;
        let m = quality_mult(&crop.quality);
        let final_yield = (cfg.base_yield * m).floor();
        let final_value = (cfg.sell_value * m).floor();
        let result = HarvestResult {
            success: true,
            crop_type: Some(crop.crop_type.clone()),
            yield_: Some(final_yield),
            quality: Some(crop.quality.clone()),
            value: Some(final_value),
        };
        let rd = if crop.regrowth_days > 0.0 {
            crop.regrowth_days
        } else {
            cfg.regrowth_days
        };
        if rd > 0.0 {
            let h = self.stage_height(&self.crops[i].1.crop_type, self.crops[i].1.regrowth_stage);
            let c = &mut self.crops[i].1;
            c.regrowth_days = rd;
            c.stage = c.regrowth_stage;
            c.days_until_next_harvest = rd;
            c.growth = 0.0;
            c.height = h.unwrap_or(c.height);
        } else {
            self.crops.remove(i);
        }
        result
    }

    pub fn get_crop_at(&self, x: f64, y: f64) -> Option<&CropVoxel> {
        self.find_crop_at(x, y).map(|i| &self.crops[i].1)
    }

    pub fn get_all_crops(&self) -> Vec<&CropVoxel> {
        self.crops.iter().map(|(_, c)| c).collect()
    }

    pub fn get_crop_color(&self, crop: &CropVoxel) -> String {
        let Some(cfg) = self.get_crop_config(&crop.crop_type) else {
            return "#808080".into();
        };
        let k = stage_key(crop.stage);
        let base = cfg.colors[if k < 6 { k } else { 0 }];
        if crop.health < 30.0 {
            darken(base, 0.4)
        } else if crop.health < 60.0 {
            darken(base, 0.2)
        } else {
            base.to_string()
        }
    }

    pub fn get_crop_stats(&self) -> Value {
        let mut stage: BTreeMap<&str, f64> = BTreeMap::new();
        let (mut healthy, mut struggling, mut dying) = (0.0, 0.0, 0.0);
        let mut quality: BTreeMap<String, f64> = BTreeMap::new();
        for (_, c) in &self.crops {
            if self.get_crop_config(&c.crop_type).is_none() {
                continue;
            }
            let key = [
                "seed",
                "sprouting",
                "growing",
                "mature",
                "harvestable",
                "dead",
            ][stage_key(c.stage)];
            *stage.entry(key).or_insert(0.0) += 1.0;
            if c.health >= 70.0 {
                healthy += 1.0;
            } else if c.health >= 40.0 {
                struggling += 1.0;
            } else {
                dying += 1.0;
            }
            *quality.entry(c.quality.clone()).or_insert(0.0) += 1.0;
        }
        json!({
            "totalCrops": self.crops.len(),
            "stageDistribution": stage,
            "healthDistribution": {"healthy": healthy, "struggling": struggling, "dying": dying},
            "qualityDistribution": quality,
        })
    }

    pub fn export_crops(&self) -> Vec<CropVoxel> {
        self.crops.iter().map(|(_, c)| c.clone()).collect()
    }

    pub fn import_crops(&mut self, crops: Vec<CropVoxel>) {
        self.crops.clear();
        for c in crops {
            let id = format!(
                "{}_{}_{}",
                c.crop_type,
                crate::js_fmt::num(c.x),
                crate::js_fmt::num(c.y)
            );
            if let Some(slot) = self.crops.iter_mut().find(|(i, _)| *i == id) {
                slot.1 = c; // Map.set on existing key keeps position
            } else {
                self.crops.push((id, c));
            }
        }
    }

    pub fn dispose(&mut self) {
        self.crops.clear();
    }

    /// Whole state (for parity snapshots and wasm hosts).
    pub fn snapshot(&self) -> Value {
        json!({
            "crops": self.export_crops(),
            "currentTime": self.current_time,
            "observedSeason": self.observed_season,
        })
    }

    /// Dispatcher used by cozy-wasm: `func` = TS method name, `args` = JSON object keyed by TS parameter names.
    pub fn call(&mut self, func: &str, args: &Value, _rng: &mut Rng) -> Result<Value, String> {
        let num = |k: &str| {
            args[k]
                .as_f64()
                .ok_or_else(|| format!("missing number '{k}'"))
        };
        let text = |k: &str| {
            args[k]
                .as_str()
                .map(str::to_string)
                .ok_or_else(|| format!("missing string '{k}'"))
        };
        let ser = |v: Result<Value, serde_json::Error>| v.map_err(|e| e.to_string());
        match func {
            "plantCrop" => Ok(json!(self.plant_crop(
                num("x")?,
                num("y")?,
                &text("cropType")?
            ))),
            "updateCrops" => {
                self.update_crops(num("deltaTime")?, &text("season")?);
                Ok(Value::Null)
            }
            "witherOnSeasonAdvance" => {
                self.wither_on_season_advance(&text("season")?);
                Ok(Value::Null)
            }
            "waterCrop" => Ok(json!(self.water_crop(
                num("x")?,
                num("y")?,
                args["amount"].as_f64().unwrap_or(30.0)
            ))),
            "harvestCrop" => ser(serde_json::to_value(
                self.harvest_crop(num("x")?, num("y")?),
            )),
            "getCropAt" => ser(serde_json::to_value(self.get_crop_at(num("x")?, num("y")?))),
            "getAllCrops" | "exportCrops" => ser(serde_json::to_value(self.export_crops())),
            "getCropConfig" => ser(serde_json::to_value(
                self.get_crop_config(&text("cropType")?),
            )),
            "getCropColor" => {
                let c: CropVoxel =
                    serde_json::from_value(args["crop"].clone()).map_err(|e| e.to_string())?;
                Ok(json!(self.get_crop_color(&c)))
            }
            "getCropStats" => Ok(self.get_crop_stats()),
            "importCrops" => {
                let v: Vec<CropVoxel> =
                    serde_json::from_value(args["crops"].clone()).map_err(|e| e.to_string())?;
                self.import_crops(v);
                Ok(Value::Null)
            }
            "dispose" => {
                self.dispose();
                Ok(Value::Null)
            }
            "snapshot" => Ok(self.snapshot()),
            _ => Err(format!("unknown function renderCrop.{func}")),
        }
    }
}

fn update_quality(crop: &mut CropVoxel, max_health: f64) {
    let pct = (crop.health / max_health) * 100.0;
    crop.quality = if pct >= 90.0 {
        "excellent"
    } else if pct >= 70.0 {
        "good"
    } else if pct >= 40.0 {
        "normal"
    } else {
        "poor"
    }
    .into();
}

fn damage(crop: &mut CropVoxel, max_health: f64, amount: f64) {
    crop.health = f64::max(0.0, crop.health - amount);
    update_quality(crop, max_health);
}

fn darken(color: &str, factor: f64) -> String {
    let hex = color.trim_start_matches('#');
    let p = |i: usize| f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0));
    let f = |v: f64| (v * (1.0 - factor)).floor();
    format!("rgb({}, {}, {})", f(p(0)), f(p(2)), f(p(4)))
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEASON: &str = "summer";

    fn grow(c: &mut CropSystem, x: f64, y: f64) {
        for _ in 0..8 {
            if c.get_crop_at(x, y).map(|k| k.stage) == Some(CropStage::Harvestable) {
                return;
            }
            c.water_crop(x, y, 100.0);
            c.update_crops(300_000.0, SEASON);
        }
        panic!("not harvestable");
    }

    #[test]
    fn single_harvest_removes_crop() {
        let mut c = CropSystem::default();
        assert!(c.plant_crop(0.0, 0.0, "wheat"));
        grow(&mut c, 0.0, 0.0);
        let r = c.harvest_crop(0.0, 0.0);
        assert!(r.success && r.crop_type.as_deref() == Some("wheat") && r.yield_.unwrap() > 0.0);
        assert!(c.get_crop_at(0.0, 0.0).is_none());
    }

    #[test]
    fn multi_harvest_regrows() {
        for (ty, days) in [
            ("strawberry", 2.0),
            ("blueberry", 3.0),
            ("cranberry", 2.0),
            ("tomato", 3.0),
        ] {
            let mut c = CropSystem::default();
            assert!(c.plant_crop(1.0, 2.0, ty));
            assert!(!c.harvest_crop(1.0, 2.0).success);
            assert_eq!(c.get_crop_at(1.0, 2.0).unwrap().stage, CropStage::Seed);
            grow(&mut c, 1.0, 2.0);
            assert!(c.harvest_crop(1.0, 2.0).success);
            let a = c.get_crop_at(1.0, 2.0).unwrap().clone();
            assert_eq!(a.stage, CropStage::Mature);
            assert_eq!(a.regrowth_days, days);
            assert_eq!(a.days_until_next_harvest, days);
            c.water_crop(1.0, 2.0, 30.0 - a.water_level);
            assert!(c.get_crop_at(1.0, 2.0).unwrap().water_level <= 30.0);
            for _ in 0..days as usize {
                c.update_crops(REGROWTH_DAY_MS, SEASON);
            }
            let dry = c.get_crop_at(1.0, 2.0).unwrap();
            assert_eq!(dry.stage, CropStage::Mature);
            assert_eq!(dry.days_until_next_harvest, days);
            assert!(dry.health > 0.0);
            c.water_crop(1.0, 2.0, 100.0);
            c.update_crops(REGROWTH_DAY_MS, SEASON);
            assert_eq!(
                c.get_crop_at(1.0, 2.0).unwrap().days_until_next_harvest,
                days - 1.0
            );
            for _ in 1..days as usize {
                c.water_crop(1.0, 2.0, 100.0);
                c.update_crops(REGROWTH_DAY_MS, SEASON);
            }
            let r = c.get_crop_at(1.0, 2.0).unwrap();
            assert_eq!(r.stage, CropStage::Harvestable);
            assert_eq!(r.days_until_next_harvest, 0.0);
            assert!(c.harvest_crop(1.0, 2.0).success);
            let again = c.get_crop_at(1.0, 2.0).unwrap();
            assert_eq!(again.stage, CropStage::Mature);
            assert_eq!(again.days_until_next_harvest, days);
        }
    }

    fn stage(c: &CropSystem, x: f64) -> CropStage {
        c.get_crop_at(x, 0.0).unwrap().stage
    }

    #[test]
    fn withers_out_of_season_on_summer_to_autumn() {
        let mut c = CropSystem::default();
        for (i, t) in [
            "corn",
            "strawberry",
            "blueberry",
            "wheat",
            "carrot",
            "tomato",
            "cranberry",
        ]
        .iter()
        .enumerate()
        {
            assert!(c.plant_crop(i as f64, 0.0, t));
        }
        c.update_crops(0.0, "summer");
        c.update_crops(0.0, "autumn");
        for i in 0..3 {
            assert_eq!(stage(&c, i as f64), CropStage::Dead);
        }
        for i in 3..7 {
            assert_eq!(stage(&c, i as f64), CropStage::Seed);
        }
        let h = c.harvest_crop(0.0, 0.0);
        assert!(!h.success && h.yield_.is_none());
    }

    #[test]
    fn spring_to_summer_and_winter_cases() {
        let mut c = CropSystem::default();
        c.plant_crop(0.0, 0.0, "corn");
        c.plant_crop(1.0, 0.0, "wheat");
        c.update_crops(0.0, "spring");
        c.wither_on_season_advance("summer");
        assert_eq!(stage(&c, 0.0), CropStage::Seed);
        assert_eq!(stage(&c, 1.0), CropStage::Seed);
        let mut w = CropSystem::default();
        w.plant_crop(0.0, 0.0, "wheat");
        w.plant_crop(1.0, 0.0, "cranberry");
        w.update_crops(0.0, "autumn");
        w.wither_on_season_advance("winter");
        assert_eq!(stage(&w, 0.0), CropStage::Dead);
        assert_eq!(stage(&w, 1.0), CropStage::Dead);
        let mut s = CropSystem::default();
        s.plant_crop(0.0, 0.0, "wheat");
        s.update_crops(0.0, "winter");
        s.wither_on_season_advance("spring");
        assert_eq!(stage(&s, 0.0), CropStage::Seed);
    }

    #[test]
    fn keeps_harvestable_wheat_and_withers_corn() {
        let mut c = CropSystem::default();
        c.plant_crop(1.0, 0.0, "wheat");
        grow(&mut c, 1.0, 0.0);
        c.wither_on_season_advance("autumn");
        assert_eq!(stage(&c, 1.0), CropStage::Harvestable);
        assert!(c.harvest_crop(1.0, 0.0).success);
        let mut k = CropSystem::default();
        k.plant_crop(0.0, 0.0, "corn");
        grow(&mut k, 0.0, 0.0);
        k.wither_on_season_advance("autumn");
        assert_eq!(stage(&k, 0.0), CropStage::Dead);
        assert!(!k.harvest_crop(0.0, 0.0).success);
        assert!(k.get_crop_at(0.0, 0.0).is_some());
        let mut s = CropSystem::default();
        s.plant_crop(0.0, 0.0, "corn");
        s.update_crops(0.0, "summer");
        s.update_crops(0.0, "summer");
        assert_eq!(stage(&s, 0.0), CropStage::Seed);
    }

    #[test]
    fn darken_and_color() {
        assert_eq!(darken("#FFFFFF", 0.4), "rgb(153, 153, 153)");
    }
}
