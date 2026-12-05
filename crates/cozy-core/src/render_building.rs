//! Port of the logic of `src/rendering/BuildingSystem.ts` (isometric voxel `BuildingSystem`): config table,
//! placement, upgrades, interiors, customization, footprint queries, resources, stats, import/export.
//! `Date.now()`/`Math.random()` (furniture/decoration ids) -> explicit `now_ms` + `&mut Rng`.
//! `call(func, args, rng)`: `args` is a JSON object keyed by TS parameter names (`nowMs` for addFurniture/addDecoration).
use crate::js_fmt;
use crate::rng::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Footprint {
    pub width: f64,
    pub depth: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InteriorRoom {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub size: Footprint,
    pub furniture: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildingInterior {
    pub rooms: Vec<InteriorRoom>,
    pub decorations: Vec<Value>,
    pub furniture: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildingCustomization {
    pub primary_color: String,
    pub secondary_color: String,
    pub roof_color: String,
    pub door_color: String,
    pub window_style: String,
    pub has_chimney: bool,
    pub has_garden: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildingVoxel {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub building_type: String,
    pub level: f64,
    pub rotation: f64,
    pub unlocked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interior: Option<BuildingInterior>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub customization: Option<BuildingCustomization>,
    pub height: f64,
    pub footprint: Footprint,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BuildingFunction {
    #[serde(rename = "type")]
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capacity: Option<f64>,
    #[serde(rename = "housingCapacity", skip_serializing_if = "Option::is_none")]
    pub housing_capacity: Option<f64>,
    #[serde(rename = "processingSpeed", skip_serializing_if = "Option::is_none")]
    pub processing_speed: Option<f64>,
    #[serde(rename = "productionRate", skip_serializing_if = "Option::is_none")]
    pub production_rate: Option<f64>,
    #[serde(rename = "craftingRecipes", skip_serializing_if = "Option::is_none")]
    pub crafting_recipes: Option<Vec<&'static str>>,
}

fn f(kind: &'static str) -> BuildingFunction {
    BuildingFunction {
        kind,
        capacity: None,
        housing_capacity: None,
        processing_speed: None,
        production_rate: None,
        crafting_recipes: None,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Resources {
    pub wood: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stone: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gold: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildingConfig {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub name: &'static str,
    pub base_cost: f64,
    pub upgrade_costs: [f64; 2],
    pub max_level: f64,
    pub footprint: Footprint,
    pub heights: [f64; 3],
    /// primary, secondary, roof, door
    #[serde(serialize_with = "ser_colors")]
    pub colors: [&'static str; 4],
    pub functions: Vec<BuildingFunction>,
    pub interior_rooms: Vec<InteriorRoom>,
    pub resources: Resources,
}

fn ser_colors<S: serde::Serializer>(c: &[&'static str; 4], s: S) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeMap;
    let mut m = s.serialize_map(Some(4))?;
    for (k, v) in ["primary", "secondary", "roof", "door"].iter().zip(c) {
        m.serialize_entry(k, v)?;
    }
    m.end()
}

fn room(id: &str, kind: &str, w: f64, d: f64, furn: &[&str]) -> InteriorRoom {
    InteriorRoom {
        id: id.into(),
        kind: kind.into(),
        size: Footprint { width: w, depth: d },
        furniture: furn.iter().map(|s| s.to_string()).collect(),
    }
}

fn storage(c: f64) -> BuildingFunction {
    BuildingFunction {
        capacity: Some(c),
        ..f("storage")
    }
}
fn housing(c: f64) -> BuildingFunction {
    BuildingFunction {
        housing_capacity: Some(c),
        ..f("housing")
    }
}
fn production(r: f64) -> BuildingFunction {
    BuildingFunction {
        production_rate: Some(r),
        ..f("production")
    }
}
fn processing(kind: &'static str, s: f64) -> BuildingFunction {
    BuildingFunction {
        processing_speed: Some(s),
        ..f(kind)
    }
}
fn crafting(r: &[&'static str]) -> BuildingFunction {
    BuildingFunction {
        crafting_recipes: Some(r.to_vec()),
        ..f("crafting")
    }
}
fn res(wood: f64, stone: Option<f64>, gold: Option<f64>) -> Resources {
    Resources { wood, stone, gold }
}

#[allow(clippy::too_many_arguments)]
fn cfg(
    kind: &'static str,
    name: &'static str,
    base_cost: f64,
    upgrade_costs: [f64; 2],
    fp: (f64, f64),
    heights: [f64; 3],
    colors: [&'static str; 4],
    functions: Vec<BuildingFunction>,
    interior_rooms: Vec<InteriorRoom>,
    resources: Resources,
) -> BuildingConfig {
    BuildingConfig {
        kind,
        name,
        base_cost,
        upgrade_costs,
        max_level: 3.0,
        footprint: Footprint {
            width: fp.0,
            depth: fp.1,
        },
        heights,
        colors,
        functions,
        interior_rooms,
        resources,
    }
}

fn configs() -> Vec<BuildingConfig> {
    vec![
        cfg(
            "barn",
            "Barn",
            200.0,
            [500.0, 1000.0],
            (3.0, 3.0),
            [3.0, 4.0, 5.0],
            ["#8B4513", "#A0522D", "#654321", "#4A4A4A"],
            vec![storage(100.0), housing(10.0)],
            vec![room(
                "main_storage",
                "storage",
                3.0,
                3.0,
                &["cabinet", "cabinet", "workbench"],
            )],
            res(40.0, Some(20.0), None),
        ),
        cfg(
            "house",
            "House",
            300.0,
            [750.0, 1500.0],
            (2.0, 2.0),
            [4.0, 5.0, 6.0],
            ["#DEB887", "#F5DEB3", "#8B4513", "#654321"],
            vec![housing(4.0), crafting(&["basic_tools", "furniture"])],
            vec![
                room(
                    "living_room",
                    "living",
                    2.0,
                    2.0,
                    &["table", "chair", "chair"],
                ),
                room("bedroom", "bedroom", 1.0, 1.0, &["bed"]),
            ],
            res(50.0, Some(30.0), None),
        ),
        cfg(
            "shed",
            "Shed",
            150.0,
            [300.0, 600.0],
            (2.0, 2.0),
            [2.0, 3.0, 3.0],
            ["#8B6914", "#A0826D", "#654321", "#4A4A4A"],
            vec![storage(50.0), processing("workshop", 1.0)],
            vec![room(
                "workshop",
                "workshop",
                2.0,
                2.0,
                &["workbench", "cabinet"],
            )],
            res(25.0, Some(10.0), None),
        ),
        cfg(
            "greenhouse",
            "Greenhouse",
            400.0,
            [800.0, 1600.0],
            (4.0, 3.0),
            [3.0, 4.0, 5.0],
            ["#90EE90", "#98FB98", "#4682B4", "#4A4A4A"],
            vec![production(2.0), housing(5.0)],
            vec![room(
                "growing_area",
                "workshop",
                4.0,
                3.0,
                &["table", "table", "table"],
            )],
            res(60.0, Some(40.0), None),
        ),
        cfg(
            "windmill",
            "Windmill",
            500.0,
            [1000.0, 2000.0],
            (2.0, 2.0),
            [6.0, 8.0, 10.0],
            ["#F5DEB3", "#FFE4B5", "#8B4513", "#654321"],
            vec![processing("processing", 3.0), production(1.5)],
            vec![room("grinding_room", "workshop", 2.0, 2.0, &["workbench"])],
            res(80.0, Some(50.0), None),
        ),
        cfg(
            "well",
            "Well",
            100.0,
            [200.0, 400.0],
            (1.0, 1.0),
            [2.0, 3.0, 4.0],
            ["#808080", "#696969", "#8B4513", "#4A4A4A"],
            vec![production(5.0)],
            vec![],
            res(15.0, Some(25.0), None),
        ),
        cfg(
            "coop",
            "Chicken Coop",
            250.0,
            [500.0, 1000.0],
            (2.0, 2.0),
            [2.0, 2.0, 3.0],
            ["#DEB887", "#F5DEB3", "#8B4513", "#654321"],
            vec![housing(8.0), production(1.0)],
            vec![room("nesting_area", "storage", 2.0, 2.0, &[])],
            res(35.0, Some(15.0), None),
        ),
        cfg(
            "beehive",
            "Beehive",
            80.0,
            [160.0, 320.0],
            (1.0, 1.0),
            [1.0, 1.0, 2.0],
            ["#8B4513", "#A0522D", "#FFD700", "#4A4A4A"],
            vec![production(0.5)],
            vec![],
            res(10.0, None, None),
        ),
        cfg(
            "fence",
            "Fence",
            20.0,
            [40.0, 80.0],
            (1.0, 1.0),
            [2.0, 2.0, 3.0],
            ["#8B4513", "#A0522D", "#654321", "#4A4A4A"],
            vec![storage(5.0)],
            vec![],
            res(5.0, None, None),
        ),
        cfg(
            "tower",
            "Watch Tower",
            600.0,
            [1200.0, 2400.0],
            (2.0, 2.0),
            [8.0, 10.0, 12.0],
            ["#D3D3D3", "#A9A9A9", "#8B4513", "#654321"],
            vec![housing(2.0), crafting(&["tools", "weapons"])],
            vec![room(
                "observation_room",
                "living",
                2.0,
                2.0,
                &["table", "chair"],
            )],
            res(100.0, Some(80.0), None),
        ),
        cfg(
            "bridge",
            "Bridge",
            300.0,
            [600.0, 1200.0],
            (4.0, 2.0),
            [1.0, 1.0, 2.0],
            ["#8B4513", "#A0522D", "#654321", "#4A4A4A"],
            vec![storage(20.0)],
            vec![],
            res(70.0, Some(20.0), None),
        ),
        cfg(
            "market",
            "Market Stall",
            450.0,
            [900.0, 1800.0],
            (3.0, 3.0),
            [3.0, 4.0, 5.0],
            ["#FFD700", "#FFA500", "#FF6347", "#8B4513"],
            vec![crafting(&["food", "drinks"]), processing("trading", 2.0)],
            vec![room(
                "shop_area",
                "workshop",
                3.0,
                3.0,
                &["table", "table", "cabinet"],
            )],
            res(55.0, Some(25.0), Some(20.0)),
        ),
    ]
}

const RECIPES: [&str; 6] = [
    "basic_tools",
    "furniture",
    "fertilizer",
    "seeds",
    "processed_goods",
    "decorations",
];

#[derive(Debug, Clone)]
pub struct BuildingSystem {
    /// Insertion-ordered (JS `Map`): (id, building).
    buildings: Vec<(String, BuildingVoxel)>,
    configs: Vec<BuildingConfig>,
}

impl Default for BuildingSystem {
    fn default() -> Self {
        BuildingSystem::new()
    }
}

impl BuildingSystem {
    pub fn new() -> Self {
        BuildingSystem {
            buildings: Vec::new(),
            configs: configs(),
        }
    }

    pub fn available_recipes() -> &'static [&'static str] {
        &RECIPES
    }

    fn config(&self, t: &str) -> Option<&BuildingConfig> {
        self.configs.iter().find(|c| c.kind == t)
    }

    pub fn place_building(&mut self, x: f64, y: f64, building_type: &str, level: f64) -> bool {
        let id = format!("{building_type}_{}_{}", js_fmt::num(x), js_fmt::num(y));
        if self.buildings.iter().any(|(i, _)| *i == id) {
            return false;
        }
        let Some(cfg) = self.config(building_type) else {
            return false;
        };
        if level < 1.0 || level > cfg.max_level {
            return false;
        }
        let b = BuildingVoxel {
            x,
            y,
            z: 0.0,
            building_type: building_type.into(),
            level,
            rotation: 0.0,
            unlocked: true,
            height: heights_at(cfg, level),
            footprint: cfg.footprint,
            interior: generate_interior(cfg, level),
            customization: Some(BuildingCustomization {
                primary_color: cfg.colors[0].into(),
                secondary_color: cfg.colors[1].into(),
                roof_color: cfg.colors[2].into(),
                door_color: cfg.colors[3].into(),
                window_style: "rustic".into(),
                has_chimney: cfg.kind == "house" || cfg.kind == "windmill",
                has_garden: cfg.kind == "house",
            }),
        };
        self.buildings.push((id, b));
        true
    }

    /// Returns (success, cost, newLevel).
    pub fn upgrade_building(&mut self, x: f64, y: f64) -> Value {
        let Some(i) = self.find_building_at(x, y) else {
            return json!({"success": false});
        };
        let Some(cfg) = self.config(&self.buildings[i].1.building_type).cloned() else {
            return json!({"success": false});
        };
        let b = &mut self.buildings[i].1;
        if b.level >= cfg.max_level {
            return json!({"success": false});
        }
        let new_level = b.level + 1.0;
        let cost = cfg.upgrade_costs.get((new_level - 2.0) as usize).copied();
        b.level = new_level;
        b.height = heights_at(&cfg, new_level);
        b.interior = generate_interior(&cfg, new_level);
        json!({"success": true, "cost": cost, "newLevel": new_level})
    }

    pub fn customize_building(&mut self, x: f64, y: f64, patch: &Value) -> bool {
        let Some(i) = self.find_building_at(x, y) else {
            return false;
        };
        if let Some(c) = &self.buildings[i].1.customization {
            let mut v = serde_json::to_value(c).unwrap_or(Value::Null);
            if let (Some(m), Some(p)) = (v.as_object_mut(), patch.as_object()) {
                for (k, val) in p {
                    m.insert(k.clone(), val.clone());
                }
            }
            if let Ok(nc) = serde_json::from_value(v) {
                self.buildings[i].1.customization = Some(nc);
            }
        }
        true
    }

    /// `item` is the furniture without `id`; id = `furniture_{now}_{random}`.
    pub fn add_furniture(
        &mut self,
        x: f64,
        y: f64,
        item: &Value,
        now_ms: f64,
        rng: &mut Rng,
    ) -> bool {
        self.add_interior_item(x, y, item, now_ms, rng, true)
    }

    pub fn add_decoration(
        &mut self,
        x: f64,
        y: f64,
        item: &Value,
        now_ms: f64,
        rng: &mut Rng,
    ) -> bool {
        self.add_interior_item(x, y, item, now_ms, rng, false)
    }

    fn add_interior_item(
        &mut self,
        x: f64,
        y: f64,
        item: &Value,
        now_ms: f64,
        rng: &mut Rng,
        furniture: bool,
    ) -> bool {
        let Some(i) = self.find_building_at(x, y) else {
            return false;
        };
        let Some(interior) = &mut self.buildings[i].1.interior else {
            return false;
        };
        let prefix = if furniture { "furniture" } else { "decoration" };
        let id = format!(
            "{prefix}_{}_{}",
            js_fmt::num(now_ms),
            js_fmt::num(rng.next_f64())
        );
        let mut v = item.clone();
        if let Some(m) = v.as_object_mut() {
            m.insert("id".into(), json!(id));
        }
        if furniture {
            interior.furniture.push(v);
        } else {
            interior.decorations.push(v);
        }
        true
    }

    fn find_building_at(&self, x: f64, y: f64) -> Option<usize> {
        self.buildings.iter().position(|(_, b)| {
            x >= b.x && x < b.x + b.footprint.width && y >= b.y && y < b.y + b.footprint.depth
        })
    }

    pub fn get_building_at(&self, x: f64, y: f64) -> Option<&BuildingVoxel> {
        self.find_building_at(x, y).map(|i| &self.buildings[i].1)
    }

    pub fn get_all_buildings(&self) -> Vec<&BuildingVoxel> {
        self.buildings.iter().map(|(_, b)| b).collect()
    }

    pub fn get_building_color(&self, b: &BuildingVoxel, face: &str) -> String {
        let Some(cfg) = self.config(&b.building_type) else {
            return "#808080".into();
        };
        let pick = |custom: Option<&String>, base: &str| match custom {
            Some(c) if !c.is_empty() => c.clone(),
            _ => base.to_string(),
        };
        let c = b.customization.as_ref();
        match face {
            "primary" => pick(c.map(|c| &c.primary_color), cfg.colors[0]),
            "secondary" => pick(c.map(|c| &c.secondary_color), cfg.colors[1]),
            "roof" => pick(c.map(|c| &c.roof_color), cfg.colors[2]),
            "door" => pick(c.map(|c| &c.door_color), cfg.colors[3]),
            _ => cfg.colors[0].to_string(),
        }
    }

    pub fn get_building_footprint(&self, b: &BuildingVoxel) -> Vec<Value> {
        let mut out = Vec::new();
        let mut xi = 0.0;
        while xi < b.footprint.width {
            let mut yi = 0.0;
            while yi < b.footprint.depth {
                out.push(json!({"x": b.x + xi, "y": b.y + yi, "z": b.z}));
                yi += 1.0;
            }
            xi += 1.0;
        }
        out
    }

    pub fn is_position_blocked(&self, x: f64, y: f64) -> bool {
        self.find_building_at(x, y).is_some()
    }

    pub fn get_building_resources(&self, t: &str) -> Option<Resources> {
        self.config(t).map(|c| c.resources.clone())
    }

    pub fn get_resource_string(&self, t: &str) -> String {
        let Some(r) = self.get_building_resources(t) else {
            return "No resources required".into();
        };
        let mut parts = vec![format!("Wood: {}", js_fmt::num(r.wood))];
        if let Some(s) = r.stone.filter(|s| *s != 0.0) {
            parts.push(format!("Stone: {}", js_fmt::num(s)));
        }
        if let Some(g) = r.gold.filter(|g| *g != 0.0) {
            parts.push(format!("Gold: {}", js_fmt::num(g)));
        }
        parts.join(" | ")
    }

    pub fn can_afford_building(&self, t: &str, have: &Resources) -> bool {
        let Some(req) = self.get_building_resources(t) else {
            return false;
        };
        let wood = have.wood >= req.wood;
        let stone = req.stone.is_none_or(|s| s == 0.0)
            || have.stone.is_some_and(|h| h >= req.stone.unwrap_or(0.0));
        let gold = req.gold.is_none_or(|g| g == 0.0)
            || have.gold.is_some_and(|h| h >= req.gold.unwrap_or(0.0));
        wood && stone && gold
    }

    pub fn get_building_stats(&self) -> Value {
        let mut types: BTreeMap<String, f64> = BTreeMap::new();
        let mut levels: BTreeMap<String, f64> = BTreeMap::new();
        let (mut storage_total, mut housing_total) = (0.0, 0.0);
        for (_, b) in &self.buildings {
            let Some(cfg) = self.config(&b.building_type) else {
                continue;
            };
            *types.entry(b.building_type.clone()).or_insert(0.0) += 1.0;
            *levels
                .entry(format!("level_{}", js_fmt::num(b.level)))
                .or_insert(0.0) += 1.0;
            for func in &cfg.functions {
                let cap = |c: Option<f64>| c.filter(|c| *c != 0.0).unwrap_or(0.0);
                if func.kind == "storage" {
                    storage_total += cap(func.capacity) * b.level;
                } else if func.kind == "housing" {
                    housing_total += cap(func.housing_capacity) * b.level;
                }
            }
        }
        json!({
            "totalBuildings": self.buildings.len(),
            "typeDistribution": types,
            "levelDistribution": levels,
            "totalCapacity": {"storage": storage_total, "housing": housing_total},
        })
    }

    pub fn get_available_building_types(&self) -> &[BuildingConfig] {
        &self.configs
    }

    pub fn export_buildings(&self) -> Vec<BuildingVoxel> {
        self.buildings.iter().map(|(_, b)| b.clone()).collect()
    }

    pub fn import_buildings(&mut self, list: Vec<BuildingVoxel>) {
        self.buildings.clear();
        for b in list {
            let id = format!(
                "{}_{}_{}",
                b.building_type,
                js_fmt::num(b.x),
                js_fmt::num(b.y)
            );
            if let Some(slot) = self.buildings.iter_mut().find(|(i, _)| *i == id) {
                slot.1 = b;
            } else {
                self.buildings.push((id, b));
            }
        }
    }

    pub fn dispose(&mut self) {
        self.buildings.clear();
    }

    pub fn snapshot(&self) -> Value {
        json!({"buildings": self.export_buildings()})
    }

    /// Dispatcher used by cozy-wasm: `func` = TS method name, `args` = JSON object keyed by TS parameter names.
    pub fn call(&mut self, func: &str, args: &Value, rng: &mut Rng) -> Result<Value, String> {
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
        let now = || args["nowMs"].as_f64().unwrap_or(0.0);
        match func {
            "placeBuilding" => Ok(json!(self.place_building(
                num("x")?,
                num("y")?,
                &text("buildingType")?,
                args["level"].as_f64().unwrap_or(1.0)
            ))),
            "upgradeBuilding" => Ok(self.upgrade_building(num("x")?, num("y")?)),
            "customizeBuilding" => Ok(json!(self.customize_building(
                num("x")?,
                num("y")?,
                &args["customization"]
            ))),
            "addFurniture" => Ok(json!(self.add_furniture(
                num("x")?,
                num("y")?,
                &args["furniture"],
                now(),
                rng
            ))),
            "addDecoration" => Ok(json!(self.add_decoration(
                num("x")?,
                num("y")?,
                &args["decoration"],
                now(),
                rng
            ))),
            "getBuildingAt" => ser(serde_json::to_value(
                self.get_building_at(num("x")?, num("y")?),
            )),
            "getAllBuildings" | "exportBuildings" => {
                ser(serde_json::to_value(self.export_buildings()))
            }
            "getBuildingColor" => {
                let b: BuildingVoxel =
                    serde_json::from_value(args["building"].clone()).map_err(|e| e.to_string())?;
                Ok(json!(self.get_building_color(&b, &text("face")?)))
            }
            "getBuildingFootprint" => {
                let b: BuildingVoxel =
                    serde_json::from_value(args["building"].clone()).map_err(|e| e.to_string())?;
                Ok(json!(self.get_building_footprint(&b)))
            }
            "isPositionBlocked" => Ok(json!(self.is_position_blocked(num("x")?, num("y")?))),
            "getResourceString" => Ok(json!(self.get_resource_string(&text("buildingType")?))),
            "getBuildingResources" => ser(serde_json::to_value(
                self.get_building_resources(&text("buildingType")?),
            )),
            "canAffordBuilding" => {
                let r: Resources = serde_json::from_value(args["playerResources"].clone())
                    .map_err(|e| e.to_string())?;
                Ok(json!(self.can_afford_building(&text("buildingType")?, &r)))
            }
            "getBuildingStats" => Ok(self.get_building_stats()),
            "getAvailableBuildingTypes" => {
                ser(serde_json::to_value(self.get_available_building_types()))
            }
            "importBuildings" => {
                let v: Vec<BuildingVoxel> =
                    serde_json::from_value(args["buildings"].clone()).map_err(|e| e.to_string())?;
                self.import_buildings(v);
                Ok(Value::Null)
            }
            "dispose" => {
                self.dispose();
                Ok(Value::Null)
            }
            "snapshot" => Ok(self.snapshot()),
            _ => Err(format!("unknown function renderBuilding.{func}")),
        }
    }
}

fn heights_at(cfg: &BuildingConfig, level: f64) -> f64 {
    cfg.heights[(level - 1.0) as usize]
}

fn generate_interior(cfg: &BuildingConfig, level: f64) -> Option<BuildingInterior> {
    if cfg.interior_rooms.is_empty() {
        return None;
    }
    Some(BuildingInterior {
        rooms: cfg
            .interior_rooms
            .iter()
            .map(|r| InteriorRoom {
                id: format!("{}_{}", r.id, js_fmt::num(level)),
                ..r.clone()
            })
            .collect(),
        decorations: vec![],
        furniture: vec![],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_upgrade_and_query() {
        let mut b = BuildingSystem::new();
        assert!(b.place_building(2.0, 3.0, "house", 1.0));
        assert!(!b.place_building(2.0, 3.0, "house", 1.0));
        assert!(!b.place_building(0.0, 0.0, "castle", 1.0));
        assert!(!b.place_building(9.0, 9.0, "house", 4.0));
        assert!(b.is_position_blocked(3.0, 4.0));
        assert!(!b.is_position_blocked(4.0, 4.0));
        let r = b.upgrade_building(3.0, 3.0);
        assert_eq!(r["cost"], 750.0);
        assert_eq!(r["newLevel"], 2.0);
        b.upgrade_building(2.0, 3.0);
        assert_eq!(b.upgrade_building(2.0, 3.0)["success"], false);
        let h = b.get_building_at(2.0, 3.0).unwrap();
        assert_eq!(h.height, 6.0);
        assert_eq!(h.interior.as_ref().unwrap().rooms[0].id, "living_room_3");
        assert_eq!(b.get_building_stats()["totalCapacity"]["housing"], 12.0);
    }

    #[test]
    fn resources_and_footprint() {
        let b = BuildingSystem::new();
        assert_eq!(
            b.get_resource_string("market"),
            "Wood: 55 | Stone: 25 | Gold: 20"
        );
        assert_eq!(b.get_resource_string("beehive"), "Wood: 10");
        assert_eq!(b.get_resource_string("x"), "No resources required");
        let have = Resources {
            wood: 55.0,
            stone: Some(25.0),
            gold: None,
        };
        assert!(!b.can_afford_building("market", &have));
        assert!(b.can_afford_building("barn", &have));
    }

    #[test]
    fn furniture_ids_use_rng_and_time() {
        let mut b = BuildingSystem::new();
        b.place_building(0.0, 0.0, "barn", 1.0);
        let mut rng = Rng::new(1);
        assert!(b.add_furniture(0.0, 0.0, &json!({"type": "bed"}), 5.0, &mut rng));
        let id = b
            .get_building_at(0.0, 0.0)
            .unwrap()
            .interior
            .as_ref()
            .unwrap()
            .furniture[0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(id.starts_with("furniture_5_0."));
        b.place_building(8.0, 8.0, "fence", 1.0);
        assert!(!b.add_furniture(8.0, 8.0, &json!({}), 5.0, &mut rng));
    }
}
