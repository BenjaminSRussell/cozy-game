//! Port of `src/store/gameStore.ts` (the zustand store logic) as a Rust `GameState`.
//!
//! * Every zustand action is an [`Action`] variant handled by [`GameState::dispatch`], or the equivalent
//!   method (`create_new_game`, `add_item`, ...). Getters are [`Query`] variants / `get_*` methods.
//! * `Date.now()` is `GameState::now_ms` (the host sets it before calling); every `Math.random()` is one
//!   `rng.next_f64()` in the same order as the TS, so a seeded TS run and a seeded Rust run match.
//! * `console.log` / `showNotification` text is appended to `GameState::log` (the host drains it).
//! * Faithful quirks of the TS are kept on purpose (see `advance_time` and `update_crop_growth`):
//!   some inner `set` results were overwritten by the outer `set` in the original, so they have no effect.

use crate::crafting_inputs::{consume_crafting_inputs, has_crafting_inputs};
use crate::exhaustion::{EXHAUSTED_MESSAGE, player_is_exhausted};
use crate::js_fmt::num;
use crate::math::{js_max, js_min};
use crate::rng::Rng;
use crate::road_system::refresh_all_connections;
use crate::types::*;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

// ---------------------------------------------------------------------------------------------
// constants / tables
// ---------------------------------------------------------------------------------------------

pub fn default_settings() -> GameSettings {
    GameSettings {
        music_volume: 0.7,
        sfx_volume: 0.8,
        graphics_quality: GraphicsQuality::High,
        enable_offline_progress: true,
        privacy_mode: false,
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// `createTool(type, tier)`.
pub fn create_tool(tool_type: ToolType, tier: ToolTier) -> Tool {
    let base_durability = match tier {
        ToolTier::Wood => 50.0,
        ToolTier::Stone => 100.0,
        ToolTier::Iron => 250.0,
        ToolTier::Gold => 100.0,
        ToolTier::Diamond => 1000.0,
    };
    let efficiency = match tier {
        ToolTier::Wood => 1.0,
        ToolTier::Stone => 1.2,
        ToolTier::Iron => 1.5,
        ToolTier::Gold => 2.0,
        ToolTier::Diamond => 3.0,
    };
    let type_s = tool_type.as_str();
    let tier_s = tier.as_str();
    let spaced = type_s.replacen('_', " ", 1);
    Tool {
        id: format!("tool_{type_s}_{tier_s}"),
        name: format!("{} {}", capitalize(&tier_s), capitalize(&spaced)),
        kind: ItemType::Tool,
        quantity: 1.0,
        sell_value: 0.0,
        sprite_id: format!("tool_{type_s}_{tier_s}"),
        rarity: Rarity::Common,
        quality: None,
        tool_type,
        tier,
        durability: base_durability,
        max_durability: base_durability,
        efficiency,
    }
}

/// `CRAFTING_RECIPES`.
pub fn crafting_recipes() -> Vec<CraftingRecipe> {
    serde_json::from_value(json!([
        { "id": "upgrade_hoe_stone", "name": "Stone Hoe", "description": "Sturdier hoe for detailed work.",
          "inputs": { "wood": 25, "stone": 15 }, "output": { "type": "tool", "id": "hoe", "toolTier": "stone" },
          "type": "upgrade", "cost": 200, "requiredLevel": 2 },
        { "id": "upgrade_axe_stone", "name": "Stone Axe", "description": "Chops wood faster.",
          "inputs": { "wood": 30, "stone": 20 }, "output": { "type": "tool", "id": "axe", "toolTier": "stone" },
          "type": "upgrade", "cost": 200, "requiredLevel": 2 },
        { "id": "upgrade_pickaxe_stone", "name": "Stone Pickaxe", "description": "Mines ore with ease.",
          "inputs": { "wood": 20, "stone": 30 }, "output": { "type": "tool", "id": "pickaxe", "toolTier": "stone" },
          "type": "upgrade", "cost": 200, "requiredLevel": 2 },
        { "id": "upgrade_water_stone", "name": "Stone Can", "description": "Durable watering can.",
          "inputs": { "stone": 40 }, "output": { "type": "tool", "id": "watering_can", "toolTier": "stone" },
          "type": "upgrade", "cost": 200, "requiredLevel": 2 },
        { "id": "upgrade_hoe_iron", "name": "Iron Hoe", "description": "Professional farming tool.",
          "inputs": { "wood": 50, "iron": 10 }, "output": { "type": "tool", "id": "hoe", "toolTier": "iron" },
          "type": "upgrade", "cost": 1000, "requiredLevel": 5 },
        { "id": "craft_sprinkler_basic", "name": "Basic Sprinkler", "description": "Waters adjacent 4 tiles daily.",
          "inputs": { "copper": 5, "iron": 3 }, "output": { "type": "building", "id": "sprinkler_basic" },
          "type": "craft", "cost": 500, "requiredLevel": 3 },
        { "id": "craft_sprinkler_quality", "name": "Quality Sprinkler", "description": "Waters 8 surrounding tiles daily.",
          "inputs": { "iron": 5, "gold": 3 }, "output": { "type": "building", "id": "sprinkler_quality" },
          "type": "craft", "cost": 1500, "requiredLevel": 6 },
        { "id": "craft_preserves_jar", "name": "Preserves Jar", "description": "Turns fruit into jam and vegetables into pickles.",
          "inputs": { "wood": 50, "stone": 40, "iron": 8 }, "output": { "type": "building", "id": "preserves_jar" },
          "type": "craft", "cost": 1000, "requiredLevel": 4 },
        { "id": "craft_keg", "name": "Keg", "description": "Brews beverages from fruits and vegetables.",
          "inputs": { "wood": 30, "copper": 5, "iron": 1, "ore_iron": 1 }, "output": { "type": "building", "id": "keg" },
          "type": "craft", "cost": 2500, "requiredLevel": 8 },
        { "id": "craft_fertilizer_speed", "name": "Speed-Grow", "description": "Increases crop growth speed by 50%.",
          "inputs": { "wood": 20, "stone": 10 }, "output": { "type": "item", "id": "fertilizer_speed", "quantity": 5 },
          "type": "craft", "cost": 100, "requiredLevel": 2 },
        { "id": "craft_fertilizer_quality", "name": "Quality Fertilizer", "description": "Improves chance for higher quality crops.",
          "inputs": { "iron": 2, "stone": 20 }, "output": { "type": "item", "id": "fertilizer_quality", "quantity": 5 },
          "type": "craft", "cost": 150, "requiredLevel": 4 },
        { "id": "craft_fertilizer_water", "name": "Water Retaining Soil", "description": "Reduces water consumption by 50%.",
          "inputs": { "stone": 30 }, "output": { "type": "item", "id": "fertilizer_water", "quantity": 5 },
          "type": "craft", "cost": 80, "requiredLevel": 3 },
        { "id": "craft_garage", "name": "Garage", "description": "A cozy spot for your tractor. Protects it from the elements.",
          "inputs": { "wood": 100, "stone": 50, "iron": 10 }, "output": { "type": "building", "id": "garage" },
          "type": "craft", "cost": 5000, "requiredLevel": 2 }
    ]))
    .expect("static recipes are valid")
}

#[derive(Debug, Clone, Copy)]
struct HomeConfig {
    home_type: HomeType,
    required_level: f64,
    base_cost: f64,
    benefit_type: HomeBenefitType,
    benefit_value: f64,
    description: &'static str,
    tier: HomeTier,
    upgrade_costs: [f64; 2],
}

/// Same order as the TS `homeConfigs` object (matters for `getAvailableHomes`).
fn home_configs() -> [HomeConfig; 12] {
    use HomeBenefitType as B;
    use HomeTier as T;
    use HomeType as H;
    let c = |home_type,
             required_level,
             base_cost,
             benefit_type,
             benefit_value,
             description,
             tier,
             upgrade_costs| HomeConfig {
        home_type,
        required_level,
        base_cost,
        benefit_type,
        benefit_value,
        description,
        tier,
        upgrade_costs,
    };
    [
        c(
            H::Cottage,
            1.0,
            200.0,
            B::CropBoost,
            10.0,
            "Boosts crop growth speed by 10%",
            T::Starter,
            [300.0, 500.0],
        ),
        c(
            H::RanchHouse,
            1.0,
            250.0,
            B::AnimalBoost,
            15.0,
            "Increases animal product value by 15%",
            T::Starter,
            [350.0, 600.0],
        ),
        c(
            H::ForestCabin,
            2.0,
            300.0,
            B::TreeBoost,
            20.0,
            "Reduces tree regrowth time by 20%",
            T::Starter,
            [450.0, 750.0],
        ),
        c(
            H::VictorianHouse,
            6.0,
            800.0,
            B::CoinGen,
            50.0,
            "Generates 50 coins per day",
            T::MidTier,
            [1200.0, 2000.0],
        ),
        c(
            H::Farmhouse,
            8.0,
            1000.0,
            B::Storage,
            50.0,
            "Increases storage capacity by 50%",
            T::MidTier,
            [1500.0, 2500.0],
        ),
        c(
            H::LakeHouse,
            10.0,
            1200.0,
            B::Irrigation,
            25.0,
            "Reduces crop water needs by 25%",
            T::MidTier,
            [1800.0, 3000.0],
        ),
        c(
            H::Mansion,
            16.0,
            3000.0,
            B::CoinGen,
            200.0,
            "Generates 200 coins per day",
            T::Premium,
            [4500.0, 7500.0],
        ),
        c(
            H::TreehouseEstate,
            20.0,
            4000.0,
            B::Efficiency,
            30.0,
            "Boosts all nearby building efficiency by 30%",
            T::Premium,
            [6000.0, 10000.0],
        ),
        c(
            H::BeachVilla,
            25.0,
            5000.0,
            B::Tourism,
            100.0,
            "Attracts tourists for special events and bonuses",
            T::Premium,
            [7500.0, 12500.0],
        ),
        c(
            H::GreenhouseHome,
            30.0,
            6000.0,
            B::SeasonOverride,
            100.0,
            "Year-round growing regardless of season",
            T::Special,
            [9000.0, 15000.0],
        ),
        c(
            H::WindmillResidence,
            35.0,
            7000.0,
            B::EnergyGen,
            50.0,
            "Provides free energy for tools and equipment",
            T::Special,
            [10500.0, 17500.0],
        ),
        c(
            H::WizardTower,
            40.0,
            10000.0,
            B::MagicalBonuses,
            75.0,
            "Magical crop bonuses and weather protection",
            T::Special,
            [15000.0, 25000.0],
        ),
    ]
}

/// Crop id and seasons for seed packets that already exist.
fn seed_crop_data(seed_item_id: &str) -> Option<(&'static str, &'static [Season])> {
    use Season::*;
    match seed_item_id {
        "wheat_seeds" => Some(("wheat", &[Spring, Summer, Autumn])),
        "carrot_seeds" => Some(("carrot", &[Spring, Summer, Autumn])),
        "tomato_seeds" => Some(("tomato", &[Spring, Summer, Autumn])),
        "corn_seeds" => Some(("corn", &[Spring, Summer])),
        _ => None,
    }
}

fn is_tilled_soil(tile: &SoilTile) -> bool {
    let soil = tile.state.as_deref().or(tile.kind.as_deref());
    matches!(soil, Some("tilled_dry") | Some("tilled_wet"))
}

fn json_num(n: f64) -> Value {
    serde_json::Number::from_f64(n)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

/// Next vehicle id to issue: saved counter, then one past any `vehicle_<type>_<n>` already present.
fn read_next_vehicle_id(world: &GameWorld) -> f64 {
    let mut next = match world.next_vehicle_id {
        Some(n) if n.is_finite() => js_max(0.0, n),
        _ => 0.0,
    };
    for v in &world.vehicles {
        let rest =
            v.id.strip_prefix("vehicle_tractor_")
                .or_else(|| v.id.strip_prefix("vehicle_truck_"));
        if let Some(digits) = rest
            && !digits.is_empty()
            && digits.chars().all(|c| c.is_ascii_digit())
            && let Ok(n) = digits.parse::<f64>()
            && n + 1.0 > next
        {
            next = n + 1.0;
        }
    }
    next
}

fn next_shipped_today(world: &GameWorld, rows: Vec<ShippedTodayEntry>) -> Vec<ShippedTodayEntry> {
    let mut previous = world.shipped_today.clone();
    previous.extend(rows);
    previous
}

fn truthy_str(s: &Option<String>) -> bool {
    s.as_deref().is_some_and(|s| !s.is_empty())
}

// ---------------------------------------------------------------------------------------------
// actions / queries
// ---------------------------------------------------------------------------------------------

/// Every mutating store action. JSON shape: `{"type": "<actionName>", ...args}` (camelCase).
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Action {
    CreateNewGame {
        player_name: String,
    },
    LoadGame {
        world_id: String,
    },
    SaveGame,
    AdvanceTime {
        minutes: f64,
    },
    AdvanceSeason,
    AddItem {
        item: Item,
    },
    RemoveItem {
        item_id: String,
        #[serde(default)]
        quantity: Option<f64>,
    },
    CreateFarmPlot {
        position: Vector2D,
    },
    PlantCrop {
        plot_id: String,
        crop_type: String,
    },
    PlantSeed {
        tile_x: f64,
        tile_y: f64,
        seed_item_id: String,
    },
    HarvestCrop {
        plot_id: String,
    },
    WaterCrop {
        plot_id: String,
    },
    UpdateCropGrowth {
        delta_time: f64,
    },
    PlaceBuilding {
        building: Building,
    },
    RemoveBuilding {
        building_id: String,
    },
    CustomizeBuilding {
        building_id: String,
        #[serde(default)]
        customization: Option<Value>,
    },
    CreateOreDeposit {
        position: Vector2D,
        ore_type: String,
        depth: f64,
    },
    MineOre {
        deposit_id: String,
    },
    CreateWoodSource {
        position: Vector2D,
        tree_type: String,
    },
    HarvestWood {
        source_id: String,
    },
    AddExperience {
        amount: f64,
    },
    AddCoins {
        amount: f64,
    },
    UnlockFeature {
        feature_id: String,
    },
    PurchaseLandExpansion {
        expansion_id: String,
    },
    TriggerWeatherEvent {
        weather_type: WeatherType,
        severity: f64,
        center: Vector2D,
        radius: f64,
    },
    UpdateWeatherEvents {
        delta_time: f64,
    },
    BuildDam {
        dam: DamBuilding,
    },
    AdvanceNature,
    RemoveDam {
        dam_id: String,
    },
    ApplyWeatherDamage {
        weather_event: WeatherEvent,
    },
    PurchaseHome {
        home_type: HomeType,
        position: Vector3D,
    },
    UpgradeHome {
        home_id: String,
    },
    ClaimHomeBenefits {
        home_id: String,
    },
    RemoveHome {
        home_id: String,
    },
    SellHarvestableCrops {
        plot_ids: Vec<String>,
    },
    SellInventoryItem {
        item_id: String,
        quantity: f64,
    },
    UpdateMarketPrices,
    UpdateSettings {
        new_settings: Map<String, Value>,
    },
    CraftItem {
        recipe_id: String,
    },
    RepairTool {
        tool_type: ToolType,
    },
    ProcessItem {
        building_id: String,
        item_id: String,
    },
    CollectMachineOutput {
        building_id: String,
    },
    ApplyFertilizer {
        position: Vector2D,
        fertilizer_type: FertilizerType,
    },
    BuyAnimal {
        animal_type: AnimalKind,
        building_id: String,
    },
    CareForAnimal {
        animal_id: String,
        action: CareAction,
    },
    CollectAnimalProduct {
        animal_id: String,
    },
    SetPlayerAnimation {
        action: PlayerAction,
    },
    BuildRoad {
        position: Vector2D,
        #[serde(default)]
        grade: Option<RoadGrade>,
        #[serde(default)]
        lanes: Option<u8>,
    },
    UpgradeRoad {
        position: Vector2D,
    },
    SpawnVehicle {
        vehicle_type: VehicleType,
        position: Vector3D,
    },
    MountVehicle {
        vehicle_id: String,
    },
    DismountVehicle,
    Sleep {
        #[serde(default)]
        passed_out: Option<bool>,
    },
    SyncExhaustion,
    MovePlayer {
        position: Vector3D,
    },
    // ---- host-side controls (not zustand actions) ----
    /// Replace the whole world (what `useGameStore.setState({ world })` does in the TS tests / on load).
    SetWorld {
        world: Option<Box<GameWorld>>,
    },
    SetNextVehicleId {
        value: f64,
    },
    /// Set the `Date.now()` value used by following actions.
    SetNow {
        now_ms: f64,
    },
    /// Reseed the mulberry32 stream.
    SetSeed {
        seed: u32,
    },
    /// Shallow-merge `patch` into the world object (`setState({ world: { ...world, ...patch } })`).
    PatchWorld {
        patch: Map<String, Value>,
    },
    /// Shallow-merge `patch` into `world.player`.
    PatchPlayer {
        patch: Map<String, Value>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CareAction {
    Pet,
    Feed,
}

/// Read-only getters.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Query {
    GetCurrentHour,
    GetCurrentMinute,
    GetInventoryItem { item_id: String },
    GetAvailableLandExpansions,
    GetPurchasedLandExpansions,
    GetFloodProtection { position: Vector2D },
    GetAvailableHomes,
    GetOwnedHomes,
    GetTotalHomeBenefits,
    GetMarketPrices,
    GetSellableItems,
    CheckCanCraft { recipe_id: String },
    Snapshot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableHome {
    pub home_type: HomeType,
    pub required_level: f64,
    pub base_cost: f64,
    pub description: String,
    pub tier: HomeTier,
    pub benefit_type: HomeBenefitType,
    pub benefit_value: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeBenefits {
    pub crop_growth_bonus: f64,
    pub daily_coin_generation: f64,
    pub storage_bonus: f64,
    pub weather_protection: f64,
    pub irrigation_bonus: f64,
    pub efficiency_bonus: f64,
}

// ---------------------------------------------------------------------------------------------
// state
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct GameState {
    pub world: Option<GameWorld>,
    pub settings: GameSettings,
    /// Next suffix for `vehicle_<type>_<n>` ids.
    pub next_vehicle_id: f64,
    /// Stand-in for `Date.now()` (milliseconds).
    pub now_ms: f64,
    /// Stand-in for `Math.random()`.
    pub rng: Rng,
    /// `console.log` / `showNotification` messages, in order. The host drains these.
    pub log: Vec<String>,
}

impl Default for GameState {
    fn default() -> Self {
        GameState {
            world: None,
            settings: default_settings(),
            next_vehicle_id: 0.0,
            now_ms: 0.0,
            rng: Rng::default(),
            log: Vec::new(),
        }
    }
}

fn stamp_next_vehicle_id(world: &mut GameWorld, n: f64) {
    world.next_vehicle_id = Some(n);
}

fn create_initial_world(player_name: &str, now: f64) -> GameWorld {
    let le = |id: &str,
              name: &str,
              x: f64,
              y: f64,
              w: f64,
              h: f64,
              cost: f64,
              lvl: f64,
              kind,
              desc: &str| LandExpansion {
        id: id.into(),
        name: name.into(),
        position: Vector2D { x, y },
        size: Vector2D { x: w, y: h },
        cost,
        required_level: lvl,
        purchased: false,
        purchased_at: None,
        kind,
        description: desc.into(),
    };
    let land_expansions = vec![
        le(
            "expansion_1",
            "East Meadow",
            10.0,
            0.0,
            10.0,
            10.0,
            500.0,
            2.0,
            LandExpansionType::Grassland,
            "Fertile grassland perfect for crops",
        ),
        le(
            "expansion_2",
            "Forest Edge",
            0.0,
            10.0,
            10.0,
            10.0,
            750.0,
            3.0,
            LandExpansionType::Forest,
            "Wooded area with valuable timber",
        ),
        le(
            "expansion_3",
            "Riverfront",
            10.0,
            10.0,
            10.0,
            10.0,
            1000.0,
            4.0,
            LandExpansionType::Riverfront,
            "Waterfront property for irrigation",
        ),
        le(
            "expansion_4",
            "Hillside Plot",
            20.0,
            0.0,
            15.0,
            15.0,
            1500.0,
            5.0,
            LandExpansionType::Hillside,
            "Elevated land with scenic views",
        ),
    ];
    let mut tools = std::collections::BTreeMap::new();
    for t in [
        ToolType::Hoe,
        ToolType::WateringCan,
        ToolType::Axe,
        ToolType::Pickaxe,
        ToolType::Scythe,
    ] {
        tools.insert(t, create_tool(t, ToolTier::Wood));
    }
    let player = PlayerState {
        id: format!("player_{}", num(now)),
        name: player_name.into(),
        level: 1.0,
        experience: 0.0,
        coins: 3000.0,
        stamina: 100.0,
        max_stamina: 100.0,
        stamina_regen_rate: 0.0,
        is_exhausted: Some(false),
        play_time: 0.0,
        inventory: vec![Item::new(
            "item_hay_starting",
            "Hay",
            ItemType::Crop,
            50.0,
            5.0,
            "hay",
            Rarity::Common,
        )],
        tools,
        unlocks: Vec::new(),
        stats: PlayerStats {
            farming_level: 1.0,
            building_level: 1.0,
            digging_level: 1.0,
            total_play_time: 0.0,
        },
        animation: PlayerActionAnimation {
            action: PlayerAction::Idle,
            frame: 0.0,
            direction: 0.0,
            is_playing: false,
        },
        position: Vector3D {
            x: 50.0,
            y: 50.0,
            z: 1.0,
        },
        target_position: None,
        rotation: 0.0,
        mounted_vehicle_id: None,
    };
    let mut world = GameWorld {
        id: format!("world_{}", num(now)),
        created_at: now,
        last_played_at: now,
        season: Season::Spring,
        day_time: 360.0,
        total_days_played: 0.0,
        shipped_today: vec![],
        player,
        farm_plots: vec![],
        buildings: vec![Building {
            id: "starting_garage".into(),
            kind: "garage".into(),
            position: Vector3D {
                x: 55.0,
                y: 45.0,
                z: 0.0,
            },
            rotation: 0.0,
            unlocked: true,
            level: 1.0,
            sprite_id: "building_garage".into(),
            customization: None,
            automation_type: None,
            range: None,
            dimensions: None,
            machine_state: None,
            extra: Map::new(),
        }],
        home_buildings: vec![],
        roads: vec![],
        vehicles: vec![Vehicle {
            id: "starting_tractor".into(),
            kind: VehicleType::Tractor,
            position: Vector3D {
                x: 55.0,
                y: 45.0,
                z: 1.1,
            },
            rotation: 90.0,
            speed: 2.0,
            mounted_by: None,
            extra: Map::new(),
        }],
        ore_deposits: vec![],
        wood_sources: vec![],
        animals: vec![],
        tilled_land: vec![],
        expansions: vec![],
        grass_growth: Map::new(),
        land_expansions,
        map_size: Vector2D { x: 100.0, y: 100.0 },
        current_weather: WeatherType::Normal,
        active_weather_events: vec![],
        dam_buildings: vec![],
        last_weather_event_time: 0.0,
        next_vehicle_id: None,
        tiles: None,
        extra: Map::new(),
    };
    stamp_next_vehicle_id(&mut world, 0.0);
    world
}

/// Apply one tool swing. At 0 durability the matching inventory entry is removed and the break is logged.
fn consume_tool_durability(
    player: &mut PlayerState,
    tool: &Tool,
    cost: f64,
    log: &mut Vec<String>,
) {
    let durability = js_max(0.0, tool.durability - cost);
    let worn = Tool {
        durability,
        ..tool.clone()
    };
    if durability <= 0.0 {
        player.inventory.retain(|i| i.id != tool.id);
    } else {
        for item in &mut player.inventory {
            if item.id == tool.id {
                item.extra.insert("durability".into(), json_num(durability));
            }
        }
    }
    if durability <= 0.0 {
        log.push(format!("Your {} broke!", tool.name));
    }
    player.tools.insert(tool.tool_type, worn);
}

/// Heavy tool swings stop at empty stamina. True when the swing is refused.
/// Sets `isExhausted` the first time stamina is empty.
fn reject_exhausted_swing(world: &mut GameWorld, log: &mut Vec<String>) -> bool {
    if !player_is_exhausted(&world.player) {
        return false;
    }
    log.push(EXHAUSTED_MESSAGE.to_string());
    if world.player.is_exhausted != Some(true) {
        world.player.is_exhausted = Some(true);
    }
    true
}

fn add_or_stack(inventory: &mut Vec<Item>, item: Item, by: f64) {
    if let Some(existing) = inventory.iter_mut().find(|i| i.id == item.id) {
        existing.quantity += by;
    } else {
        inventory.push(item);
    }
}

/// Grass and tree growth for one day. Pure of the world; consumes RNG in the TS order.
fn nature_step(rng: &mut Rng, world: &GameWorld) -> (Map<String, Value>, Vec<WoodSource>) {
    let mut new_grass = world.grass_growth.clone();
    let growth_chance = 0.1;
    let falsy = |m: &Map<String, Value>, k: &str| {
        m.get(k)
            .and_then(Value::as_f64)
            .is_none_or(|v| v == 0.0 || v.is_nan())
    };
    for (key, level) in &world.grass_growth {
        let level = level.as_f64().unwrap_or(f64::NAN);
        if level > 0.5 && rng.next_f64() < growth_chance {
            let mut parts = key
                .split(',')
                .map(|p| p.trim().parse::<f64>().unwrap_or(f64::NAN));
            let x = parts.next().unwrap_or(f64::NAN);
            let y = parts.next().unwrap_or(f64::NAN);
            for (nx, ny) in [(x + 1.0, y), (x - 1.0, y), (x, y + 1.0), (x, y - 1.0)] {
                let n_key = format!("{},{}", num(nx), num(ny));
                if falsy(&new_grass, &n_key)
                    && nx >= 0.0
                    && nx < world.map_size.x
                    && ny >= 0.0
                    && ny < world.map_size.y
                {
                    new_grass.insert(n_key, json_num(0.1));
                }
            }
        }
        let cur = new_grass
            .get(key)
            .and_then(Value::as_f64)
            .unwrap_or(f64::NAN);
        if cur < 1.0 {
            new_grass.insert(key.clone(), json_num(js_min(1.0, cur + 0.1)));
        }
    }
    for _ in 0..5 {
        let rx = (rng.next_f64() * world.map_size.x).floor();
        let ry = (rng.next_f64() * world.map_size.y).floor();
        let r_key = format!("{},{}", num(rx), num(ry));
        if falsy(&new_grass, &r_key) {
            new_grass.insert(r_key, json_num(0.2));
        }
    }
    let woods = world
        .wood_sources
        .iter()
        .map(|tree| {
            if tree.health <= 0.0 {
                return tree.clone();
            }
            let mut stage = tree.fruit_stage.unwrap_or(0.0);
            let mut count = tree.fruit_count.unwrap_or(0.0);
            if rng.next_f64() < 0.3 {
                if stage < 3.0 {
                    stage += 1.0;
                } else {
                    count = js_min(5.0, count + 1.0);
                }
            }
            WoodSource {
                fruit_stage: Some(stage),
                fruit_count: Some(count),
                fruit_type: Some("apple".into()),
                ..tree.clone()
            }
        })
        .collect();
    (new_grass, woods)
}

impl GameState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Full store snapshot (`world`, `settings`, `nextVehicleId`) as JSON, `unlocks` as an array.
    pub fn snapshot(&self) -> Value {
        json!({
            "world": self.world,
            "settings": self.settings,
            "nextVehicleId": self.next_vehicle_id,
        })
    }

    /// Shallow-merge a JSON patch into the world (or the player). Invalid results are ignored.
    pub fn patch_world(&mut self, patch: Map<String, Value>, player: bool) {
        let Some(world) = self.world.as_ref() else {
            return;
        };
        let Ok(Value::Object(mut obj)) = serde_json::to_value(world) else {
            return;
        };
        let target = if player {
            match obj.get_mut("player") {
                Some(Value::Object(p)) => p,
                _ => return,
            }
        } else {
            &mut obj
        };
        for (k, v) in patch {
            if v.is_null() {
                target.remove(&k);
            } else {
                target.insert(k, v);
            }
        }
        if let Ok(next) = serde_json::from_value::<GameWorld>(Value::Object(obj)) {
            self.world = Some(next);
        }
    }

    /// Drain and return the log lines produced since the last call.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    fn notify(&mut self, message: &str) {
        self.log.push(message.to_string());
    }

    // ------------------------------------------------------------------ dispatch

    /// Run one action. The returned JSON is the action's result (`removeItem` -> bool,
    /// `sellInventoryItem` / `sellHarvestableCrops` -> number, otherwise `null`).
    pub fn dispatch(&mut self, action: Action) -> Value {
        use Action::*;
        match action {
            CreateNewGame { player_name } => self.create_new_game(&player_name),
            LoadGame { world_id } => self.load_game(&world_id),
            SaveGame => self.save_game(),
            AdvanceTime { minutes } => self.advance_time(minutes),
            AdvanceSeason => self.advance_season(),
            AddItem { item } => self.add_item(item),
            RemoveItem { item_id, quantity } => {
                return Value::Bool(self.remove_item(&item_id, quantity.unwrap_or(1.0)));
            }
            CreateFarmPlot { position } => self.create_farm_plot(position),
            PlantCrop { plot_id, crop_type } => self.plant_crop(&plot_id, &crop_type),
            PlantSeed {
                tile_x,
                tile_y,
                seed_item_id,
            } => self.plant_seed(tile_x, tile_y, &seed_item_id),
            HarvestCrop { plot_id } => self.harvest_crop(&plot_id),
            WaterCrop { plot_id } => self.water_crop(&plot_id),
            UpdateCropGrowth { delta_time } => self.update_crop_growth(delta_time),
            PlaceBuilding { building } => self.place_building(building),
            RemoveBuilding { building_id } => self.remove_building(&building_id),
            CustomizeBuilding {
                building_id,
                customization,
            } => self.customize_building(&building_id, customization),
            CreateOreDeposit {
                position,
                ore_type,
                depth,
            } => self.create_ore_deposit(position, &ore_type, depth),
            MineOre { deposit_id } => self.mine_ore(&deposit_id),
            CreateWoodSource {
                position,
                tree_type,
            } => self.create_wood_source(position, &tree_type),
            HarvestWood { source_id } => self.harvest_wood(&source_id),
            AddExperience { amount } => self.add_experience(amount),
            AddCoins { amount } => self.add_coins(amount),
            UnlockFeature { feature_id } => self.unlock_feature(&feature_id),
            PurchaseLandExpansion { expansion_id } => self.purchase_land_expansion(&expansion_id),
            TriggerWeatherEvent {
                weather_type,
                severity,
                center,
                radius,
            } => self.trigger_weather_event(weather_type, severity, center, radius),
            UpdateWeatherEvents { delta_time } => self.update_weather_events(delta_time),
            BuildDam { dam } => self.build_dam(dam),
            AdvanceNature => self.advance_nature(),
            RemoveDam { dam_id } => self.remove_dam(&dam_id),
            ApplyWeatherDamage { weather_event } => self.apply_weather_damage(&weather_event),
            PurchaseHome {
                home_type,
                position,
            } => self.purchase_home(home_type, position),
            UpgradeHome { home_id } => self.upgrade_home(&home_id),
            ClaimHomeBenefits { home_id } => self.claim_home_benefits(&home_id),
            RemoveHome { home_id } => self.remove_home(&home_id),
            SellHarvestableCrops { plot_ids } => {
                return json_num(self.sell_harvestable_crops(&plot_ids));
            }
            SellInventoryItem { item_id, quantity } => {
                return json_num(self.sell_inventory_item(&item_id, quantity));
            }
            UpdateMarketPrices => {}
            UpdateSettings { new_settings } => self.update_settings(new_settings),
            CraftItem { recipe_id } => self.craft_item(&recipe_id),
            RepairTool { tool_type } => self.repair_tool(tool_type),
            ProcessItem {
                building_id,
                item_id,
            } => self.process_item(&building_id, &item_id),
            CollectMachineOutput { building_id } => self.collect_machine_output(&building_id),
            ApplyFertilizer {
                position,
                fertilizer_type,
            } => self.apply_fertilizer(position, fertilizer_type),
            BuyAnimal {
                animal_type,
                building_id,
            } => self.buy_animal(animal_type, &building_id),
            CareForAnimal { animal_id, action } => self.care_for_animal(&animal_id, action),
            CollectAnimalProduct { animal_id } => self.collect_animal_product(&animal_id),
            SetPlayerAnimation { action } => self.set_player_animation(action),
            BuildRoad {
                position,
                grade,
                lanes,
            } => self.build_road(
                position,
                grade.unwrap_or(RoadGrade::Gravel),
                lanes.unwrap_or(1),
            ),
            UpgradeRoad { position } => self.upgrade_road(position),
            SpawnVehicle {
                vehicle_type,
                position,
            } => self.spawn_vehicle(vehicle_type, position),
            MountVehicle { vehicle_id } => self.mount_vehicle(&vehicle_id),
            DismountVehicle => self.dismount_vehicle(),
            Sleep { passed_out } => self.sleep(passed_out.unwrap_or(false)),
            SyncExhaustion => self.sync_exhaustion(),
            MovePlayer { position } => self.move_player(position),
            SetWorld { world } => self.world = world.map(|w| *w),
            SetNextVehicleId { value } => self.next_vehicle_id = value,
            SetNow { now_ms } => self.now_ms = now_ms,
            SetSeed { seed } => self.rng = Rng::new(seed),
            PatchWorld { patch } => self.patch_world(patch, false),
            PatchPlayer { patch } => self.patch_world(patch, true),
        }
        Value::Null
    }

    /// Run a getter.
    pub fn query(&self, q: Query) -> Value {
        use Query::*;
        match q {
            GetCurrentHour => json_num(self.get_current_hour()),
            GetCurrentMinute => json_num(self.get_current_minute()),
            GetInventoryItem { item_id } => json!(self.get_inventory_item(&item_id)),
            GetAvailableLandExpansions => json!(self.get_available_land_expansions()),
            GetPurchasedLandExpansions => json!(self.get_purchased_land_expansions()),
            GetFloodProtection { position } => json_num(self.get_flood_protection(position)),
            GetAvailableHomes => json!(self.get_available_homes()),
            GetOwnedHomes => json!(self.get_owned_homes()),
            GetTotalHomeBenefits => json!(self.get_total_home_benefits()),
            GetMarketPrices => self.get_market_prices(),
            GetSellableItems => self.get_sellable_items(),
            CheckCanCraft { recipe_id } => Value::Bool(self.check_can_craft(&recipe_id)),
            Snapshot => self.snapshot(),
        }
    }

    // ------------------------------------------------------------------ world actions

    pub fn create_new_game(&mut self, player_name: &str) {
        self.world = Some(create_initial_world(player_name, self.now_ms));
        self.next_vehicle_id = 0.0;
    }

    /// Placeholder in the TS too: loading is driven by PersistenceManager from App.tsx (use `SetWorld`).
    pub fn load_game(&mut self, _world_id: &str) {
        self.world = None;
    }

    pub fn save_game(&mut self) {
        let now = self.now_ms;
        let Some(world) = self.world.as_mut() else {
            return;
        };
        world.last_played_at = now;
        let counter = js_max(self.next_vehicle_id, read_next_vehicle_id(world));
        stamp_next_vehicle_id(world, counter);
        self.next_vehicle_id = counter;
    }

    // ------------------------------------------------------------------ time

    pub fn advance_time(&mut self, minutes: f64) {
        let Self { world, rng, .. } = self;
        let Some(w) = world.as_ref() else { return };

        let new_day_time = (w.day_time + minutes) % 1440.0;
        let days_advanced = ((w.day_time + minutes) / 1440.0).floor();
        let mut u = w.clone();
        u.day_time = new_day_time;

        let new_days_played = w.total_days_played + days_advanced;
        if new_days_played > w.total_days_played {
            u.total_days_played = new_days_played;
            u.shipped_today = vec![];
            // NEW DAY: get().advanceNature() runs (consuming RNG) but the outer set() then overwrites the
            // world with `u`, which never saw the nature result. Keep the RNG draws, drop the result.
            let _ = nature_step(rng, w);
            for a in &mut u.animals {
                a.has_product = false;
                a.hunger = js_max(0.0, a.hunger - 20.0);
            }
        }

        // RUN AUTOMATION - sprinklers water crops
        let mut watered: Vec<String> = Vec::new();
        for sprinkler in u.buildings.iter().filter(|b| b.automation_type.is_some()) {
            let at = sprinkler.automation_type;
            let range = if at == Some(AutomationType::SprinklerBasic)
                || at == Some(AutomationType::SprinklerQuality)
            {
                1.0
            } else {
                2.0
            };
            let cross = at == Some(AutomationType::SprinklerBasic);
            for plot in &u.farm_plots {
                let dx = (plot.position.x - sprinkler.position.x).abs();
                let dy = (plot.position.y - sprinkler.position.y).abs();
                let in_range = if cross {
                    (dx == 0.0 && dy <= range) || (dy == 0.0 && dx <= range)
                } else {
                    dx <= range && dy <= range
                };
                if in_range && plot.crop_ref().is_some() {
                    watered.push(plot.id.clone());
                }
            }
        }

        for plot in &mut u.farm_plots {
            let Some(crop) = plot.crop_ref().cloned() else {
                continue;
            };
            let health_decay = 0.05;
            let speed_factor = if plot.fertilizer_type == Some(FertilizerType::Speed) {
                1.5
            } else {
                1.0
            };
            let water_retain = if plot.fertilizer_type == Some(FertilizerType::Water) {
                0.5
            } else {
                1.0
            };
            let was_watered = watered.contains(&plot.id);
            let new_water = if was_watered {
                100.0
            } else {
                js_max(
                    0.0,
                    crop.water_level - (10.0 * days_advanced * water_retain),
                )
            };
            let stage = if crop.health < 30.0 {
                CropStage::Dead.value()
            } else if new_water < 20.0 {
                crop.stage
            } else {
                js_min(
                    CropStage::Harvestable.value(),
                    crop.stage + (0.1 * days_advanced * speed_factor),
                )
            };
            plot.extra
                .insert("watered".into(), Value::Bool(was_watered));
            plot.crop = Some(Some(Crop {
                health: js_max(0.0, crop.health - health_decay * days_advanced),
                water_level: new_water,
                stage,
                ..crop
            }));
        }

        // machine processing
        for b in &mut u.buildings {
            let Some(ms) = b.machine_state.as_mut() else {
                continue;
            };
            if !truthy_str(&ms.processing_item_id) || ms.is_finished == Some(true) {
                continue;
            }
            let duration = ms
                .duration
                .filter(|d| *d != 0.0 && !d.is_nan())
                .unwrap_or(0.0);
            let remaining = duration - minutes;
            if remaining <= 0.0 {
                ms.duration = Some(0.0);
                ms.is_finished = Some(true);
            } else {
                ms.duration = Some(remaining);
            }
        }

        // animals
        let buildings = u.buildings.clone();
        for animal in &mut u.animals {
            animal.hunger = js_max(0.0, animal.hunger - (20.0 / 1440.0) * minutes);
            if let Some(building) = buildings.iter().find(|b| b.id == animal.building_id)
                && rng.next_f64() < 0.05 * (minutes / 10.0)
            {
                let dx = (rng.next_f64() - 0.5) * 4.0;
                let dy = (rng.next_f64() - 0.5) * 4.0;
                animal.position = Vector2D {
                    x: js_max(
                        building.position.x - 3.0,
                        js_min(building.position.x + 3.0, animal.position.x + dx),
                    ),
                    y: js_max(
                        building.position.y - 3.0,
                        js_min(building.position.y + 3.0, animal.position.y + dy),
                    ),
                };
                animal.rotation = if dx > 0.0 { 0.0 } else { 180.0 };
            }
            if days_advanced > 0.0 && animal.hunger > 20.0 && !animal.has_product {
                let chance = 0.4 + (animal.affection / 2000.0);
                if rng.next_f64() < chance {
                    animal.has_product = true;
                }
            }
        }

        *world = Some(u);
    }

    pub fn advance_season(&mut self) {
        let Some(w) = self.world.as_mut() else { return };
        w.season = match w.season {
            Season::Spring => Season::Summer,
            Season::Summer => Season::Autumn,
            Season::Autumn => Season::Winter,
            Season::Winter => Season::Spring,
        };
    }

    pub fn get_current_hour(&self) -> f64 {
        self.world
            .as_ref()
            .map_or(0.0, |w| (w.day_time / 60.0).floor())
    }

    pub fn get_current_minute(&self) -> f64 {
        self.world.as_ref().map_or(0.0, |w| w.day_time % 60.0)
    }

    // ------------------------------------------------------------------ inventory

    pub fn add_item(&mut self, item: Item) {
        let Some(w) = self.world.as_mut() else { return };
        let inv = &mut w.player.inventory;
        match inv.iter_mut().find(|e| e.id == item.id) {
            Some(existing) => existing.quantity += item.quantity,
            None => inv.push(item),
        }
    }

    pub fn remove_item(&mut self, item_id: &str, quantity: f64) -> bool {
        let Some(w) = self.world.as_mut() else {
            return false;
        };
        let inv = &mut w.player.inventory;
        let Some(index) = inv.iter().position(|e| e.id == item_id) else {
            return false;
        };
        let have = inv[index].quantity;
        if have < quantity {
            return false;
        }
        if have == quantity {
            inv.remove(index);
        } else {
            inv[index].quantity -= quantity;
        }
        true
    }

    pub fn get_inventory_item(&self, item_id: &str) -> Option<Item> {
        self.world
            .as_ref()?
            .player
            .inventory
            .iter()
            .find(|i| i.id == item_id)
            .cloned()
    }

    // ------------------------------------------------------------------ farming

    pub fn create_farm_plot(&mut self, position: Vector2D) {
        let now = self.now_ms;
        let Self { world, log, .. } = self;
        let Some(w) = world.as_mut() else { return };
        if reject_exhausted_swing(w, log) {
            return;
        }
        let Some(hoe) = w.player.tools.get(&ToolType::Hoe).cloned() else {
            log.push("No hoe equipped!".into());
            return;
        };
        if hoe.durability <= 0.0 {
            return;
        }
        consume_tool_durability(&mut w.player, &hoe, 1.0, log);
        w.farm_plots.push(FarmPlot {
            id: format!("plot_{}", num(now)),
            position,
            size: Vector2D { x: 1.0, y: 1.0 },
            tilled: true,
            tilled_at: Some(now),
            fertilizer_type: None,
            crop: None,
            extra: Map::new(),
        });
    }

    pub fn plant_crop(&mut self, plot_id: &str, crop_type: &str) {
        let now = self.now_ms;
        let dead = CropStage::Dead.value();
        let Self { world, log, .. } = self;
        let Some(w) = world.as_mut() else { return };
        if let Some(plot) = w.farm_plots.iter().find(|p| p.id == plot_id)
            && plot.crop_ref().is_some_and(|c| c.stage != dead)
        {
            log.push("This plot already has a crop!".into());
            return;
        }
        for plot in &mut w.farm_plots {
            if plot.id != plot_id {
                continue;
            }
            if plot.crop_ref().is_some_and(|c| c.stage != dead) {
                continue;
            }
            plot.crop = Some(Some(Crop {
                id: format!("crop_{}", num(now)),
                kind: crop_type.into(),
                stage: CropStage::Seed.value(),
                position: plot.position,
                planted_time: now,
                harvested_quantity: None,
                water_level: 100.0,
                health: 100.0,
                quality_preference: None,
                fertilizer_type: None,
                current_days_grown: None,
                fertilizer: None,
            }));
        }
    }

    pub fn plant_seed(&mut self, tile_x: f64, tile_y: f64, seed_item_id: &str) {
        let now = self.now_ms;
        let Some(world) = self.world.as_ref() else {
            return;
        };
        let Some(tiles) = world.tiles.as_ref() else {
            return;
        };
        let Some(tile) = tiles
            .iter()
            .find(|t| t.position.x == tile_x && t.position.y == tile_y)
        else {
            return;
        };
        if !is_tilled_soil(tile) || tile.crop.as_ref().is_some_and(|c| c.is_some()) {
            return;
        }
        let season = world.season;
        let Some((crop_type, seasons)) = seed_crop_data(seed_item_id) else {
            return;
        };
        if !seasons.contains(&season) {
            self.notify("Cannot plant in this season!");
            return;
        }
        let fertilizer = tile.fertilizer;
        if !self.remove_item(seed_item_id, 1.0) {
            return;
        }
        let planted = Crop {
            id: format!("crop_{}_{}_{}", num(tile_x), num(tile_y), num(now)),
            kind: crop_type.into(),
            stage: CropStage::Seed.value(),
            position: Vector2D {
                x: tile_x,
                y: tile_y,
            },
            planted_time: now,
            harvested_quantity: None,
            water_level: 100.0,
            health: 100.0,
            quality_preference: None,
            fertilizer_type: None,
            current_days_grown: Some(0.0),
            fertilizer,
        };
        let Some(world) = self.world.as_mut() else {
            return;
        };
        let Some(tiles) = world.tiles.as_mut() else {
            return;
        };
        for entry in tiles.iter_mut() {
            if entry.position.x != tile_x || entry.position.y != tile_y {
                continue;
            }
            if !is_tilled_soil(entry) || entry.crop.as_ref().is_some_and(|c| c.is_some()) {
                continue;
            }
            entry.crop = Some(Some(planted));
            break;
        }
    }

    pub fn harvest_crop(&mut self, plot_id: &str) {
        let now = self.now_ms;
        let Self { world, rng, .. } = self;
        let Some(w) = world.as_mut() else { return };
        let Some(plot) = w.farm_plots.iter().find(|p| p.id == plot_id) else {
            return;
        };
        let Some(crop) = plot.crop_ref().cloned() else {
            return;
        };
        if crop.stage != CropStage::Harvestable.value() {
            return;
        }
        let base_value = match crop.kind.as_str() {
            "wheat" => 10.0,
            "carrot" => 12.0,
            "tomato" => 15.0,
            "corn" => 20.0,
            _ => 10.0,
        };
        let roll = rng.next_f64();
        let level_bonus = w.player.level * 0.02;
        let fertilizer_bonus = if plot.fertilizer_type == Some(FertilizerType::Quality) {
            0.2
        } else {
            0.0
        };
        let total_bonus = level_bonus + fertilizer_bonus;
        let quality = if roll < 0.05 + total_bonus / 2.0 && w.player.level >= 10.0 {
            Quality::Iridium
        } else if roll < 0.15 + total_bonus {
            Quality::Gold
        } else if roll < 0.4 + total_bonus {
            Quality::Silver
        } else {
            Quality::Normal
        };
        let yield_count = (2.0 + (crop.health / 50.0)).floor();
        let q_str = quality.as_str();
        let mut item = Item::new(
            format!("harvest_{}_{}_{}", crop.kind, q_str, num(now)),
            format!(
                "{} ({})",
                capitalize(&crop.kind),
                if quality != Quality::Normal {
                    q_str.clone()
                } else {
                    "Normal".to_string()
                }
            ),
            ItemType::Crop,
            yield_count,
            base_value,
            crop.kind.clone(),
            match quality {
                Quality::Iridium => Rarity::Legendary,
                Quality::Gold => Rarity::Rare,
                Quality::Silver => Rarity::Uncommon,
                Quality::Normal => Rarity::Common,
            },
        );
        item.quality = Some(quality);
        let inv = &mut w.player.inventory;
        if let Some(existing) = inv.iter_mut().find(|i| i.id == item.id) {
            existing.quantity += yield_count;
        } else {
            inv.push(item);
        }
        for p in &mut w.farm_plots {
            if p.id == plot_id {
                p.crop = Some(None);
                p.fertilizer_type = None;
            }
        }
    }

    pub fn water_crop(&mut self, plot_id: &str) {
        let Self { world, log, .. } = self;
        let Some(w) = world.as_mut() else { return };
        if w.farm_plots
            .iter()
            .find(|p| p.id == plot_id)
            .and_then(|p| p.crop_ref())
            .is_some_and(|c| c.stage == CropStage::Dead.value())
        {
            return;
        }
        if reject_exhausted_swing(w, log) {
            return;
        }
        let Some(can) = w
            .player
            .tools
            .get(&ToolType::WateringCan)
            .cloned()
            .filter(|c| c.durability > 0.0)
        else {
            log.push("No watering can or empty!".into());
            return;
        };
        consume_tool_durability(&mut w.player, &can, 1.0, log);
        for plot in &mut w.farm_plots {
            if plot.id != plot_id {
                continue;
            }
            if let Some(Some(crop)) = plot.crop.as_mut() {
                crop.water_level = js_min(100.0, crop.water_level + 30.0);
            }
        }
    }

    pub fn update_crop_growth(&mut self, _delta_time: f64) {
        let now = self.now_ms;
        let Some(w) = self.world.as_mut() else { return };
        // The TS first calls applyWeatherDamage for each active event, but that inner set() is overwritten by
        // this outer set() (which rebuilds farmPlots from the pre-damage state), so it has no effect.
        let dead = CropStage::Dead.value();
        for plot in &mut w.farm_plots {
            let Some(Some(crop)) = plot.crop.as_mut() else {
                continue;
            };
            if crop.stage == dead {
                continue;
            }
            let days_elapsed = (now - crop.planted_time) / (24.0 * 60.0 * 60.0 * 1000.0);
            let growth_days = match crop.kind.as_str() {
                "wheat" => 3.0,
                "carrot" => 2.0,
                "tomato" => 4.0,
                "corn" => 5.0,
                _ => 3.0,
            };
            let thresholds = [0.0, 0.3, 0.6, 1.2, growth_days];
            let stages = [
                CropStage::Seed,
                CropStage::Sprouting,
                CropStage::Growing,
                CropStage::Mature,
                CropStage::Harvestable,
            ];
            let mut new_stage = CropStage::Seed.value();
            for (t, s) in thresholds.iter().zip(stages) {
                if days_elapsed > *t && crop.water_level > 20.0 {
                    new_stage = s.value();
                }
            }
            crop.stage = js_max(crop.stage, new_stage);
        }
    }

    // ------------------------------------------------------------------ buildings

    pub fn place_building(&mut self, building: Building) {
        if let Some(w) = self.world.as_mut() {
            w.buildings.push(building);
        }
    }

    pub fn remove_building(&mut self, building_id: &str) {
        if let Some(w) = self.world.as_mut() {
            w.buildings.retain(|b| b.id != building_id);
        }
    }

    pub fn customize_building(&mut self, building_id: &str, customization: Option<Value>) {
        let Some(w) = self.world.as_mut() else { return };
        for b in &mut w.buildings {
            if b.id == building_id {
                b.customization = customization.clone();
            }
        }
    }

    // ------------------------------------------------------------------ mining / wood

    pub fn create_ore_deposit(&mut self, position: Vector2D, ore_type: &str, depth: f64) {
        let now = self.now_ms;
        let Self { world, rng, .. } = self;
        let Some(w) = world.as_mut() else { return };
        let quantity = rng.next_f64() * 50.0 + 20.0;
        w.ore_deposits.push(OreDeposit {
            id: format!("ore_{}", num(now)),
            position,
            depth,
            ore_type: ore_type.into(),
            quantity,
            durability: 100.0,
            last_mined_at: None,
        });
    }

    pub fn mine_ore(&mut self, deposit_id: &str) {
        let now = self.now_ms;
        let Self {
            world, rng, log, ..
        } = self;
        let Some(w) = world.as_mut() else { return };
        if reject_exhausted_swing(w, log) {
            return;
        }
        let Some(pickaxe) = w
            .player
            .tools
            .get(&ToolType::Pickaxe)
            .cloned()
            .filter(|t| t.durability > 0.0)
        else {
            log.push("No pickaxe!".into());
            return;
        };
        let Some(ore_type) = w
            .ore_deposits
            .iter()
            .find(|d| d.id == deposit_id)
            .map(|d| d.ore_type.clone())
        else {
            return;
        };
        let mining_power = 10.0 * pickaxe.efficiency;
        consume_tool_durability(&mut w.player, &pickaxe, 1.0, log);
        let quantity = (rng.next_f64() * 3.0).floor() + 1.0;
        let ore_item = Item::new(
            ore_type.clone(),
            ore_type.clone(),
            ItemType::Ore,
            quantity,
            100.0,
            ore_type,
            Rarity::Uncommon,
        );
        for d in &mut w.ore_deposits {
            if d.id == deposit_id {
                d.durability -= mining_power;
                d.last_mined_at = Some(now);
            }
        }
        w.ore_deposits.retain(|d| d.durability > 0.0);
        w.player.inventory.push(ore_item);
    }

    pub fn create_wood_source(&mut self, position: Vector2D, tree_type: &str) {
        let now = self.now_ms;
        let Some(w) = self.world.as_mut() else { return };
        w.wood_sources.push(WoodSource {
            id: format!("wood_{}", num(now)),
            position,
            tree_type: tree_type.into(),
            health: 100.0,
            last_harvested_at: None,
            regrowth_time: 5.0 * 24.0 * 60.0 * 60.0 * 1000.0,
            fruit_stage: None,
            fruit_count: None,
            fruit_type: None,
        });
    }

    pub fn harvest_wood(&mut self, source_id: &str) {
        let now = self.now_ms;
        let Self { world, log, .. } = self;
        let Some(w) = world.as_mut() else { return };
        if reject_exhausted_swing(w, log) {
            return;
        }
        let Some(axe) = w
            .player
            .tools
            .get(&ToolType::Axe)
            .cloned()
            .filter(|t| t.durability > 0.0)
        else {
            log.push("No axe!".into());
            return;
        };
        match w.wood_sources.iter().find(|s| s.id == source_id) {
            Some(s) if s.health >= 50.0 => {}
            _ => return,
        }
        consume_tool_durability(&mut w.player, &axe, 1.0, log);
        let wood = Item::new(
            format!("wood_{}", num(now)),
            "Wood",
            ItemType::Wood,
            3.0 * axe.efficiency.floor(),
            75.0,
            "wood",
            Rarity::Common,
        );
        for s in &mut w.wood_sources {
            if s.id == source_id {
                s.health = 0.0;
                s.last_harvested_at = Some(now);
            }
        }
        w.player.inventory.push(wood);
    }

    // ------------------------------------------------------------------ progression

    pub fn add_experience(&mut self, amount: f64) {
        let Some(w) = self.world.as_mut() else { return };
        let exp = w.player.experience + amount;
        w.player.experience = exp;
        w.player.level = (exp / 1000.0).floor() + 1.0;
    }

    pub fn add_coins(&mut self, amount: f64) {
        if let Some(w) = self.world.as_mut() {
            w.player.coins += amount;
        }
    }

    pub fn unlock_feature(&mut self, feature_id: &str) {
        let Some(w) = self.world.as_mut() else { return };
        if !w.player.unlocks.iter().any(|u| u == feature_id) {
            w.player.unlocks.push(feature_id.to_string());
        }
    }

    // ------------------------------------------------------------------ land

    pub fn purchase_land_expansion(&mut self, expansion_id: &str) {
        let now = self.now_ms;
        let Some(w) = self.world.as_mut() else { return };
        let Some(exp) = w.land_expansions.iter().find(|e| e.id == expansion_id) else {
            return;
        };
        if exp.purchased || w.player.coins < exp.cost || w.player.level < exp.required_level {
            return;
        }
        let cost = exp.cost;
        for e in &mut w.land_expansions {
            if e.id == expansion_id {
                e.purchased = true;
                e.purchased_at = Some(now);
            }
        }
        w.player.coins -= cost;
    }

    pub fn get_available_land_expansions(&self) -> Vec<LandExpansion> {
        self.world.as_ref().map_or(vec![], |w| {
            w.land_expansions
                .iter()
                .filter(|e| !e.purchased)
                .cloned()
                .collect()
        })
    }

    pub fn get_purchased_land_expansions(&self) -> Vec<LandExpansion> {
        self.world.as_ref().map_or(vec![], |w| {
            w.land_expansions
                .iter()
                .filter(|e| e.purchased)
                .cloned()
                .collect()
        })
    }

    // ------------------------------------------------------------------ weather

    pub fn trigger_weather_event(
        &mut self,
        weather_type: WeatherType,
        severity: f64,
        center: Vector2D,
        radius: f64,
    ) {
        let now = self.now_ms;
        let Some(w) = self.world.as_mut() else { return };
        w.current_weather = weather_type;
        w.active_weather_events.push(WeatherEvent {
            id: format!("weather_{}", num(now)),
            kind: weather_type,
            start_time: now,
            duration: severity * 60000.0,
            severity,
            affected_area: AffectedArea { center, radius },
            active: true,
        });
        w.last_weather_event_time = now;
    }

    pub fn update_weather_events(&mut self, delta_time: f64) {
        let now = self.now_ms;
        let Self { world, rng, .. } = self;
        let Some(w) = world.as_mut() else { return };
        let mut active: Vec<WeatherEvent> = w
            .active_weather_events
            .iter()
            .filter(|e| {
                !matches!(
                    (now - e.start_time).partial_cmp(&e.duration),
                    Some(std::cmp::Ordering::Greater)
                )
            })
            .cloned()
            .collect();
        if rng.next_f64() < 0.001 * delta_time && w.last_weather_event_time < now - 300000.0 {
            let types = [
                WeatherType::Drought,
                WeatherType::Flood,
                WeatherType::Rain,
                WeatherType::Storm,
            ];
            let kind = types[(rng.next_f64() * types.len() as f64).floor() as usize % types.len()];
            let severity = (rng.next_f64() * 3.0).floor() + 1.0;
            let center = Vector2D {
                x: rng.next_f64() * w.map_size.x,
                y: rng.next_f64() * w.map_size.y,
            };
            let radius = rng.next_f64() * 20.0 + 10.0;
            active.push(WeatherEvent {
                id: format!("weather_{}", num(now)),
                kind,
                start_time: now,
                duration: severity * 60000.0,
                severity,
                affected_area: AffectedArea { center, radius },
                active: true,
            });
        }
        w.current_weather = active.last().map_or(WeatherType::Normal, |e| e.kind);
        if !active.is_empty() {
            w.last_weather_event_time = now;
        }
        w.active_weather_events = active;
    }

    pub fn build_dam(&mut self, dam: DamBuilding) {
        let Some(w) = self.world.as_mut() else { return };
        let dam_size = dam.size.x * dam.size.y;
        let radius = dam_size.sqrt() * 3.0;
        let mut protected = Vec::new();
        let mut x = dam.position.x - radius;
        while x <= dam.position.x + radius {
            let mut y = dam.position.y - radius;
            while y <= dam.position.y + radius {
                let distance = ((x - dam.position.x).powi(2) + (y - dam.position.y).powi(2)).sqrt();
                if distance <= radius {
                    protected.push(Vector2D {
                        x: x.floor(),
                        y: y.floor(),
                    });
                }
                y += 2.0;
            }
            x += 2.0;
        }
        let new_dam = DamBuilding {
            protected_areas: protected,
            operational: true,
            ..dam
        };
        // The TS pushes the dam into `buildings` (not `damBuildings`); extra dam fields ride along as extras.
        if let Ok(building) =
            serde_json::to_value(&new_dam).and_then(serde_json::from_value::<Building>)
        {
            w.player.coins -= 5000.0;
            w.buildings.push(building);
        }
    }

    pub fn advance_nature(&mut self) {
        let Self { world, rng, .. } = self;
        let Some(w) = world.as_mut() else { return };
        let (grass, woods) = nature_step(rng, w);
        w.grass_growth = grass;
        w.wood_sources = woods;
    }

    pub fn remove_dam(&mut self, dam_id: &str) {
        if let Some(w) = self.world.as_mut() {
            w.dam_buildings.retain(|d| d.id != dam_id);
        }
    }

    pub fn get_flood_protection(&self, position: Vector2D) -> f64 {
        let Some(w) = self.world.as_ref() else {
            return 0.0;
        };
        let mut max = 0.0;
        for dam in &w.dam_buildings {
            if !dam.operational {
                continue;
            }
            let covered = dam
                .protected_areas
                .iter()
                .any(|p| (p.x - position.x).abs() <= 1.0 && (p.y - position.y).abs() <= 1.0);
            if covered {
                max = js_max(max, dam.protection_level);
            }
        }
        max
    }

    pub fn apply_weather_damage(&mut self, event: &WeatherEvent) {
        let Some(w) = self.world.as_mut() else { return };
        let dams = w.dam_buildings.clone();
        for plot in &mut w.farm_plots {
            let Some(crop) = plot.crop_ref().cloned() else {
                continue;
            };
            let c = event.affected_area.center;
            let distance =
                ((plot.position.x - c.x).powi(2) + (plot.position.y - c.y).powi(2)).sqrt();
            if distance > event.affected_area.radius {
                continue;
            }
            let (mut damage, mut water_change) = (0.0, 0.0);
            match event.kind {
                WeatherType::Drought => {
                    water_change = -event.severity * 15.0;
                    damage = event.severity * 5.0;
                }
                WeatherType::Flood => {
                    let protection = dams.iter().fold(0.0, |max, dam| {
                        if !dam.operational {
                            return max;
                        }
                        let covered = dam.protected_areas.iter().any(|p| {
                            (p.x - plot.position.x).abs() <= 1.0
                                && (p.y - plot.position.y).abs() <= 1.0
                        });
                        if covered {
                            js_max(max, dam.protection_level)
                        } else {
                            max
                        }
                    });
                    if protection < event.severity {
                        damage = event.severity * 20.0;
                        water_change = 50.0;
                    } else {
                        water_change = 20.0;
                    }
                }
                WeatherType::Storm => {
                    damage = event.severity * 10.0;
                    water_change = event.severity * 5.0;
                }
                WeatherType::Rain => {
                    water_change = event.severity * 10.0;
                    damage = 0.0;
                }
                WeatherType::Normal => {}
            }
            let stage = if crop.health - damage < 30.0 {
                CropStage::Dead.value()
            } else {
                crop.stage
            };
            plot.crop = Some(Some(Crop {
                health: js_max(0.0, crop.health - damage),
                water_level: js_max(0.0, js_min(100.0, crop.water_level + water_change)),
                stage,
                ..crop
            }));
        }
    }

    // ------------------------------------------------------------------ marketplace

    pub fn sell_harvestable_crops(&mut self, plot_ids: &[String]) -> f64 {
        let now = self.now_ms;
        let Some(w) = self.world.as_mut() else {
            return 0.0;
        };
        let price = 1.0;
        let mut batch = Vec::new();
        let mut batch_gold = 0.0;
        for plot in &mut w.farm_plots {
            let sells = plot_ids.contains(&plot.id)
                && plot
                    .crop_ref()
                    .is_some_and(|c| c.stage == CropStage::Harvestable.value());
            if sells {
                let name = plot.crop_ref().map(|c| c.kind.clone()).unwrap_or_default();
                batch_gold += price;
                batch.push(ShippedTodayEntry {
                    name,
                    quantity: 1.0,
                    gold: price,
                });
                plot.crop = None;
                plot.tilled_at = Some(now);
                plot.extra.insert("wateredAt".into(), json_num(now));
            }
        }
        w.player.coins += batch_gold;
        if !batch.is_empty() {
            w.shipped_today = next_shipped_today(w, batch);
        }
        batch_gold
    }

    pub fn sell_inventory_item(&mut self, item_id: &str, quantity: f64) -> f64 {
        let item = self.get_inventory_item(item_id);
        let removed = self.remove_item(item_id, quantity);
        let Some(item) = item else { return 0.0 };
        if !removed {
            return 0.0;
        }
        let earnings = item.sell_value * get_quality_multiplier(item.quality) * quantity;
        if let Some(w) = self.world.as_mut() {
            w.shipped_today = next_shipped_today(
                w,
                vec![ShippedTodayEntry {
                    name: item.name.clone(),
                    quantity,
                    gold: earnings,
                }],
            );
            w.player.coins += earnings;
        }
        earnings
    }

    pub fn get_market_prices(&self) -> Value {
        let p =
            |base: f64| json!({ "basePrice": base, "currentPrice": base, "demandMultiplier": 1 });
        json!({
            "wheat": p(50.0), "carrot": p(40.0), "tomato": p(60.0),
            "copper": p(100.0), "iron": p(150.0), "gold": p(500.0),
        })
    }

    pub fn get_sellable_items(&self) -> Value {
        let Some(w) = self.world.as_ref() else {
            return json!([]);
        };
        Value::Array(
            w.player
                .inventory
                .iter()
                .map(|i| json!({ "id": i.id, "name": i.name, "type": i.kind, "quantity": i.quantity, "currentPrice": i.sell_value, "quality": 1 }))
                .collect(),
        )
    }

    pub fn update_settings(&mut self, new_settings: Map<String, Value>) {
        let Ok(Value::Object(mut current)) = serde_json::to_value(&self.settings) else {
            return;
        };
        for (k, v) in new_settings {
            current.insert(k, v);
        }
        if let Ok(next) = serde_json::from_value(Value::Object(current)) {
            self.settings = next;
        }
    }

    // ------------------------------------------------------------------ homes

    pub fn purchase_home(&mut self, home_type: HomeType, position: Vector3D) {
        let now = self.now_ms;
        let Self { world, log, .. } = self;
        let Some(w) = world.as_mut() else { return };
        let Some(config) = home_configs()
            .into_iter()
            .find(|c| c.home_type == home_type)
        else {
            return;
        };
        if w.player.level < config.required_level {
            log.push(format!(
                "Level {} required to purchase {}",
                num(config.required_level),
                home_type.as_str()
            ));
            return;
        }
        if w.player.coins < config.base_cost {
            log.push(format!("Insufficient coins for {}", home_type.as_str()));
            return;
        }
        let ht = home_type.as_str();
        let home = HomeBuilding {
            base: Building {
                id: format!("home_{}", num(now)),
                kind: ht.clone(),
                position,
                rotation: 0.0,
                unlocked: true,
                level: 1.0,
                sprite_id: format!("/assets/buildings/{ht}.svg"),
                customization: None,
                automation_type: None,
                range: None,
                dimensions: None,
                machine_state: None,
                extra: Map::new(),
            },
            home_type,
            benefit_type: config.benefit_type,
            benefit_value: config.benefit_value,
            upgrade_level: 1.0,
            max_upgrade_level: 3.0,
            daily_coins_generated: Some(if config.benefit_type == HomeBenefitType::CoinGen {
                config.benefit_value
            } else {
                0.0
            }),
            last_benefit_claimed: Some(now),
            occupied: true,
            required_level: config.required_level,
            base_cost: config.base_cost,
            upgrade_costs: config.upgrade_costs.to_vec(),
            description: config.description.to_string(),
            tier: config.tier,
        };
        w.player.coins -= config.base_cost;
        w.home_buildings.push(home);
    }

    pub fn upgrade_home(&mut self, home_id: &str) {
        let Some(w) = self.world.as_mut() else { return };
        let Some(idx) = w.home_buildings.iter().position(|h| h.base.id == home_id) else {
            return;
        };
        let home = &w.home_buildings[idx];
        if home.upgrade_level >= home.max_upgrade_level {
            return;
        }
        // `upgradeCosts[level - 1]`: a missing entry is `undefined` in TS (comparison false, coins become NaN).
        let cost = (home.upgrade_level - 1.0)
            .try_into_index()
            .and_then(|i| home.upgrade_costs.get(i).copied())
            .unwrap_or(f64::NAN);
        if w.player.coins < cost {
            return;
        }
        let h = &mut w.home_buildings[idx];
        h.upgrade_level += 1.0;
        h.benefit_value = (h.benefit_value * 1.5).floor();
        h.daily_coins_generated = match h.daily_coins_generated {
            Some(d) if d != 0.0 && !d.is_nan() => Some((d * 1.5).floor()),
            _ => None,
        };
        w.player.coins -= cost;
    }

    pub fn claim_home_benefits(&mut self, home_id: &str) {
        let now = self.now_ms;
        let Self { world, log, .. } = self;
        let Some(w) = world.as_mut() else { return };
        let Some(home) = w.home_buildings.iter().find(|h| h.base.id == home_id) else {
            return;
        };
        let Some(daily) = home
            .daily_coins_generated
            .filter(|d| *d != 0.0 && !d.is_nan())
        else {
            return;
        };
        let last = home
            .last_benefit_claimed
            .filter(|l| *l != 0.0 && !l.is_nan())
            .unwrap_or(now);
        let hours = (now - last) / (1000.0 * 60.0 * 60.0);
        if hours < 24.0 {
            log.push("Benefits can only be claimed once every 24 hours".into());
            return;
        }
        let earned = daily * (home.upgrade_level - 1.0 + 1.0);
        for h in &mut w.home_buildings {
            if h.base.id == home_id {
                h.last_benefit_claimed = Some(now);
            }
        }
        w.player.coins += earned;
    }

    pub fn get_available_homes(&self) -> Vec<AvailableHome> {
        let Some(w) = self.world.as_ref() else {
            return vec![];
        };
        home_configs()
            .into_iter()
            .filter(|c| w.player.level >= c.required_level)
            .map(|c| AvailableHome {
                home_type: c.home_type,
                required_level: c.required_level,
                base_cost: c.base_cost,
                description: c.description.to_string(),
                tier: c.tier,
                benefit_type: c.benefit_type,
                benefit_value: c.benefit_value,
            })
            .collect()
    }

    pub fn get_owned_homes(&self) -> Vec<HomeBuilding> {
        self.world
            .as_ref()
            .map_or(vec![], |w| w.home_buildings.clone())
    }

    pub fn get_total_home_benefits(&self) -> HomeBenefits {
        let mut acc = HomeBenefits::default();
        let Some(w) = self.world.as_ref() else {
            return acc;
        };
        for home in &w.home_buildings {
            match home.benefit_type {
                HomeBenefitType::CropBoost => acc.crop_growth_bonus += home.benefit_value,
                HomeBenefitType::CoinGen => {
                    acc.daily_coin_generation += home.daily_coins_generated.unwrap_or(0.0)
                }
                HomeBenefitType::Storage => acc.storage_bonus += home.benefit_value,
                HomeBenefitType::WeatherProtection => acc.weather_protection += home.benefit_value,
                HomeBenefitType::Irrigation => acc.irrigation_bonus += home.benefit_value,
                HomeBenefitType::Efficiency => acc.efficiency_bonus += home.benefit_value,
                _ => {}
            }
        }
        acc
    }

    pub fn remove_home(&mut self, home_id: &str) {
        if let Some(w) = self.world.as_mut() {
            w.home_buildings.retain(|h| h.base.id != home_id);
        }
    }

    // ------------------------------------------------------------------ crafting / machines

    pub fn craft_item(&mut self, recipe_id: &str) {
        let Some(w) = self.world.as_mut() else { return };
        let recipes = crafting_recipes();
        let Some(recipe) = recipes.iter().find(|r| r.id == recipe_id) else {
            return;
        };
        let player = &mut w.player;
        if player.level < recipe.required_level || player.coins < recipe.cost {
            return;
        }
        let Some(mut inventory) = consume_crafting_inputs(&player.inventory, &recipe.inputs) else {
            return;
        };
        match recipe.output.kind {
            RecipeOutputKind::Tool => {
                let (Ok(tool_type), Some(tier)) = (
                    serde_json::from_value::<ToolType>(Value::String(recipe.output.id.clone())),
                    recipe.output.tool_tier,
                ) else {
                    return;
                };
                player.tools.insert(tool_type, create_tool(tool_type, tier));
            }
            RecipeOutputKind::Building => {
                let item = Item::new(
                    recipe.output.id.clone(),
                    recipe.name.clone(),
                    ItemType::Decoration,
                    1.0,
                    (recipe.cost / 2.0).floor(),
                    recipe.output.id.clone(),
                    Rarity::Rare,
                );
                add_or_stack(&mut inventory, item, 1.0);
            }
            RecipeOutputKind::Item => {
                let qty = recipe.output.quantity.filter(|q| *q != 0.0).unwrap_or(1.0);
                let item = Item::new(
                    recipe.output.id.clone(),
                    recipe.name.clone(),
                    ItemType::Decoration,
                    qty,
                    10.0,
                    recipe.output.id.clone(),
                    Rarity::Common,
                );
                add_or_stack(&mut inventory, item, qty);
            }
        }
        player.coins -= recipe.cost;
        player.inventory = inventory;
    }

    pub fn check_can_craft(&self, recipe_id: &str) -> bool {
        let recipes = crafting_recipes();
        let Some(recipe) = recipes.iter().find(|r| r.id == recipe_id) else {
            return false;
        };
        let empty = Vec::new();
        let inventory = self.world.as_ref().map_or(&empty, |w| &w.player.inventory);
        has_crafting_inputs(inventory, &recipe.inputs)
    }

    pub fn repair_tool(&mut self, tool_type: ToolType) {
        let Some(w) = self.world.as_mut() else { return };
        let Some(tool) = w.player.tools.get(&tool_type) else {
            return;
        };
        let missing = tool.max_durability - tool.durability;
        if missing <= 0.0 {
            return;
        }
        let total = missing * 1.0;
        if w.player.coins < total {
            return;
        }
        w.player.coins -= total;
        if let Some(t) = w.player.tools.get_mut(&tool_type) {
            t.durability = t.max_durability;
        }
    }

    pub fn process_item(&mut self, building_id: &str, item_id: &str) {
        let Some(w) = self.world.as_mut() else { return };
        let Some(building) = w.buildings.iter().find(|b| b.id == building_id) else {
            return;
        };
        let Some(item) = w.player.inventory.iter().find(|i| i.id == item_id) else {
            return;
        };
        if building
            .machine_state
            .as_ref()
            .is_some_and(|m| truthy_str(&m.processing_item_id))
        {
            return;
        }
        let recipe: Option<(&str, f64)> = match (building.kind.as_str(), item.sprite_id.as_str()) {
            ("preserves_jar", "tomato") => Some(("pickled_tomato", 300.0)),
            ("preserves_jar", "corn") => Some(("pickled_corn", 300.0)),
            ("preserves_jar", "carrot") => Some(("pickled_carrot", 300.0)),
            ("preserves_jar", "wheat") => Some(("wheat_flour", 120.0)),
            ("keg", "wheat") => Some(("beer", 480.0)),
            ("keg", "tomato") => Some(("tomato_juice", 480.0)),
            ("keg", "corn") => Some(("corn_juice", 480.0)),
            _ => None,
        };
        let Some((output, duration)) = recipe else {
            return;
        };
        let item_id_owned = item.id.clone();
        let day_time = w.day_time;
        for i in &mut w.player.inventory {
            if i.id == item_id {
                i.quantity -= 1.0;
            }
        }
        w.player.inventory.retain(|i| i.quantity > 0.0);
        for b in &mut w.buildings {
            if b.id == building_id {
                b.machine_state = Some(MachineState {
                    processing_item_id: Some(item_id_owned.clone()),
                    start_time: Some(day_time),
                    duration: Some(duration),
                    output_item_id: Some(output.to_string()),
                    is_finished: Some(false),
                });
            }
        }
    }

    pub fn collect_machine_output(&mut self, building_id: &str) {
        let now = self.now_ms;
        let Some(w) = self.world.as_mut() else { return };
        let Some(building) = w.buildings.iter().find(|b| b.id == building_id) else {
            return;
        };
        let Some(ms) = building
            .machine_state
            .as_ref()
            .filter(|m| m.is_finished == Some(true))
        else {
            return;
        };
        let Some(output_id) = ms.output_item_id.clone() else {
            return;
        };
        let keg = building.kind == "keg";
        let name = output_id
            .split('_')
            .map(capitalize)
            .collect::<Vec<_>>()
            .join(" ");
        let item = Item::new(
            format!("{output_id}_{}", num(now)),
            name,
            ItemType::Crop,
            1.0,
            if keg { 150.0 } else { 80.0 },
            output_id,
            if keg { Rarity::Rare } else { Rarity::Uncommon },
        );
        for b in &mut w.buildings {
            if b.id == building_id {
                b.machine_state = None;
            }
        }
        w.player.inventory.push(item);
    }

    pub fn apply_fertilizer(&mut self, position: Vector2D, fertilizer_type: FertilizerType) {
        let Some(w) = self.world.as_mut() else { return };
        let Some(plot) = w
            .farm_plots
            .iter()
            .find(|p| p.position.x.floor() == position.x && p.position.y.floor() == position.y)
        else {
            return;
        };
        if plot.crop_ref().is_none() {
            return;
        }
        let plot_id = plot.id.clone();
        let ft = fertilizer_type.as_str();
        let found = w.player.inventory.iter().find(|e| {
            let name = e.name.to_lowercase();
            let id = e.id.to_lowercase();
            let looks = name.contains("fertilizer") || id.contains("fertilizer");
            looks && (name.contains(&ft) || id.contains(&ft))
        });
        if let Some(item) = found {
            let id = item.id.clone();
            for e in &mut w.player.inventory {
                if e.id == id {
                    e.quantity -= 1.0;
                }
            }
            w.player.inventory.retain(|e| e.quantity > 0.0);
        }
        for p in &mut w.farm_plots {
            if p.id == plot_id {
                p.fertilizer_type = Some(fertilizer_type);
            }
        }
    }

    // ------------------------------------------------------------------ animals

    pub fn buy_animal(&mut self, kind: AnimalKind, building_id: &str) {
        let now = self.now_ms;
        let Some(w) = self.world.as_mut() else { return };
        let Some(building) = w.buildings.iter().find(|b| b.id == building_id) else {
            return;
        };
        let cost = match kind {
            AnimalKind::Chicken => 800.0,
            AnimalKind::Cow => 1500.0,
            AnimalKind::Sheep => 2000.0,
        };
        if w.player.coins < cost {
            return;
        }
        let k = kind.as_str();
        let animal = Animal {
            id: format!("animal_{k}_{}", num(now)),
            kind,
            name: format!("{} {}", capitalize(&k), w.animals.len() + 1),
            building_id: building_id.into(),
            hunger: 100.0,
            affection: 0.0,
            last_fed_day: w.total_days_played,
            has_product: false,
            position: Vector2D {
                x: building.position.x,
                y: building.position.y,
            },
            rotation: 0.0,
        };
        w.player.coins -= cost;
        w.animals.push(animal);
    }

    pub fn care_for_animal(&mut self, animal_id: &str, action: CareAction) {
        let Some(w) = self.world.as_mut() else { return };
        let Some(idx) = w.animals.iter().position(|a| a.id == animal_id) else {
            return;
        };
        match action {
            CareAction::Pet => {
                let a = &mut w.animals[idx];
                a.affection = js_min(1000.0, a.affection + 10.0);
            }
            CareAction::Feed => {
                let inv = &mut w.player.inventory;
                let Some(hay) = inv.iter().position(|i| i.sprite_id == "hay") else {
                    return;
                };
                if inv[hay].quantity > 1.0 {
                    inv[hay].quantity -= 1.0;
                } else {
                    inv.remove(hay);
                }
                let a = &mut w.animals[idx];
                a.hunger = 100.0;
                a.last_fed_day = w.total_days_played;
            }
        }
    }

    pub fn collect_animal_product(&mut self, animal_id: &str) {
        let now = self.now_ms;
        let Some(w) = self.world.as_mut() else { return };
        let Some(animal) = w
            .animals
            .iter()
            .find(|a| a.id == animal_id)
            .filter(|a| a.has_product)
        else {
            return;
        };
        let product = match animal.kind {
            AnimalKind::Chicken => "egg",
            AnimalKind::Cow => "milk",
            AnimalKind::Sheep => "wool",
        };
        let quality = if animal.affection > 800.0 {
            Quality::Gold
        } else if animal.affection > 400.0 {
            Quality::Silver
        } else {
            Quality::Normal
        };
        let value = match product {
            "egg" => 25.0,
            "milk" => 100.0,
            _ => 150.0,
        };
        let mut item = Item::new(
            format!("{product}_{}", num(now)),
            format!("{} ({})", capitalize(product), quality.as_str()),
            ItemType::AnimalProduct,
            1.0,
            value,
            product,
            match quality {
                Quality::Gold => Rarity::Rare,
                Quality::Silver => Rarity::Uncommon,
                _ => Rarity::Common,
            },
        );
        item.quality = Some(quality);
        let inv = &mut w.player.inventory;
        if let Some(existing) = inv
            .iter_mut()
            .find(|i| i.sprite_id == item.sprite_id && i.quality == item.quality)
        {
            existing.quantity += 1.0;
        } else {
            inv.push(item);
        }
        for a in &mut w.animals {
            if a.id == animal_id {
                a.has_product = false;
            }
        }
    }

    pub fn set_player_animation(&mut self, action: PlayerAction) {
        let Some(w) = self.world.as_mut() else { return };
        w.player.animation.action = action;
        w.player.animation.is_playing = action != PlayerAction::Idle;
    }

    // ------------------------------------------------------------------ transportation

    pub fn build_road(&mut self, position: Vector2D, grade: RoadGrade, lanes: u8) {
        let now = self.now_ms;
        let Some(w) = self.world.as_mut() else { return };
        let cost = match (grade, lanes) {
            (RoadGrade::Gravel, 1) => 5.0,
            (RoadGrade::Gravel, 2) => 15.0,
            (RoadGrade::Paved, 1) => 50.0,
            (RoadGrade::Paved, 2) => 150.0,
            _ => 10.0,
        };
        if w.player.coins < cost {
            return;
        }
        if w.roads
            .iter()
            .any(|r| r.position.x == position.x && r.position.y == position.y)
        {
            return;
        }
        let road = Road {
            id: format!("road_{}", num(now)),
            kind: if grade == RoadGrade::Paved {
                RoadType::Paved
            } else {
                RoadType::Dirt
            },
            grade,
            lanes,
            position,
            connections: 0,
        };
        let mut roads = w.roads.clone();
        roads.push(road);
        w.player.coins -= cost;
        w.roads = refresh_all_connections(&roads);
    }

    pub fn upgrade_road(&mut self, position: Vector2D) {
        let Some(w) = self.world.as_mut() else { return };
        let Some(idx) = w
            .roads
            .iter()
            .position(|r| r.position.x == position.x && r.position.y == position.y)
        else {
            return;
        };
        let current = &w.roads[idx];
        let (grade, lanes) = match (current.grade, current.lanes) {
            (RoadGrade::Gravel, 1) => (current.grade, 2),
            (RoadGrade::Gravel, 2) => (RoadGrade::Paved, 1),
            (RoadGrade::Paved, 1) => (current.grade, 2),
            _ => return,
        };
        let cost = if grade == RoadGrade::Paved {
            100.0
        } else {
            20.0
        };
        if w.player.coins < cost {
            return;
        }
        let mut roads = w.roads.clone();
        roads[idx] = Road {
            grade,
            lanes,
            kind: if grade == RoadGrade::Paved {
                RoadType::Paved
            } else {
                RoadType::Dirt
            },
            ..current.clone()
        };
        w.player.coins -= cost;
        w.roads = refresh_all_connections(&roads);
    }

    pub fn spawn_vehicle(&mut self, kind: VehicleType, position: Vector3D) {
        let Self {
            world,
            next_vehicle_id,
            ..
        } = self;
        let Some(w) = world.as_mut() else { return };
        let next = js_max(*next_vehicle_id, read_next_vehicle_id(w));
        let id = format!("vehicle_{}_{}", kind.as_str(), num(next));
        w.vehicles.push(Vehicle {
            id,
            kind,
            position,
            rotation: 90.0,
            speed: if kind == VehicleType::Tractor {
                2.0
            } else {
                3.0
            },
            mounted_by: None,
            extra: Map::new(),
        });
        let updated = next + 1.0;
        stamp_next_vehicle_id(w, updated);
        *next_vehicle_id = updated;
    }

    fn with_mount_state(v: &mut Vehicle, is_mounted: bool, mounted_by: Option<String>) {
        v.extra.insert("isMounted".into(), Value::Bool(is_mounted));
        v.mounted_by = mounted_by;
    }

    pub fn mount_vehicle(&mut self, vehicle_id: &str) {
        let Some(w) = self.world.as_mut() else { return };
        let Some(vehicle) = w.vehicles.iter().find(|v| v.id == vehicle_id) else {
            return;
        };
        let position = vehicle.position;
        let current = w.player.mounted_vehicle_id.clone();
        let player_id = w.player.id.clone();
        w.player.mounted_vehicle_id = Some(vehicle_id.to_string());
        w.player.position = position;
        for v in &mut w.vehicles {
            if current
                .as_deref()
                .is_some_and(|c| !c.is_empty() && v.id == c)
                && v.id != vehicle_id
            {
                Self::with_mount_state(v, false, None);
            } else if v.id == vehicle_id {
                Self::with_mount_state(v, true, Some(player_id.clone()));
            }
        }
    }

    pub fn dismount_vehicle(&mut self) {
        let Some(w) = self.world.as_mut() else { return };
        let Some(vehicle_id) = w
            .player
            .mounted_vehicle_id
            .clone()
            .filter(|v| !v.is_empty())
        else {
            return;
        };
        w.player.mounted_vehicle_id = None;
        for v in &mut w.vehicles {
            if v.id == vehicle_id {
                Self::with_mount_state(v, false, None);
            }
        }
    }

    pub fn sleep(&mut self, passed_out: bool) {
        let Some(w) = self.world.as_mut() else { return };
        let max = if w.player.max_stamina > 0.0 {
            w.player.max_stamina
        } else {
            0.0
        };
        let stamina = if passed_out { max * 0.5 } else { max };
        w.player.stamina = stamina;
        w.player.is_exhausted = Some(stamina <= 0.0);
    }

    pub fn sync_exhaustion(&mut self) {
        let Some(w) = self.world.as_mut() else { return };
        let is_exhausted = w.player.stamina <= 0.0;
        if w.player.is_exhausted == Some(is_exhausted) {
            return;
        }
        w.player.is_exhausted = Some(is_exhausted);
    }

    pub fn move_player(&mut self, position: Vector3D) {
        let Some(w) = self.world.as_mut() else { return };
        if let Some(tile) = w.tiles.as_ref().and_then(|t| {
            t.iter()
                .find(|t| t.position.x == position.x && t.position.y == position.y)
        }) && tile.walkable != Some(true)
        {
            return;
        }
        if w.buildings
            .iter()
            .any(|b| b.position.x.floor() == position.x && b.position.y.floor() == position.y)
        {
            return;
        }
        if let Some(vehicle_id) = w
            .player
            .mounted_vehicle_id
            .clone()
            .filter(|v| !v.is_empty())
        {
            w.player.position = position;
            for v in &mut w.vehicles {
                if v.id == vehicle_id {
                    v.position = position;
                }
            }
            return;
        }
        w.player.position = position;
    }
}

trait TryIntoIndex {
    fn try_into_index(self) -> Option<usize>;
}

impl TryIntoIndex for f64 {
    /// JS array index: only non-negative integers address an element.
    fn try_into_index(self) -> Option<usize> {
        (self >= 0.0 && self.fract() == 0.0 && self.is_finite()).then_some(self as usize)
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
