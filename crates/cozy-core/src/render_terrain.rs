//! Port of the logic of `src/rendering/TerrainSystem.ts` (voxel terrain state, noise, seasons, moisture).
//!
//! TS constructor `new TerrainSystem(config)` == [`TerrainSystem::new`]`(config, &mut rng)` (generates terrain,
//! consuming one `rng.next_f64()` per voxel for `variation`). `Math.random` -> explicit `&mut Rng`.
//! `call(func, args, rng)`: `args` is a JSON object keyed by the TS parameter names; see [`TerrainSystem::call`].
use crate::math::{js_max, js_min};
use crate::rng::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerrainVoxel {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub terrain_type: String,
    pub moisture: f64,
    pub fertility: f64,
    pub season: String,
    pub height: f64,
    pub variation: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerrainConfig {
    pub tile_size: f64,
    pub voxel_height: f64,
    pub world_size: f64,
    pub season: String,
    pub moisture_map: Vec<Vec<f64>>,
    pub fertility_map: Vec<Vec<f64>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MoistureArea {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerrainStats {
    pub total_voxels: usize,
    pub terrain_distribution: BTreeMap<String, usize>,
    pub average_moisture: f64,
    pub average_fertility: f64,
}

#[derive(Debug, Clone)]
pub struct TerrainSystem {
    pub config: TerrainConfig,
    pub voxels: Vec<TerrainVoxel>,
}

/// Simplified hash noise in `[-1, 1)`.
fn perlin_noise(x: f64, y: f64) -> f64 {
    let n = (x * 12.9898 + y * 78.233).sin() * 43758.5453;
    (n - n.floor()) * 2.0 - 1.0
}

fn determine_terrain_type(x: f64, y: f64) -> &'static str {
    let noise = perlin_noise(x * 0.1, y * 0.1);
    if noise < -0.3 {
        "water"
    } else if noise < -0.1 {
        "sand"
    } else if noise < 0.2 {
        "grass"
    } else if noise < 0.4 {
        "dirt"
    } else {
        "stone"
    }
}

fn moisture_level(x: f64, y: f64) -> f64 {
    ((perlin_noise(x * 0.05, y * 0.05) + 1.0) * 50.0).floor()
}

fn fertility_level(x: f64, y: f64) -> f64 {
    ((perlin_noise(x * 0.08 + 100.0, y * 0.08 + 100.0) + 1.0) * 50.0).floor()
}

fn terrain_height(x: f64, y: f64, terrain_type: &str) -> f64 {
    match terrain_type {
        "water" => -2.0,
        "stone" => (perlin_noise(x * 0.2, y * 0.2) * 3.0).floor(),
        _ => 0.0,
    }
}

fn clamp100(v: f64) -> f64 {
    js_max(0.0, js_min(100.0, v))
}

impl TerrainSystem {
    /// `new TerrainSystem(config)`: stores config and generates the terrain.
    pub fn new(config: TerrainConfig, rng: &mut Rng) -> Self {
        let mut s = Self {
            config,
            voxels: Vec::new(),
        };
        s.generate_terrain(0.0, rng);
        s
    }

    /// `generateTerrain(width = 0, height = 0)` (`height` is unused in TS).
    pub fn generate_terrain(&mut self, width: f64, rng: &mut Rng) {
        if width > 0.0 {
            self.config.world_size = width;
        }
        self.voxels = Vec::new();
        let size = self.config.world_size;
        let mut x = 0.0;
        while x < size {
            let mut y = 0.0;
            while y < size {
                let terrain_type = determine_terrain_type(x, y);
                let moisture = moisture_level(x, y);
                let fertility = fertility_level(x, y);
                let height = terrain_height(x, y, terrain_type);
                let variation = (rng.next_f64() * 10.0).floor();
                self.voxels.push(TerrainVoxel {
                    x,
                    y,
                    z: 0.0,
                    terrain_type: terrain_type.to_string(),
                    moisture,
                    fertility,
                    season: self.config.season.clone(),
                    height,
                    variation,
                });
                y += 1.0;
            }
            x += 1.0;
        }
    }

    pub fn get_terrain_color(&self, v: &TerrainVoxel) -> String {
        let season = v.season.as_str();
        let c = match v.terrain_type.as_str() {
            "grass" => {
                if season == "winter" {
                    "#FFFAFA"
                } else if season == "autumn" {
                    "#DAA520"
                } else if v.moisture > 70.0 {
                    "#006400"
                } else if v.moisture < 30.0 {
                    "#8B7355"
                } else if v.variation > 7.0 {
                    "#32CD32"
                } else {
                    "#228B22"
                }
            }
            "dirt" => {
                if v.fertility > 70.0 {
                    "#654321"
                } else if v.moisture > 60.0 {
                    "#8B4513"
                } else if v.moisture < 20.0 {
                    "#A0522D"
                } else {
                    "#696969"
                }
            }
            "water" => {
                if season == "winter" {
                    "#B0C4DE"
                } else if v.height < -1.0 {
                    "#191970"
                } else {
                    "#4682B4"
                }
            }
            "stone" => {
                if v.moisture > 80.0 {
                    "#556B2F"
                } else if v.variation > 5.0 {
                    "#696969"
                } else {
                    "#808080"
                }
            }
            "sand" => {
                if season == "winter" {
                    "#FFFAFA"
                } else {
                    "#F4E4C1"
                }
            }
            "snow" => "#FFFAFA",
            _ => "#808080",
        };
        c.to_string()
    }

    pub fn update_season(&mut self, new_season: &str) {
        self.config.season = new_season.to_string();
        for v in &mut self.voxels {
            v.season = new_season.to_string();
            if new_season == "winter" && v.terrain_type == "grass" {
                v.height += 1.0;
            } else if new_season == "spring" && v.terrain_type == "grass" {
                v.height = js_max(0.0, v.height - 1.0);
            }
        }
    }

    pub fn update_moisture(&mut self, change: f64, area: Option<MoistureArea>) {
        for v in &mut self.voxels {
            if let Some(a) = area {
                let (dx, dy) = (v.x - a.x, v.y - a.y);
                if (dx * dx + dy * dy).sqrt() <= a.radius {
                    v.moisture = clamp100(v.moisture + change);
                }
            } else {
                v.moisture = clamp100(v.moisture + change);
            }
        }
    }

    pub fn get_terrain_voxel(&self, x: f64, y: f64) -> Option<&TerrainVoxel> {
        self.voxels.iter().find(|v| v.x == x && v.y == y)
    }

    pub fn is_farmable(&self, x: f64, y: f64) -> bool {
        self.get_terrain_voxel(x, y)
            .is_some_and(|v| v.terrain_type == "grass" || v.terrain_type == "dirt")
    }

    pub fn till_soil(&mut self, x: f64, y: f64) -> bool {
        if !self.is_farmable(x, y) {
            return false;
        }
        let Some(v) = self.voxels.iter_mut().find(|v| v.x == x && v.y == y) else {
            return false;
        };
        v.terrain_type = "dirt".to_string();
        v.moisture = js_min(100.0, v.moisture + 20.0);
        v.fertility = js_min(100.0, v.fertility + 10.0);
        true
    }

    pub fn water_terrain(&mut self, x: f64, y: f64, amount: f64) -> bool {
        let Some(v) = self.voxels.iter_mut().find(|v| v.x == x && v.y == y) else {
            return false;
        };
        v.moisture = js_min(100.0, v.moisture + amount);
        true
    }

    pub fn get_all_terrain_voxels(&self) -> Vec<TerrainVoxel> {
        self.voxels.clone()
    }

    pub fn get_terrain_stats(&self) -> TerrainStats {
        let mut dist: BTreeMap<String, usize> = BTreeMap::new();
        let (mut tm, mut tf) = (0.0, 0.0);
        for v in &self.voxels {
            *dist.entry(v.terrain_type.clone()).or_insert(0) += 1;
            tm += v.moisture;
            tf += v.fertility;
        }
        let n = self.voxels.len() as f64;
        TerrainStats {
            total_voxels: self.voxels.len(),
            terrain_distribution: dist,
            average_moisture: tm / n,
            average_fertility: tf / n,
        }
    }

    pub fn export_terrain(&self) -> Value {
        json!({"config": self.config, "voxels": self.voxels})
    }

    pub fn import_terrain(&mut self, config: TerrainConfig, voxels: Vec<TerrainVoxel>) {
        self.config = config;
        self.voxels = voxels;
    }

    pub fn dispose(&mut self) {
        self.voxels = Vec::new();
    }

    /// JSON dispatch by TS method name (args keyed by TS parameter names):
    /// `generateTerrain{width?}`, `getTerrainColor{voxel}`, `updateSeason{newSeason}`,
    /// `updateMoisture{change, area?}`, `getTerrainVoxel{x,y}`, `isFarmable{x,y}`, `tillSoil{x,y}`,
    /// `waterTerrain{x,y,amount}`, `getAllTerrainVoxels`, `getTerrainStats`, `exportTerrain`,
    /// `importTerrain{data:{config,voxels}}`, `dispose`.
    pub fn call(&mut self, func: &str, args: &Value, rng: &mut Rng) -> Result<Value, String> {
        let num = |k: &str| {
            args[k]
                .as_f64()
                .ok_or_else(|| format!("missing number '{k}'"))
        };
        let ser = |v: Result<Value, serde_json::Error>| v.map_err(|e| e.to_string());
        match func {
            "generateTerrain" => {
                self.generate_terrain(args["width"].as_f64().unwrap_or(0.0), rng);
                Ok(Value::Null)
            }
            "getTerrainColor" => {
                let v: TerrainVoxel =
                    serde_json::from_value(args["voxel"].clone()).map_err(|e| e.to_string())?;
                Ok(json!(self.get_terrain_color(&v)))
            }
            "updateSeason" => {
                let s = args["newSeason"].as_str().ok_or("missing 'newSeason'")?;
                self.update_season(s);
                Ok(Value::Null)
            }
            "updateMoisture" => {
                let area = if args["area"].is_null() {
                    None
                } else {
                    Some(serde_json::from_value(args["area"].clone()).map_err(|e| e.to_string())?)
                };
                self.update_moisture(num("change")?, area);
                Ok(Value::Null)
            }
            "getTerrainVoxel" => ser(serde_json::to_value(
                self.get_terrain_voxel(num("x")?, num("y")?),
            )),
            "isFarmable" => Ok(json!(self.is_farmable(num("x")?, num("y")?))),
            "tillSoil" => Ok(json!(self.till_soil(num("x")?, num("y")?))),
            "waterTerrain" => Ok(json!(self.water_terrain(
                num("x")?,
                num("y")?,
                num("amount")?
            ))),
            "getAllTerrainVoxels" => ser(serde_json::to_value(self.get_all_terrain_voxels())),
            "getTerrainStats" => ser(serde_json::to_value(self.get_terrain_stats())),
            "exportTerrain" => Ok(self.export_terrain()),
            "importTerrain" => {
                let d = &args["data"];
                let config =
                    serde_json::from_value(d["config"].clone()).map_err(|e| e.to_string())?;
                let voxels =
                    serde_json::from_value(d["voxels"].clone()).map_err(|e| e.to_string())?;
                self.import_terrain(config, voxels);
                Ok(Value::Null)
            }
            "dispose" => {
                self.dispose();
                Ok(Value::Null)
            }
            _ => Err(format!("unknown TerrainSystem function '{func}'")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(size: f64) -> TerrainConfig {
        TerrainConfig {
            tile_size: 32.0,
            voxel_height: 8.0,
            world_size: size,
            season: "spring".into(),
            moisture_map: vec![],
            fertility_map: vec![],
        }
    }

    #[test]
    fn generates_grid_and_consumes_one_random_per_voxel() {
        let mut rng = Rng::new(5);
        let t = TerrainSystem::new(cfg(6.0), &mut rng);
        assert_eq!(t.voxels.len(), 36);
        let mut check = Rng::new(5);
        for _ in 0..36 {
            check.next_f64();
        }
        assert_eq!(rng.next_f64(), check.next_f64());
        assert!(
            t.voxels
                .iter()
                .all(|v| v.variation >= 0.0 && v.variation < 10.0)
        );
    }

    #[test]
    fn till_water_and_season_rules() {
        let mut rng = Rng::new(1);
        let mut t = TerrainSystem::new(cfg(4.0), &mut rng);
        t.voxels[0].terrain_type = "grass".into();
        t.voxels[0].moisture = 90.0;
        t.voxels[0].height = 0.0;
        assert!(t.is_farmable(0.0, 0.0));
        assert!(t.till_soil(0.0, 0.0));
        assert_eq!(t.voxels[0].terrain_type, "dirt");
        assert_eq!(t.voxels[0].moisture, 100.0);
        assert!(!t.till_soil(99.0, 0.0));
        assert!(!t.water_terrain(99.0, 0.0, 5.0));
        t.voxels[1].terrain_type = "grass".into();
        t.voxels[1].height = 0.0;
        t.update_season("winter");
        assert_eq!(t.voxels[1].height, 1.0);
        t.update_season("spring");
        t.update_season("spring");
        assert_eq!(t.voxels[1].height, 0.0);
    }

    #[test]
    fn moisture_area_and_call_dispatch() {
        let mut rng = Rng::new(2);
        let mut t = TerrainSystem::new(cfg(5.0), &mut rng);
        t.update_moisture(
            1000.0,
            Some(MoistureArea {
                x: 0.0,
                y: 0.0,
                radius: 1.0,
            }),
        );
        let wet = t.voxels.iter().filter(|v| v.moisture == 100.0).count();
        assert!(wet >= 3);
        let s = t.call("getTerrainStats", &Value::Null, &mut rng).unwrap();
        assert_eq!(s["totalVoxels"], 25);
        assert!(t.call("nope", &Value::Null, &mut rng).is_err());
        t.dispose();
        assert!(t.get_terrain_stats().average_moisture.is_nan());
    }
}
