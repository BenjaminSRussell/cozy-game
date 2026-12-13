//! Port of the logic of `src/rendering/DecorationSystem.ts` (decoration state, placement, collecting, stats).
//!
//! TS constructor `new DecorationSystem()` == [`DecorationSystem::new`]`(&mut rng)` (generates the initial
//! decorations; `Math.random` -> `rng.next_f64()` in identical call order). `Date.now()` in
//! `collectFromDecoration` -> explicit `now_ms` argument. Config tables that no public method reads
//! (names, heights, fences, ...) are omitted; only the fields the logic uses are kept.
use crate::render_layer::OrdMap;
use crate::rng::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collectible {
    #[serde(rename = "type")]
    pub item_type: String,
    pub quantity: f64,
    pub respawn_time: f64,
    pub last_collected: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lighting {
    pub color: String,
    pub intensity: f64,
    pub radius: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Animation {
    #[serde(rename = "type")]
    pub anim_type: String,
    pub speed: f64,
    pub amplitude: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecorationVoxel {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub decoration_type: String,
    pub variant: String,
    pub season: String,
    pub size: f64,
    pub rotation: f64,
    pub interactive: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harvestable: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collectible: Option<Collectible>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lighting: Option<Lighting>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<Animation>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecorationStats {
    pub total_decorations: usize,
    pub type_distribution: BTreeMap<String, usize>,
    pub seasonal_distribution: BTreeMap<String, usize>,
    pub interactive_count: usize,
    pub harvestable_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CollectItem {
    #[serde(rename = "type")]
    pub item_type: String,
    pub quantity: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CollectResult {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<CollectItem>,
}

struct TreeCfg {
    kind: &'static str,
    /// spring, summer, autumn, winter, trunk
    colors: [&'static str; 5],
    /// (item type, respawn days)
    fruit: Option<(&'static str, f64)>,
}

struct FlowerCfg {
    kind: &'static str,
    first_color: &'static str,
    bloom_season: &'static str,
}

struct RockCfg {
    kind: &'static str,
    min: f64,
    max: f64,
    first_color: &'static str,
    minable: bool,
    /// (resource type, yield)
    resource: Option<(&'static str, f64)>,
}

/// Insertion order matches the TS `Map`s (it drives `Array.from(map.keys())[idx]` picks).
const TREES: [TreeCfg; 7] = [
    TreeCfg {
        kind: "oak",
        colors: ["#90EE90", "#228B22", "#FF8C00", "#8B4513", "#654321"],
        fruit: Some(("acorn", 7.0)),
    },
    TreeCfg {
        kind: "pine",
        colors: ["#0F5F0F", "#0F5F0F", "#0F5F0F", "#0F3F0F", "#4A4A4A"],
        fruit: None,
    },
    TreeCfg {
        kind: "birch",
        colors: ["#98FB98", "#90EE90", "#FFD700", "#F0F8FF", "#FFFFFF"],
        fruit: None,
    },
    TreeCfg {
        kind: "willow",
        colors: ["#ADFF2F", "#9ACD32", "#DAA520", "#8B7355", "#654321"],
        fruit: None,
    },
    TreeCfg {
        kind: "cherry",
        colors: ["#FFB6C1", "#228B22", "#FF8C00", "#8B4513", "#654321"],
        fruit: Some(("cherry", 5.0)),
    },
    TreeCfg {
        kind: "palm",
        colors: ["#228B22", "#228B22", "#228B22", "#228B22", "#8B4513"],
        fruit: None,
    },
    TreeCfg {
        kind: "fruit",
        colors: ["#FFB6C1", "#228B22", "#FF8C00", "#8B4513", "#654321"],
        fruit: Some(("apple", 3.0)),
    },
];

const FLOWERS: [FlowerCfg; 6] = [
    FlowerCfg {
        kind: "tulip",
        first_color: "#FF0000",
        bloom_season: "spring",
    },
    FlowerCfg {
        kind: "rose",
        first_color: "#FF0000",
        bloom_season: "summer",
    },
    FlowerCfg {
        kind: "sunflower",
        first_color: "#FFD700",
        bloom_season: "summer",
    },
    FlowerCfg {
        kind: "lavender",
        first_color: "#9370DB",
        bloom_season: "summer",
    },
    FlowerCfg {
        kind: "daisy",
        first_color: "#FFFFFF",
        bloom_season: "spring",
    },
    FlowerCfg {
        kind: "lily",
        first_color: "#FFFFFF",
        bloom_season: "summer",
    },
];

const ROCKS: [RockCfg; 4] = [
    RockCfg {
        kind: "pebble",
        min: 1.0,
        max: 1.0,
        first_color: "#808080",
        minable: false,
        resource: None,
    },
    RockCfg {
        kind: "boulder",
        min: 2.0,
        max: 3.0,
        first_color: "#696969",
        minable: true,
        resource: Some(("stone", 5.0)),
    },
    RockCfg {
        kind: "cliff",
        min: 3.0,
        max: 4.0,
        first_color: "#36454F",
        minable: true,
        resource: Some(("stone", 10.0)),
    },
    RockCfg {
        kind: "marble",
        min: 2.0,
        max: 3.0,
        first_color: "#F8F8FF",
        minable: true,
        resource: Some(("marble", 3.0)),
    },
];

/// (type, interactive)
const DECORATIONS: [(&str, bool); 4] = [
    ("bench", true),
    ("lamp", true),
    ("fountain", true),
    ("statue", false),
];

fn pick(rng: &mut Rng, len: usize) -> usize {
    (rng.next_f64() * len as f64).floor() as usize
}

#[derive(Debug, Clone)]
pub struct DecorationSystem {
    pub decorations: OrdMap<DecorationVoxel>,
    pub current_season: String,
}

impl DecorationSystem {
    /// `new DecorationSystem()`: initializes configs and generates 15% coverage of a 20x20 world.
    pub fn new(rng: &mut Rng) -> Self {
        let mut s = Self {
            decorations: OrdMap::new(),
            current_season: "spring".to_string(),
        };
        s.generate_initial_decorations(rng);
        s
    }

    fn generate_initial_decorations(&mut self, rng: &mut Rng) {
        let world_size = 20.0_f64;
        let count = (world_size * world_size * 0.15).floor() as usize;
        for _ in 0..count {
            let x = (rng.next_f64() * world_size).floor();
            let y = (rng.next_f64() * world_size).floor();
            let rand = rng.next_f64();
            if rand < 0.4 {
                let t = TREES[pick(rng, TREES.len())].kind;
                self.place_tree(x, y, t, rng);
            } else if rand < 0.7 {
                let t = FLOWERS[pick(rng, FLOWERS.len())].kind;
                self.place_flower(x, y, t, rng);
            } else if rand < 0.9 {
                let t = ROCKS[pick(rng, ROCKS.len())].kind;
                self.place_rock(x, y, t, rng);
            } else {
                let t = DECORATIONS[pick(rng, DECORATIONS.len())].0;
                self.place_decoration(x, y, t);
            }
        }
    }

    pub fn place_tree(&mut self, x: f64, y: f64, tree_type: &str, rng: &mut Rng) -> bool {
        let id = format!("tree_{}_{}", js_num(x), js_num(y));
        if self.decorations.contains(&id) {
            return false;
        }
        let Some(cfg) = TREES.iter().find(|t| t.kind == tree_type) else {
            return false;
        };
        let rotation = (rng.next_f64() * 4.0).floor() * 90.0;
        let collectible = cfg.fruit.map(|(item, respawn)| Collectible {
            item_type: item.to_string(),
            quantity: (rng.next_f64() * 3.0).floor() + 1.0,
            respawn_time: respawn,
            last_collected: 0.0,
        });
        self.decorations.set(
            id,
            DecorationVoxel {
                x,
                y,
                z: 0.0,
                decoration_type: "tree".into(),
                variant: tree_type.into(),
                season: self.current_season.clone(),
                size: 1.0,
                rotation,
                interactive: true,
                harvestable: Some(cfg.fruit.is_some()),
                collectible,
                lighting: None,
                animation: Some(Animation {
                    anim_type: "sway".into(),
                    speed: 0.5,
                    amplitude: 0.1,
                }),
            },
        );
        true
    }

    pub fn place_flower(&mut self, x: f64, y: f64, flower_type: &str, rng: &mut Rng) -> bool {
        let id = format!("flower_{}_{}", js_num(x), js_num(y));
        if self.decorations.contains(&id) {
            return false;
        }
        if !FLOWERS.iter().any(|f| f.kind == flower_type) {
            return false;
        }
        let rotation = (rng.next_f64() * 4.0).floor() * 90.0;
        self.decorations.set(
            id,
            DecorationVoxel {
                x,
                y,
                z: 0.0,
                decoration_type: "flower".into(),
                variant: flower_type.into(),
                season: self.current_season.clone(),
                size: 1.0,
                rotation,
                interactive: true,
                harvestable: None,
                collectible: None,
                lighting: None,
                animation: Some(Animation {
                    anim_type: "sway".into(),
                    speed: 0.8,
                    amplitude: 0.05,
                }),
            },
        );
        true
    }

    pub fn place_rock(&mut self, x: f64, y: f64, rock_type: &str, rng: &mut Rng) -> bool {
        let id = format!("rock_{}_{}", js_num(x), js_num(y));
        if self.decorations.contains(&id) {
            return false;
        }
        let Some(cfg) = ROCKS.iter().find(|r| r.kind == rock_type) else {
            return false;
        };
        let size = (rng.next_f64() * (cfg.max - cfg.min + 1.0)).floor() + cfg.min;
        let rotation = (rng.next_f64() * 4.0).floor() * 90.0;
        self.decorations.set(
            id,
            DecorationVoxel {
                x,
                y,
                z: 0.0,
                decoration_type: "rock".into(),
                variant: rock_type.into(),
                season: self.current_season.clone(),
                size,
                rotation,
                interactive: cfg.minable,
                harvestable: None,
                collectible: cfg.resource.map(|(t, y)| Collectible {
                    item_type: t.to_string(),
                    quantity: y,
                    respawn_time: -1.0,
                    last_collected: 0.0,
                }),
                lighting: None,
                animation: None,
            },
        );
        true
    }

    pub fn place_decoration(&mut self, x: f64, y: f64, decoration_type: &str) -> bool {
        let id = format!("decoration_{}_{}", js_num(x), js_num(y));
        if self.decorations.contains(&id) {
            return false;
        }
        let Some((_, interactive)) = DECORATIONS.iter().find(|d| d.0 == decoration_type) else {
            return false;
        };
        let lit = decoration_type == "lamp" || decoration_type == "fountain";
        self.decorations.set(
            id,
            DecorationVoxel {
                x,
                y,
                z: 0.0,
                decoration_type: decoration_type.into(),
                variant: "default".into(),
                season: self.current_season.clone(),
                size: 1.0,
                rotation: 0.0,
                interactive: *interactive,
                harvestable: None,
                collectible: None,
                lighting: lit.then(|| Lighting {
                    color: "#FFD700".into(),
                    intensity: 0.8,
                    radius: 3.0,
                }),
                animation: None,
            },
        );
        true
    }

    pub fn update_season(&mut self, new_season: &str) {
        self.current_season = new_season.to_string();
        for d in self.decorations.values_mut() {
            d.season = new_season.to_string();
        }
    }

    /// `collectFromDecoration(x, y)`; `now_ms` replaces `Date.now()`.
    pub fn collect_from_decoration(&mut self, x: f64, y: f64, now_ms: f64) -> CollectResult {
        let fail = CollectResult {
            success: false,
            item: None,
        };
        let Some(d) = self.decorations.values_mut().find(|d| d.x == x && d.y == y) else {
            return fail;
        };
        let Some(c) = d.collectible.as_mut() else {
            return fail;
        };
        if now_ms - c.last_collected < c.respawn_time * 24.0 * 60.0 * 60.0 * 1000.0 {
            return fail;
        }
        let item = CollectItem {
            item_type: c.item_type.clone(),
            quantity: c.quantity,
        };
        c.last_collected = now_ms;
        CollectResult {
            success: true,
            item: Some(item),
        }
    }

    pub fn get_decoration_at(&self, x: f64, y: f64) -> Option<&DecorationVoxel> {
        self.decorations.values().find(|d| d.x == x && d.y == y)
    }

    pub fn get_all_decorations(&self) -> Vec<DecorationVoxel> {
        self.decorations.values().cloned().collect()
    }

    /// `None` mirrors TS returning `undefined` (e.g. a season key missing from the tree colors).
    pub fn get_decoration_color(&self, d: &DecorationVoxel) -> Option<String> {
        let c = match d.decoration_type.as_str() {
            "tree" => match TREES.iter().find(|t| t.kind == d.variant) {
                None => "#228B22",
                Some(t) => match d.season.as_str() {
                    "spring" => t.colors[0],
                    "summer" => t.colors[1],
                    "autumn" => t.colors[2],
                    "winter" => t.colors[3],
                    "trunk" => t.colors[4],
                    _ => return None,
                },
            },
            "flower" => match FLOWERS.iter().find(|f| f.kind == d.variant) {
                None => "#FF69B4",
                Some(f) if f.bloom_season == d.season => f.first_color,
                Some(_) => "#90EE90",
            },
            "rock" => match ROCKS.iter().find(|r| r.kind == d.variant) {
                None => "#808080",
                Some(r) => r.first_color,
            },
            _ => "#8B4513",
        };
        Some(c.to_string())
    }

    pub fn get_decoration_stats(&self) -> DecorationStats {
        let mut s = DecorationStats {
            total_decorations: self.decorations.len(),
            type_distribution: BTreeMap::new(),
            seasonal_distribution: BTreeMap::new(),
            interactive_count: 0,
            harvestable_count: 0,
        };
        for d in self.decorations.values() {
            *s.type_distribution
                .entry(d.decoration_type.clone())
                .or_insert(0) += 1;
            *s.seasonal_distribution.entry(d.season.clone()).or_insert(0) += 1;
            if d.interactive {
                s.interactive_count += 1;
            }
            if d.harvestable == Some(true) {
                s.harvestable_count += 1;
            }
        }
        s
    }

    pub fn export_decorations(&self) -> Vec<DecorationVoxel> {
        self.get_all_decorations()
    }

    pub fn import_decorations(&mut self, decorations: Vec<DecorationVoxel>) {
        self.decorations.clear();
        for d in decorations {
            let id = format!("{}_{}_{}", d.decoration_type, js_num(d.x), js_num(d.y));
            self.decorations.set(id, d);
        }
    }

    pub fn dispose(&mut self) {
        self.decorations.clear();
    }

    /// JSON dispatch by TS method name (args keyed by TS parameter names): `placeTree{x,y,treeType}`,
    /// `placeFlower{x,y,flowerType}`, `placeRock{x,y,rockType}`, `placeDecoration{x,y,decorationType}`,
    /// `updateSeason{newSeason}`, `collectFromDecoration{x,y,nowMs}`, `getDecorationAt{x,y}`,
    /// `getAllDecorations`, `getDecorationColor{decoration}`, `getDecorationStats`, `exportDecorations`,
    /// `importDecorations{decorations}`, `dispose`.
    pub fn call(&mut self, func: &str, args: &Value, rng: &mut Rng) -> Result<Value, String> {
        let num = |k: &str| {
            args[k]
                .as_f64()
                .ok_or_else(|| format!("missing number '{k}'"))
        };
        let st = |k: &str| {
            args[k]
                .as_str()
                .ok_or_else(|| format!("missing string '{k}'"))
        };
        let ser = |v: Result<Value, serde_json::Error>| v.map_err(|e| e.to_string());
        match func {
            "placeTree" => Ok(json!(self.place_tree(
                num("x")?,
                num("y")?,
                st("treeType")?,
                rng
            ))),
            "placeFlower" => Ok(json!(self.place_flower(
                num("x")?,
                num("y")?,
                st("flowerType")?,
                rng
            ))),
            "placeRock" => Ok(json!(self.place_rock(
                num("x")?,
                num("y")?,
                st("rockType")?,
                rng
            ))),
            "placeDecoration" => Ok(json!(self.place_decoration(
                num("x")?,
                num("y")?,
                st("decorationType")?
            ))),
            "updateSeason" => {
                self.update_season(st("newSeason")?);
                Ok(Value::Null)
            }
            "collectFromDecoration" => ser(serde_json::to_value(self.collect_from_decoration(
                num("x")?,
                num("y")?,
                num("nowMs")?,
            ))),
            "getDecorationAt" => ser(serde_json::to_value(
                self.get_decoration_at(num("x")?, num("y")?),
            )),
            "getAllDecorations" => ser(serde_json::to_value(self.get_all_decorations())),
            "getDecorationColor" => {
                let d: DecorationVoxel = serde_json::from_value(args["decoration"].clone())
                    .map_err(|e| e.to_string())?;
                Ok(self
                    .get_decoration_color(&d)
                    .map_or(Value::Null, |c| json!(c)))
            }
            "getDecorationStats" => ser(serde_json::to_value(self.get_decoration_stats())),
            "exportDecorations" => ser(serde_json::to_value(self.export_decorations())),
            "importDecorations" => {
                let v = serde_json::from_value(args["decorations"].clone())
                    .map_err(|e| e.to_string())?;
                self.import_decorations(v);
                Ok(Value::Null)
            }
            "dispose" => {
                self.dispose();
                Ok(Value::Null)
            }
            _ => Err(format!("unknown DecorationSystem function '{func}'")),
        }
    }
}

/// JS template-literal formatting of a number (integers without `.0`).
fn js_num(n: f64) -> String {
    crate::js_fmt::num(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_generation_is_deterministic_and_bounded() {
        let a = DecorationSystem::new(&mut Rng::new(7));
        let b = DecorationSystem::new(&mut Rng::new(7));
        assert_eq!(a.get_all_decorations(), b.get_all_decorations());
        let n = a.decorations.len();
        assert!(n > 0 && n <= 60);
        assert!(a.decorations.values().all(|d| d.x < 20.0 && d.y < 20.0));
    }

    #[test]
    fn placement_collect_and_season() {
        let mut rng = Rng::new(3);
        let mut d = DecorationSystem::new(&mut rng);
        d.dispose();
        assert!(d.place_tree(1.0, 1.0, "oak", &mut rng));
        assert!(!d.place_tree(1.0, 1.0, "oak", &mut rng));
        assert!(!d.place_tree(2.0, 2.0, "nope", &mut rng));
        assert!(d.place_rock(2.0, 2.0, "boulder", &mut rng));
        assert!(d.place_decoration(3.0, 3.0, "lamp"));
        assert!(d.get_decoration_at(3.0, 3.0).unwrap().lighting.is_some());
        let r = d.collect_from_decoration(1.0, 1.0, 1e12);
        assert!(r.success);
        assert!(!d.collect_from_decoration(1.0, 1.0, 1e12 + 1000.0).success);
        assert!(d.collect_from_decoration(2.0, 2.0, 5.0).success);
        assert!(!d.collect_from_decoration(3.0, 3.0, 5.0).success);
        d.update_season("winter");
        let t = d.get_decoration_at(1.0, 1.0).unwrap().clone();
        assert_eq!(d.get_decoration_color(&t).as_deref(), Some("#8B4513"));
        let s = d.get_decoration_stats();
        assert_eq!(s.total_decorations, 3);
        assert_eq!(s.seasonal_distribution["winter"], 3);
        assert_eq!(s.harvestable_count, 1);
    }

    #[test]
    fn import_export_roundtrip_via_call() {
        let mut rng = Rng::new(9);
        let mut d = DecorationSystem::new(&mut rng);
        let out = d.call("exportDecorations", &Value::Null, &mut rng).unwrap();
        let mut e = DecorationSystem::new(&mut Rng::new(1));
        e.call(
            "importDecorations",
            &json!({"decorations": out.clone()}),
            &mut rng,
        )
        .unwrap();
        assert_eq!(
            e.call("exportDecorations", &Value::Null, &mut rng).unwrap(),
            out
        );
        assert!(d.call("zzz", &Value::Null, &mut rng).is_err());
    }
}
