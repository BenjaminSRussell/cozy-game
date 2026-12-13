//! Port of `src/systems/ResourceManager.ts`.
//! The TS class held a live `TimeSystem`; here every method that needs it takes `&TimeSystem`.
//! The daily rocks/fossils arrays were shared by reference with the time system (until `load()` detaches them
//! until the next `update()`); `detached_daily` models that exactly.
use crate::time_system::{FossilLocation, RockNode, TimeSystem};
use crate::types::{Season, Vector2D};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

type Rand<'a> = &'a mut dyn FnMut() -> f64;

const TREE_REGROWTH_TIME: f64 = 3.0 * 24.0 * 60.0 * 60.0 * 1000.0;
const FORAGEABLE_RESPAWN_TIME: f64 = 2.0 * 24.0 * 60.0 * 60.0 * 1000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceType {
    Rock,
    Fossil,
    Tree,
    FishingSpot,
    Forageable,
    Crop,
    Building,
}

/// Tree growth stage; serialized as its number 0..=4.
pub const TREE_SAPLING: u8 = 1;
pub const TREE_FULL_GROWN: u8 = 4;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeResource {
    pub id: String,
    pub position: Vector2D,
    pub resource_type: ResourceType,
    pub available: bool,
    pub last_harvested: f64,
    pub wood_type: String,
    pub growth_stage: u8,
    pub regrowth_time: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ActiveHours {
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FishingSpot {
    pub id: String,
    pub position: Vector2D,
    pub resource_type: ResourceType,
    pub available: bool,
    pub last_harvested: f64,
    pub fish_types: Vec<String>,
    pub active_hours: ActiveHours,
    pub weather_bonus: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForageableNode {
    pub id: String,
    pub position: Vector2D,
    pub resource_type: ResourceType,
    pub available: bool,
    pub last_harvested: f64,
    pub forageable_type: String,
    pub season: Season,
    pub rarity: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyResources {
    pub rocks: Vec<RockNode>,
    pub fossils: Vec<FossilLocation>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenewableResources {
    pub trees: Vec<TreeResource>,
    pub fishing_spots: Vec<FishingSpot>,
    pub forageables: Vec<ForageableNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerResources {
    pub crops: Vec<Value>,
    pub buildings: Vec<Value>,
}

/// Saved shape (`ResourceSystem`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceSystem {
    pub daily_resources: DailyResources,
    pub renewable_resources: RenewableResources,
    pub player_resources: PlayerResources,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeHarvest {
    pub success: bool,
    pub wood_type: String,
    pub quantity: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FishCatch {
    pub success: bool,
    pub fish_type: String,
    pub size: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForageResult {
    pub success: bool,
    #[serde(rename = "type")]
    pub kind: String,
    pub rarity: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceManager {
    pub renewable: RenewableResources,
    pub player: PlayerResources,
    /// `Some` after `load()` until the next `update()`; `None` means rocks/fossils are the time system's live arrays.
    pub detached_daily: Option<DailyResources>,
    /// Counted materials; keys are lowercase.
    pub resources: BTreeMap<String, f64>,
}

fn pick(len: usize, r: f64) -> usize {
    (r * len as f64).floor() as usize
}

fn generate_trees(rng: Rand) -> Vec<TreeResource> {
    let wood = ["oak", "pine", "birch", "fruit"];
    let count = (rng() * 6.0).floor() as i64 + 15;
    (0..count)
        .map(|i| {
            let x = rng() * 200.0;
            let y = rng() * 200.0;
            let w = wood[pick(wood.len(), rng())];
            TreeResource {
                id: format!("tree_{i}"),
                position: Vector2D { x, y },
                resource_type: ResourceType::Tree,
                available: true,
                last_harvested: 0.0,
                wood_type: w.into(),
                growth_stage: TREE_FULL_GROWN,
                regrowth_time: TREE_REGROWTH_TIME,
            }
        })
        .collect()
}

fn generate_fishing_spots(rng: Rand) -> Vec<FishingSpot> {
    let fish = ["bass", "trout", "salmon", "catfish", "tuna"];
    let count = (rng() * 5.0).floor() as i64 + 8;
    (0..count)
        .map(|i| {
            let x = rng() * 200.0;
            let y = rng() * 200.0;
            let n = ((rng() * 3.0).floor() as usize + 2).min(fish.len());
            FishingSpot {
                id: format!("fishing_{i}"),
                position: Vector2D { x, y },
                resource_type: ResourceType::FishingSpot,
                available: true,
                last_harvested: 0.0,
                fish_types: fish[..n].iter().map(|s| (*s).to_string()).collect(),
                active_hours: ActiveHours {
                    start: 6.0,
                    end: 18.0,
                },
                weather_bonus: vec!["sunny".into(), "cloudy".into()],
            }
        })
        .collect()
}

fn generate_forageables(rng: Rand) -> Vec<ForageableNode> {
    let types = ["berry", "mushroom", "flower", "herb"];
    let seasons = [
        Season::Spring,
        Season::Summer,
        Season::Autumn,
        Season::Winter,
    ];
    let rarities = ["common", "common", "uncommon", "rare"];
    let count = (rng() * 11.0).floor() as i64 + 20;
    (0..count)
        .map(|i| {
            let season = seasons[pick(4, rng())];
            let x = rng() * 200.0;
            let y = rng() * 200.0;
            let t = types[pick(4, rng())];
            let r = rarities[pick(4, rng())];
            ForageableNode {
                id: format!("forageable_{i}"),
                position: Vector2D { x, y },
                resource_type: ResourceType::Forageable,
                available: true,
                last_harvested: 0.0,
                forageable_type: t.into(),
                season,
                rarity: r.into(),
            }
        })
        .collect()
}

fn in_season(forageable_type: &str, current: Season) -> bool {
    let list: &[&str] = match current {
        Season::Spring => &["berry", "flower", "herb"],
        Season::Summer => &["berry", "herb"],
        Season::Autumn => &["mushroom", "berry"],
        Season::Winter => &["mushroom", "herb"],
    };
    list.contains(&forageable_type)
}

fn dist(p: Vector2D, c: Vector2D) -> f64 {
    ((p.x - c.x).powi(2) + (p.y - c.y).powi(2)).sqrt()
}

impl ResourceManager {
    /// Random order: trees, fishing spots, forageables.
    pub fn new(rng: Rand) -> Self {
        Self {
            renewable: RenewableResources {
                trees: generate_trees(rng),
                fishing_spots: generate_fishing_spots(rng),
                forageables: generate_forageables(rng),
            },
            player: PlayerResources {
                crops: vec![],
                buildings: vec![],
            },
            detached_daily: None,
            resources: BTreeMap::new(),
        }
    }

    fn daily<'a>(&'a self, time: &'a TimeSystem) -> (&'a [RockNode], &'a [FossilLocation]) {
        match &self.detached_daily {
            Some(d) => (&d.rocks, &d.fossils),
            None => (
                &time.daily_reset.rock_resources,
                &time.daily_reset.fossil_spots,
            ),
        }
    }

    pub fn update(&mut self, time: &TimeSystem, now_ms: f64) {
        for tree in &mut self.renewable.trees {
            if !tree.available
                && tree.last_harvested > 0.0
                && now_ms - tree.last_harvested >= tree.regrowth_time
            {
                tree.available = true;
                tree.growth_stage = TREE_FULL_GROWN;
                tree.last_harvested = 0.0;
            }
        }
        let season = time.current_time.season;
        for f in &mut self.renewable.forageables {
            let ok = in_season(&f.forageable_type, season);
            if !f.available && f.last_harvested > 0.0 && ok {
                if now_ms - f.last_harvested >= FORAGEABLE_RESPAWN_TIME {
                    f.available = true;
                    f.last_harvested = 0.0;
                }
            } else if !ok {
                f.available = false;
            }
        }
        let hour = (time.current_time.game_time / 60.0).floor();
        for s in &mut self.renewable.fishing_spots {
            s.available = hour >= s.active_hours.start && hour < s.active_hours.end;
        }
        self.detached_daily = None; // syncDailyResources
    }

    /// `Wood` and `wood` are the same resource.
    pub fn add_resource(&mut self, kind: &str, amount: f64) {
        *self.resources.entry(kind.to_lowercase()).or_insert(0.0) += amount;
    }

    pub fn get_resource(&self, kind: &str) -> f64 {
        self.resources
            .get(&kind.to_lowercase())
            .copied()
            .unwrap_or(0.0)
    }

    pub fn harvest_tree(&mut self, tree_id: &str, now_ms: f64) -> Option<TreeHarvest> {
        let tree = self.renewable.trees.iter_mut().find(|t| t.id == tree_id)?;
        if !tree.available || tree.growth_stage != TREE_FULL_GROWN {
            return None;
        }
        tree.available = false;
        tree.last_harvested = now_ms;
        tree.growth_stage = TREE_SAPLING;
        Some(TreeHarvest {
            success: true,
            wood_type: tree.wood_type.clone(),
            quantity: if tree.wood_type == "fruit" { 3.0 } else { 2.0 },
        })
    }

    /// Random order: fish type, size. (Fishing does not mark the spot unavailable.)
    pub fn fish(&self, spot_id: &str, rng: Rand) -> Option<FishCatch> {
        let spot = self
            .renewable
            .fishing_spots
            .iter()
            .find(|s| s.id == spot_id)?;
        if !spot.available {
            return None;
        }
        let fish_type = spot.fish_types[pick(spot.fish_types.len(), rng())].clone();
        let size = (rng() * 3.0).floor() + 1.0;
        Some(FishCatch {
            success: true,
            fish_type,
            size,
        })
    }

    pub fn forage(&mut self, id: &str, now_ms: f64) -> Option<ForageResult> {
        let f = self.renewable.forageables.iter_mut().find(|f| f.id == id)?;
        if !f.available {
            return None;
        }
        f.available = false;
        f.last_harvested = now_ms;
        Some(ForageResult {
            success: true,
            kind: f.forageable_type.clone(),
            rarity: f.rarity.clone(),
        })
    }

    /// JSON list of the available nodes of `kind` (empty for crop/building).
    pub fn get_available_resources(&self, time: &TimeSystem, kind: ResourceType) -> Vec<Value> {
        let (rocks, fossils) = self.daily(time);
        match kind {
            ResourceType::Rock => rocks
                .iter()
                .filter(|r| r.available)
                .map(|r| json!(r))
                .collect(),
            ResourceType::Fossil => fossils
                .iter()
                .filter(|r| r.available)
                .map(|r| json!(r))
                .collect(),
            ResourceType::Tree => self
                .renewable
                .trees
                .iter()
                .filter(|r| r.available)
                .map(|r| json!(r))
                .collect(),
            ResourceType::FishingSpot => self
                .renewable
                .fishing_spots
                .iter()
                .filter(|r| r.available)
                .map(|r| json!(r))
                .collect(),
            ResourceType::Forageable => self
                .renewable
                .forageables
                .iter()
                .filter(|r| r.available)
                .map(|r| json!(r))
                .collect(),
            _ => Vec::new(),
        }
    }

    pub fn get_resources_in_area(
        &self,
        time: &TimeSystem,
        center: Vector2D,
        radius: f64,
    ) -> Vec<Value> {
        let (rocks, fossils) = self.daily(time);
        let mut out = Vec::new();
        let mut push = |pos: Vector2D, v: Value| {
            if dist(pos, center) <= radius {
                out.push(v);
            }
        };
        for r in rocks {
            push(r.position, json!(r));
        }
        for r in fossils {
            push(r.position, json!(r));
        }
        for r in &self.renewable.trees {
            push(r.position, json!(r));
        }
        for r in &self.renewable.fishing_spots {
            push(r.position, json!(r));
        }
        for r in &self.renewable.forageables {
            push(r.position, json!(r));
        }
        out
    }

    pub fn get_resource_stats(&self, time: &TimeSystem) -> Value {
        let (rocks, fossils) = self.daily(time);
        json!({
            "dailyResources": {
                "rocks": rocks.iter().filter(|r| r.available).count(),
                "fossils": fossils.iter().filter(|r| r.available).count(),
            },
            "renewableResources": {
                "trees": self.renewable.trees.iter().filter(|r| r.available).count(),
                "fishingSpots": self.renewable.fishing_spots.iter().filter(|r| r.available).count(),
                "forageables": self.renewable.forageables.iter().filter(|r| r.available).count(),
            },
        })
    }

    pub fn save(&self, time: &TimeSystem) -> ResourceSystem {
        let (rocks, fossils) = self.daily(time);
        ResourceSystem {
            daily_resources: DailyResources {
                rocks: rocks.to_vec(),
                fossils: fossils.to_vec(),
            },
            renewable_resources: self.renewable.clone(),
            player_resources: self.player.clone(),
        }
    }

    pub fn load(&mut self, data: ResourceSystem) {
        self.detached_daily = Some(data.daily_resources);
        self.renewable = data.renewable_resources;
        self.player = data.player_resources;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    fn setup() -> (TimeSystem, ResourceManager) {
        let mut r = Rng::new(7);
        let t = TimeSystem::new(1_700_000_000_000.0, 0.0, 1_699_920_000_000.0, &mut || {
            r.next_f64()
        });
        let m = ResourceManager::new(&mut || r.next_f64());
        (t, m)
    }

    #[test]
    fn counts_are_case_insensitive() {
        let (_, mut m) = setup();
        assert_eq!(m.get_resource("Wood"), 0.0);
        m.add_resource("Wood", 5.0);
        assert_eq!(m.get_resource("wood"), 5.0);
        assert_eq!(m.get_resource("WOOD"), 5.0);
        assert_eq!(m.get_resource("stone"), 0.0);
        m.add_resource("iron", 3.0);
        assert_eq!(m.get_resource("Iron"), 3.0);
        m.add_resource("IRON", 1.0);
        assert_eq!(m.get_resource("iron"), 4.0);
        assert_eq!(m.get_resource("wood"), 5.0);
    }

    #[test]
    fn generation_ranges() {
        let (_, m) = setup();
        assert!((15..=20).contains(&m.renewable.trees.len()));
        assert!((8..=12).contains(&m.renewable.fishing_spots.len()));
        assert!((20..=30).contains(&m.renewable.forageables.len()));
        assert!(
            m.renewable
                .fishing_spots
                .iter()
                .all(|s| (2..=4).contains(&s.fish_types.len()))
        );
    }

    #[test]
    fn harvest_tree_regrows_after_three_days() {
        let (t, mut m) = setup();
        let id = m.renewable.trees[0].id.clone();
        let h = m.harvest_tree(&id, 1000.0).unwrap();
        assert!(h.quantity == 2.0 || h.quantity == 3.0);
        assert!(m.harvest_tree(&id, 1000.0).is_none());
        m.update(&t, 1000.0 + TREE_REGROWTH_TIME - 1.0);
        assert!(!m.renewable.trees[0].available);
        m.update(&t, 1000.0 + TREE_REGROWTH_TIME);
        assert!(m.renewable.trees[0].available);
        assert_eq!(m.renewable.trees[0].growth_stage, TREE_FULL_GROWN);
    }

    #[test]
    fn daily_resources_follow_time_system_until_load() {
        let (mut t, mut m) = setup();
        let before = m.get_resource_stats(&t)["dailyResources"]["rocks"]
            .as_u64()
            .unwrap();
        assert!(t.mine_rock("rock_0", 5.0));
        let after = m.get_resource_stats(&t)["dailyResources"]["rocks"]
            .as_u64()
            .unwrap();
        assert_eq!(after, before - 1);
        let saved = m.save(&t);
        assert_eq!(saved.daily_resources.rocks.len(), 6);
        m.load(saved);
        assert!(t.mine_rock("rock_1", 5.0));
        let detached = m.get_resource_stats(&t)["dailyResources"]["rocks"]
            .as_u64()
            .unwrap();
        assert_eq!(detached, after);
        m.update(&t, 0.0);
        assert_eq!(
            m.get_resource_stats(&t)["dailyResources"]["rocks"]
                .as_u64()
                .unwrap(),
            after - 1
        );
    }

    #[test]
    fn fish_and_forage() {
        let (t, mut m) = setup();
        let mut r = Rng::new(1);
        // fishing availability follows the clock hour
        m.update(&t, 0.0);
        let hour = (t.current_time.game_time / 60.0).floor();
        let open = (6.0..18.0).contains(&hour);
        let c = m.fish("fishing_0", &mut || r.next_f64());
        assert_eq!(c.is_some(), open);
        assert!(m.fish("nope", &mut || 0.5).is_none());
        let id = m
            .renewable
            .forageables
            .iter()
            .find(|f| f.available)
            .map(|f| f.id.clone());
        if let Some(id) = id {
            assert!(m.forage(&id, 10.0).is_some());
            assert!(m.forage(&id, 10.0).is_none());
        }
        assert!(m.get_available_resources(&t, ResourceType::Crop).is_empty());
    }
}
