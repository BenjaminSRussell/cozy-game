//! Port of the logic of `src/rendering/MiningSystem.ts` (ore deposits, mine entrances, cave generation,
//! mining rolls, stats, export/import). `Math.random` -> explicit `&mut Rng` in exactly the TS call order.
//!
//! Constructors: `MiningSystem::new(&mut rng)` == TS `new MiningSystem()` (loads ore configs, then
//! `generateInitialDeposits`, consuming rng); `MiningSystem::default()` == same configs but NO initial
//! deposits (no rng consumed), for tests / `importMiningData` flows.
//!
//! `call(func, args, rng)`: `args` is a JSON array of the positional TS arguments. Accepted `func`:
//! generateInitialDeposits, createOreDeposit(x,y,depth,oreType?), createMineEntrance(x,y,depth?),
//! mineOre(x,y,depth,toolPower?), getOreAt(x,y,depth), getSurfaceOres, getUndergroundOres,
//! getOreColor(ore), getOreGlowColor(ore), getMiningStats, exportMiningData, importMiningData(data), dispose.
//! Insertion order of JS `Map`/`Set` is preserved (observable through export/stats).
use crate::js_fmt;
use crate::math::lerp;
use crate::rng::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OreVoxel {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub ore_type: String,
    pub rarity: String,
    pub quantity: f64,
    pub durability: f64,
    pub max_durability: f64,
    pub depth: f64,
    pub discovered: bool,
    pub glow_intensity: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MineEntrance {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub depth: f64,
    pub width: f64,
    pub height: f64,
    pub discovered: bool,
    pub current_level: f64,
    pub total_levels: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaveTunnel {
    pub start_x: f64,
    pub start_y: f64,
    pub start_z: f64,
    pub end_x: f64,
    pub end_y: f64,
    pub end_z: f64,
    pub width: f64,
    pub height: f64,
    pub level: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaveRoom {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub level: f64,
    pub has_ore: bool,
    pub ore_types: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MineSupport {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    #[serde(rename = "type")]
    pub kind: String,
    pub strength: f64,
    #[serde(rename = "maxStrength")]
    pub max_strength: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MineRail {
    pub start_x: f64,
    pub start_y: f64,
    pub start_z: f64,
    pub end_x: f64,
    pub end_y: f64,
    pub end_z: f64,
    pub level: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaveDecoration {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    #[serde(rename = "type")]
    pub kind: String,
    pub color: String,
    pub size: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CaveSystem {
    pub tunnels: Vec<CaveTunnel>,
    pub rooms: Vec<CaveRoom>,
    pub supports: Vec<MineSupport>,
    pub rails: Vec<MineRail>,
    pub decorations: Vec<CaveDecoration>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MiningTool {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub level: f64,
    pub power: f64,
    pub durability: f64,
    pub max_durability: f64,
    pub efficiency: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub special_ability: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OreConfig {
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub rarity: String,
    pub base_value: f64,
    pub min_depth: f64,
    pub max_depth: f64,
    pub spawn_chance: f64,
    pub color: String,
    pub glow_color: String,
    pub hardness: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MineOreResult {
    pub success: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ore_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub experience: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub durability_loss: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MiningData {
    pub ores: Vec<OreVoxel>,
    pub mines: Vec<MineEntrance>,
    pub caves: Vec<CaveSystem>,
}

/// Insertion-ordered string-keyed map mirroring JS `Map` semantics (re-set keeps position, delete+set appends).
#[derive(Debug, Clone, PartialEq)]
struct OMap<T> {
    items: Vec<(String, T)>,
}

impl<T> Default for OMap<T> {
    fn default() -> Self {
        OMap { items: Vec::new() }
    }
}

impl<T> OMap<T> {
    fn get(&self, k: &str) -> Option<&T> {
        self.items.iter().find(|(key, _)| key == k).map(|(_, v)| v)
    }
    fn get_mut(&mut self, k: &str) -> Option<&mut T> {
        self.items
            .iter_mut()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v)
    }
    fn has(&self, k: &str) -> bool {
        self.get(k).is_some()
    }
    fn set(&mut self, k: String, v: T) {
        if let Some(slot) = self.get_mut(&k) {
            *slot = v;
        } else {
            self.items.push((k, v));
        }
    }
    fn delete(&mut self, k: &str) {
        self.items.retain(|(key, _)| key != k);
    }
    fn clear(&mut self) {
        self.items.clear();
    }
    fn values(&self) -> impl Iterator<Item = &T> {
        self.items.iter().map(|(_, v)| v)
    }
    fn len(&self) -> usize {
        self.items.len()
    }
}

#[derive(Debug, Clone)]
pub struct MiningSystem {
    ore_voxels: OMap<OreVoxel>,
    mine_entrances: OMap<MineEntrance>,
    cave_systems: OMap<CaveSystem>,
    player_tools: OMap<MiningTool>,
    ore_configs: Vec<OreConfig>,
    discovered_ores: Vec<String>,
}

#[allow(clippy::too_many_arguments)]
fn cfg(
    t: &str,
    name: &str,
    rarity: &str,
    base: f64,
    min: f64,
    max: f64,
    chance: f64,
    color: &str,
    glow: &str,
    hard: f64,
) -> OreConfig {
    OreConfig {
        kind: t.into(),
        name: name.into(),
        rarity: rarity.into(),
        base_value: base,
        min_depth: min,
        max_depth: max,
        spawn_chance: chance,
        color: color.into(),
        glow_color: glow.into(),
        hardness: hard,
    }
}

fn default_ore_configs() -> Vec<OreConfig> {
    vec![
        cfg(
            "copper", "Copper", "common", 25.0, 1.0, 3.0, 0.4, "#B87333", "#CD7F32", 1.0,
        ),
        cfg(
            "iron", "Iron", "common", 40.0, 2.0, 5.0, 0.35, "#434B4D", "#696969", 2.0,
        ),
        cfg(
            "silver", "Silver", "uncommon", 75.0, 3.0, 6.0, 0.2, "#C0C0C0", "#E5E5E5", 3.0,
        ),
        cfg(
            "gold", "Gold", "rare", 150.0, 5.0, 8.0, 0.1, "#FFD700", "#FFED4E", 4.0,
        ),
        cfg(
            "diamond",
            "Diamond",
            "legendary",
            500.0,
            7.0,
            10.0,
            0.03,
            "#B9F2FF",
            "#E0FFFF",
            8.0,
        ),
        cfg(
            "emerald", "Emerald", "rare", 200.0, 6.0, 9.0, 0.05, "#50C878", "#7FFFD4", 6.0,
        ),
        cfg(
            "ruby", "Ruby", "rare", 180.0, 5.0, 8.0, 0.06, "#E0115F", "#FF69B4", 5.0,
        ),
        cfg(
            "sapphire", "Sapphire", "rare", 160.0, 5.0, 8.0, 0.07, "#0F52BA", "#4169E1", 5.0,
        ),
    ]
}

fn ore_id(x: f64, y: f64, depth: f64) -> String {
    format!(
        "ore_{}_{}_{}",
        js_fmt::num(x),
        js_fmt::num(y),
        js_fmt::num(depth)
    )
}

fn glow_for(rarity: &str) -> f64 {
    match rarity {
        "legendary" => 1.0,
        "rare" => 0.7,
        "uncommon" => 0.4,
        _ => 0.1,
    }
}

impl Default for MiningSystem {
    /// Configs loaded, no deposits generated (no rng consumed).
    fn default() -> Self {
        MiningSystem {
            ore_voxels: OMap::default(),
            mine_entrances: OMap::default(),
            cave_systems: OMap::default(),
            player_tools: OMap::default(),
            ore_configs: default_ore_configs(),
            discovered_ores: Vec::new(),
        }
    }
}

impl MiningSystem {
    /// TS `new MiningSystem()`: configs then 40 random surface deposits.
    pub fn new(rng: &mut Rng) -> Self {
        let mut s = Self::default();
        s.generate_initial_deposits(rng);
        s
    }

    fn config(&self, t: &str) -> Option<&OreConfig> {
        self.ore_configs.iter().find(|c| c.kind == t)
    }

    pub fn generate_initial_deposits(&mut self, rng: &mut Rng) {
        let world_size = 20.0_f64;
        let count = (world_size * world_size * 0.1).floor() as usize;
        for _ in 0..count {
            let x = (rng.next_f64() * world_size).floor();
            let y = (rng.next_f64() * world_size).floor();
            let depth = (rng.next_f64() * 3.0).floor() + 1.0;
            self.create_ore_deposit(x, y, depth, None, rng);
        }
    }

    pub fn create_ore_deposit(
        &mut self,
        x: f64,
        y: f64,
        depth: f64,
        ore_type: Option<&str>,
        rng: &mut Rng,
    ) -> bool {
        let id = ore_id(x, y, depth);
        if self.ore_voxels.has(&id) {
            return false;
        }
        let selected = match ore_type {
            Some(t) if !t.is_empty() => t.to_string(),
            _ => self.select_ore_type(depth, rng),
        };
        let Some(config) = self.config(&selected) else {
            return false;
        };
        let rarity = config.rarity.clone();
        let ore = OreVoxel {
            x,
            y,
            z: -depth,
            ore_type: selected,
            quantity: (rng.next_f64() * 10.0).floor() + 5.0,
            durability: 100.0,
            max_durability: 100.0,
            depth,
            discovered: false,
            glow_intensity: glow_for(&rarity),
            rarity,
        };
        self.ore_voxels.set(id, ore);
        true
    }

    fn select_ore_type(&self, depth: f64, rng: &mut Rng) -> String {
        let avail: Vec<&OreConfig> = self
            .ore_configs
            .iter()
            .filter(|c| depth >= c.min_depth && depth <= c.max_depth)
            .collect();
        if avail.is_empty() {
            return "copper".into();
        }
        let total: f64 = avail.iter().fold(0.0, |s, c| s + c.spawn_chance);
        let mut random = rng.next_f64() * total;
        for c in &avail {
            random -= c.spawn_chance;
            if random <= 0.0 {
                return c.kind.clone();
            }
        }
        avail[0].kind.clone()
    }

    pub fn create_mine_entrance(&mut self, x: f64, y: f64, depth: f64, rng: &mut Rng) -> bool {
        let id = format!("mine_{}_{}", js_fmt::num(x), js_fmt::num(y));
        if self.mine_entrances.has(&id) {
            return false;
        }
        let entrance = MineEntrance {
            x,
            y,
            z: 0.0,
            depth,
            width: 2.0,
            height: 2.0,
            discovered: true,
            current_level: 1.0,
            total_levels: (depth / 2.0).ceil(),
        };
        self.mine_entrances.set(id.clone(), entrance.clone());
        self.generate_cave_system(&id, &entrance, rng);
        true
    }

    fn generate_cave_system(&mut self, mine_id: &str, e: &MineEntrance, rng: &mut Rng) {
        let mut cave = CaveSystem::default();
        let mut level = 1.0_f64;
        while level <= e.total_levels {
            let tunnel_length = (rng.next_f64() * 10.0).floor() + 5.0;
            let angle = rng.next_f64() * std::f64::consts::PI * 2.0;
            let tunnel = CaveTunnel {
                start_x: e.x,
                start_y: e.y,
                start_z: -level * 2.0,
                end_x: e.x + angle.cos() * tunnel_length,
                end_y: e.y + angle.sin() * tunnel_length,
                end_z: -level * 2.0,
                width: 2.0,
                height: 3.0,
                level,
            };
            cave.tunnels.push(tunnel.clone());
            let mut i = 0.0_f64;
            while i < tunnel_length {
                cave.supports.push(MineSupport {
                    x: e.x + angle.cos() * i,
                    y: e.y + angle.sin() * i,
                    z: -level * 2.0,
                    kind: if level <= 3.0 {
                        "wood"
                    } else if level <= 6.0 {
                        "stone"
                    } else {
                        "steel"
                    }
                    .into(),
                    strength: 100.0,
                    max_strength: 100.0,
                });
                i += 3.0;
            }
            self.generate_ore_in_tunnel(&tunnel, rng);
            level += 1.0;
        }
        let room_count = (e.total_levels / 2.0).floor() + 1.0;
        let mut i = 0.0;
        while i < room_count {
            cave.rooms.push(self.generate_cave_room(e, i + 1.0, rng));
            i += 1.0;
        }
        self.cave_systems.set(mine_id.to_string(), cave);
    }

    fn generate_ore_in_tunnel(&mut self, t: &CaveTunnel, rng: &mut Rng) {
        let ore_count = (rng.next_f64() * 3.0).floor() + 1.0;
        let mut i = 0.0;
        while i < ore_count {
            let progress = rng.next_f64();
            let x = lerp(t.start_x, t.end_x, progress);
            let y = lerp(t.start_y, t.end_y, progress);
            let depth = t.start_z.abs();
            let ore_type = self.select_ore_type(depth, rng);
            if let Some(config) = self.config(&ore_type).cloned()
                && rng.next_f64() < config.spawn_chance
            {
                let id = ore_id(x.floor(), y.floor(), depth);
                let ore = OreVoxel {
                    x: x.floor(),
                    y: y.floor(),
                    z: t.start_z,
                    ore_type,
                    quantity: (rng.next_f64() * 8.0).floor() + 3.0,
                    durability: 100.0,
                    max_durability: 100.0,
                    depth,
                    discovered: false,
                    glow_intensity: glow_for(&config.rarity),
                    rarity: config.rarity,
                };
                self.ore_voxels.set(id, ore);
            }
            i += 1.0;
        }
    }

    fn generate_cave_room(&self, e: &MineEntrance, level: f64, rng: &mut Rng) -> CaveRoom {
        let size = (rng.next_f64() * 3.0).floor() + 2.0;
        let x = e.x + (rng.next_f64() * 10.0).floor() - 5.0;
        let y = e.y + (rng.next_f64() * 10.0).floor() - 5.0;
        let has_ore = rng.next_f64() < 0.7;
        let mut room = CaveRoom {
            x,
            y,
            z: -level * 2.0,
            width: size,
            depth: size,
            height: 3.0,
            level,
            has_ore,
            ore_types: Vec::new(),
        };
        if room.has_ore {
            let n = (rng.next_f64() * 3.0).floor() + 1.0;
            let mut i = 0.0;
            while i < n {
                room.ore_types.push(self.select_ore_type(level * 2.0, rng));
                i += 1.0;
            }
        }
        room
    }

    pub fn mine_ore(
        &mut self,
        x: f64,
        y: f64,
        depth: f64,
        tool_power: f64,
        rng: &mut Rng,
    ) -> MineOreResult {
        let fail = MineOreResult {
            success: false,
            ore_type: None,
            quantity: None,
            value: None,
            experience: None,
            durability_loss: None,
        };
        let id = ore_id(x, y, depth);
        let Some(ore) = self.ore_voxels.get(&id) else {
            return fail;
        };
        let Some(config) = self.config(&ore.ore_type).cloned() else {
            return fail;
        };
        let mining_power = tool_power / config.hardness;
        let success_chance = (mining_power * 0.5).min(0.9);
        if rng.next_f64() > success_chance {
            return fail;
        }
        let damage = tool_power * 10.0;
        let ore = self.ore_voxels.get_mut(&id).unwrap();
        ore.durability -= damage;
        let depleted = ore.durability <= 0.0;
        let yield_mul = if depleted { 1.0 } else { 0.5 };
        let quantity = (ore.quantity * yield_mul).floor();
        let value = (config.base_value * quantity * if depleted { 1.0 } else { 0.5 }).floor();
        let experience = (config.hardness * 10.0 * yield_mul).floor();
        ore.discovered = true;
        let ot = ore.ore_type.clone();
        if !self.discovered_ores.contains(&ot) {
            self.discovered_ores.push(ot.clone());
        }
        if depleted {
            self.ore_voxels.delete(&id);
        }
        MineOreResult {
            success: true,
            ore_type: Some(ot),
            quantity: Some(quantity),
            value: Some(value),
            experience: Some(experience),
            durability_loss: Some(damage),
        }
    }

    pub fn get_ore_at(&self, x: f64, y: f64, depth: f64) -> Option<&OreVoxel> {
        self.ore_voxels.get(&ore_id(x, y, depth))
    }

    pub fn get_surface_ores(&self) -> Vec<&OreVoxel> {
        self.ore_voxels
            .values()
            .filter(|o| o.depth <= 3.0)
            .collect()
    }

    pub fn get_underground_ores(&self) -> Vec<&OreVoxel> {
        self.ore_voxels.values().filter(|o| o.depth > 3.0).collect()
    }

    pub fn get_ore_color(&self, ore: &OreVoxel) -> String {
        let Some(config) = self.config(&ore.ore_type) else {
            return "#808080".into();
        };
        if ore.durability < ore.max_durability * 0.3 {
            darken_color(&config.color, 0.4)
        } else if ore.durability < ore.max_durability * 0.6 {
            darken_color(&config.color, 0.2)
        } else {
            config.color.clone()
        }
    }

    pub fn get_ore_glow_color(&self, ore: &OreVoxel) -> String {
        match self.config(&ore.ore_type) {
            Some(c) if !c.glow_color.is_empty() => c.glow_color.clone(),
            _ => "#FFFFFF".into(),
        }
    }

    pub fn get_mining_stats(&self) -> Value {
        let mut dist = serde_json::Map::new();
        let mut total_value = 0.0_f64;
        for ore in self.ore_voxels.values() {
            let Some(config) = self.config(&ore.ore_type) else {
                continue;
            };
            let n = dist.get(&ore.rarity).and_then(Value::as_f64).unwrap_or(0.0) + 1.0;
            dist.insert(ore.rarity.clone(), json!(n));
            total_value += (config.base_value * ore.quantity).floor();
        }
        json!({
            "totalOres": self.ore_voxels.len(),
            "surfaceOres": self.get_surface_ores().len(),
            "undergroundOres": self.get_underground_ores().len(),
            "rarityDistribution": Value::Object(dist),
            "discoveredTypes": self.discovered_ores,
            "totalValue": total_value,
        })
    }

    pub fn export_mining_data(&self) -> MiningData {
        MiningData {
            ores: self.ore_voxels.values().cloned().collect(),
            mines: self.mine_entrances.values().cloned().collect(),
            caves: self.cave_systems.values().cloned().collect(),
        }
    }

    pub fn import_mining_data(&mut self, data: MiningData) {
        self.ore_voxels.clear();
        self.mine_entrances.clear();
        self.cave_systems.clear();
        for ore in data.ores {
            let id = ore_id(ore.x, ore.y, ore.depth);
            self.ore_voxels.set(id, ore);
        }
        for m in data.mines {
            let id = format!("mine_{}_{}", js_fmt::num(m.x), js_fmt::num(m.y));
            self.mine_entrances.set(id, m);
        }
        for (i, c) in data.caves.into_iter().enumerate() {
            self.cave_systems.set(format!("mine_{i}"), c);
        }
    }

    pub fn dispose(&mut self) {
        self.ore_voxels.clear();
        self.mine_entrances.clear();
        self.cave_systems.clear();
        self.player_tools.clear();
        self.discovered_ores.clear();
    }

    /// Full-state snapshot (every private map/set, insertion ordered) for parity tests.
    pub fn snapshot(&self) -> Value {
        json!({
            "ores": self.ore_voxels.items.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
            "mines": self.mine_entrances.items.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
            "caves": self.cave_systems.items.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
            "tools": self.player_tools.items.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
            "discovered": self.discovered_ores,
        })
    }

    /// Dispatcher for the wasm layer; see module docs for `args` convention.
    pub fn call(&mut self, func: &str, args: &Value, rng: &mut Rng) -> Result<Value, String> {
        let f = |i: usize| -> Result<f64, String> {
            args.get(i)
                .and_then(Value::as_f64)
                .ok_or_else(|| format!("{func}: arg {i} must be a number"))
        };
        let of = |i: usize| args.get(i).and_then(Value::as_f64);
        match func {
            "generateInitialDeposits" => {
                self.generate_initial_deposits(rng);
                Ok(Value::Null)
            }
            "createOreDeposit" => {
                let t = args.get(3).and_then(Value::as_str);
                Ok(json!(self.create_ore_deposit(f(0)?, f(1)?, f(2)?, t, rng)))
            }
            "createMineEntrance" => Ok(json!(self.create_mine_entrance(
                f(0)?,
                f(1)?,
                of(2).unwrap_or(5.0),
                rng
            ))),
            "mineOre" => {
                let r = self.mine_ore(f(0)?, f(1)?, f(2)?, of(3).unwrap_or(1.0), rng);
                serde_json::to_value(r).map_err(|e| e.to_string())
            }
            "getOreAt" => serde_json::to_value(self.get_ore_at(f(0)?, f(1)?, f(2)?))
                .map_err(|e| e.to_string()),
            "getSurfaceOres" => {
                serde_json::to_value(self.get_surface_ores()).map_err(|e| e.to_string())
            }
            "getUndergroundOres" => {
                serde_json::to_value(self.get_underground_ores()).map_err(|e| e.to_string())
            }
            "getOreColor" | "getOreGlowColor" => {
                let ore: OreVoxel =
                    serde_json::from_value(args.get(0).cloned().unwrap_or_default())
                        .map_err(|e| format!("{func}: {e}"))?;
                Ok(json!(if func == "getOreColor" {
                    self.get_ore_color(&ore)
                } else {
                    self.get_ore_glow_color(&ore)
                }))
            }
            "getMiningStats" => Ok(self.get_mining_stats()),
            "exportMiningData" => {
                serde_json::to_value(self.export_mining_data()).map_err(|e| e.to_string())
            }
            "importMiningData" => {
                let d: MiningData =
                    serde_json::from_value(args.get(0).cloned().unwrap_or_default())
                        .map_err(|e| format!("{func}: {e}"))?;
                self.import_mining_data(d);
                Ok(Value::Null)
            }
            "dispose" => {
                self.dispose();
                Ok(Value::Null)
            }
            "snapshot" => Ok(self.snapshot()),
            _ => Err(format!("MiningSystem: unknown func {func}")),
        }
    }
}

fn darken_color(color: &str, factor: f64) -> String {
    let hex = color.replace('#', "");
    let p = |a: usize| f64::from(u8::from_str_radix(&hex[a..a + 2], 16).unwrap_or(0));
    let c = |v: f64| (v * (1.0 - factor)).floor();
    format!("rgb({}, {}, {})", c(p(0)), c(p(2)), c(p(4)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_deposits_deterministic_and_bounded() {
        let a = MiningSystem::new(&mut Rng::new(7));
        let b = MiningSystem::new(&mut Rng::new(7));
        assert_eq!(a.snapshot(), b.snapshot());
        let n = a.ore_voxels.len();
        assert!(n > 0 && n <= 40);
        assert!(a.get_underground_ores().is_empty());
    }

    #[test]
    fn deposit_unknown_type_and_duplicates_rejected() {
        let mut m = MiningSystem::default();
        let mut r = Rng::new(1);
        assert!(!m.create_ore_deposit(1.0, 1.0, 1.0, Some("unobtainium"), &mut r));
        assert!(m.create_ore_deposit(1.0, 1.0, 1.0, Some("gold"), &mut r));
        assert!(!m.create_ore_deposit(1.0, 1.0, 1.0, Some("gold"), &mut r));
        assert_eq!(m.get_ore_at(1.0, 1.0, 1.0).unwrap().z, -1.0);
    }

    #[test]
    fn mine_ore_depletes_and_discovers() {
        let mut m = MiningSystem::default();
        let mut r = Rng::new(3);
        m.create_ore_deposit(0.0, 0.0, 1.0, Some("copper"), &mut r);
        let mut got = false;
        for _ in 0..50 {
            let res = m.mine_ore(0.0, 0.0, 1.0, 10.0, &mut r);
            if res.success {
                assert_eq!(res.durability_loss, Some(100.0));
                got = true;
                break;
            }
        }
        assert!(got);
        assert!(m.get_ore_at(0.0, 0.0, 1.0).is_none());
        assert_eq!(m.discovered_ores, vec!["copper".to_string()]);
        assert!(!m.mine_ore(0.0, 0.0, 1.0, 1.0, &mut r).success);
    }

    #[test]
    fn mine_entrance_builds_cave() {
        let mut m = MiningSystem::default();
        let mut r = Rng::new(9);
        assert!(m.create_mine_entrance(5.0, 5.0, 5.0, &mut r));
        assert!(!m.create_mine_entrance(5.0, 5.0, 5.0, &mut r));
        let d = m.export_mining_data();
        assert_eq!(d.mines[0].total_levels, 3.0);
        assert_eq!(d.caves[0].tunnels.len(), 3);
        assert_eq!(d.caves[0].rooms.len(), 2);
    }

    #[test]
    fn colors_and_import_roundtrip() {
        let mut m = MiningSystem::default();
        let mut r = Rng::new(2);
        m.create_ore_deposit(1.0, 2.0, 1.0, Some("copper"), &mut r);
        let mut ore = m.get_ore_at(1.0, 2.0, 1.0).unwrap().clone();
        assert_eq!(m.get_ore_color(&ore), "#B87333");
        ore.durability = 50.0;
        assert_eq!(m.get_ore_color(&ore), "rgb(147, 92, 40)");
        ore.durability = 10.0;
        assert_eq!(m.get_ore_color(&ore), "rgb(110, 69, 30)");
        assert_eq!(m.get_ore_glow_color(&ore), "#CD7F32");
        let d = m.export_mining_data();
        let mut m2 = MiningSystem::default();
        m2.import_mining_data(d.clone());
        assert_eq!(m2.export_mining_data(), d);
        let out = m2.call("getMiningStats", &json!([]), &mut r).unwrap();
        assert_eq!(out["totalOres"], 1);
    }
}
