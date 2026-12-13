//! Port of `src/types/game.ts`: core game data types. All types (de)serialize to the exact JSON shape
//! the TypeScript used (camelCase fields, string enums, `undefined` -> field omitted).
//! `Set<string>` (PlayerState.unlocks) is represented as an insertion-ordered `Vec<String>` (JSON array).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Serde helper for TS `field?: T | null` (absent vs null vs value).
pub mod double_option {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer, T: Serialize>(
        v: &Option<Option<T>>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        match v {
            None => s.serialize_none(), // skipped via skip_serializing_if
            Some(inner) => inner.serialize(s),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
        d: D,
    ) -> Result<Option<Option<T>>, D::Error> {
        Ok(Some(Option::<T>::deserialize(d)?))
    }
}

// ---------------------------------------------------------------- spatial

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Vector2D {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Vector3D {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WeatherType {
    Drought,
    Flood,
    Normal,
    Rain,
    Storm,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AffectedArea {
    pub center: Vector2D,
    pub radius: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherEvent {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: WeatherType,
    pub start_time: f64,
    pub duration: f64,
    pub severity: f64,
    pub affected_area: AffectedArea,
    pub active: bool,
}

// ---------------------------------------------------------------- items

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemType {
    Crop,
    Ore,
    Wood,
    Stone,
    Seed,
    Furniture,
    Decoration,
    Tool,
    AnimalProduct,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnimalProductType {
    Egg,
    Milk,
    Wool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
    Legendary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Normal,
    Silver,
    Gold,
    Iridium,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: ItemType,
    pub quantity: f64,
    pub sell_value: f64,
    pub sprite_id: String,
    pub rarity: Rarity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<Quality>,
    /// Unknown fields kept verbatim (e.g. tool stats on inventory tool stacks: `toolType`, `durability`).
    #[serde(flatten, default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Item {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        kind: ItemType,
        quantity: f64,
        sell_value: f64,
        sprite_id: impl Into<String>,
        rarity: Rarity,
    ) -> Self {
        Item {
            id: id.into(),
            name: name.into(),
            kind,
            quantity,
            sell_value,
            sprite_id: sprite_id.into(),
            rarity,
            quality: None,
            extra: serde_json::Map::new(),
        }
    }
}

/// Sell-price multiplier for an item quality (`None` and `Normal` are the base rate).
pub fn get_quality_multiplier(quality: Option<Quality>) -> f64 {
    match quality {
        Some(Quality::Iridium) => 2.0,
        Some(Quality::Gold) => 1.5,
        Some(Quality::Silver) => 1.25,
        Some(Quality::Normal) | None => 1.0,
    }
}

// ---------------------------------------------------------------- farming

/// Crop growth stage. Serialized as the numeric value 0..=5.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum CropStage {
    Seed = 0,
    Sprouting = 1,
    Growing = 2,
    Mature = 3,
    Harvestable = 4,
    Dead = 5,
}

impl CropStage {
    pub const fn value(self) -> f64 {
        self as u8 as f64
    }

    pub fn from_u8(n: u8) -> Option<Self> {
        Some(match n {
            0 => Self::Seed,
            1 => Self::Sprouting,
            2 => Self::Growing,
            3 => Self::Mature,
            4 => Self::Harvestable,
            5 => Self::Dead,
            _ => return None,
        })
    }
}

impl Serialize for CropStage {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u8(*self as u8)
    }
}

impl<'de> Deserialize<'de> for CropStage {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let n = u8::deserialize(d)?;
        CropStage::from_u8(n).ok_or_else(|| serde::de::Error::custom("invalid CropStage"))
    }
}

pub type CropType = String;
/// Crop type identifiers recognised by the game.
pub const CROP_TYPES: [&str; 13] = [
    "wheat",
    "carrot",
    "tomato",
    "corn",
    "potato",
    "apple",
    "lettuce",
    "onion",
    "garlic",
    "peppers",
    "pumpkin",
    "strawberries",
    "blueberries",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileType {
    Grass,
    GrassHole,
    Dirt,
    Water,
    Sand,
    Stone,
    Snow,
    TilledSoil,
    WetSoil,
    Path,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QualityPreference {
    Silver,
    Gold,
    Iridium,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FertilizerType {
    Speed,
    Quality,
    Water,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Crop {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    /// Numeric growth stage. Fractional values occur (daily growth adds 0.1 steps); compare with `CropStage::value()`.
    pub stage: f64,
    pub position: Vector2D,
    pub planted_time: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harvested_quantity: Option<f64>,
    pub water_level: f64,
    pub health: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality_preference: Option<QualityPreference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fertilizer_type: Option<FertilizerType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_days_grown: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fertilizer: Option<FertilizerType>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FarmPlot {
    pub id: String,
    pub position: Vector2D,
    pub size: Vector2D,
    pub tilled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilled_at: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fertilizer_type: Option<FertilizerType>,
    /// `crop?: Crop | null`: outer None = absent, Some(None) = null.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "double_option"
    )]
    pub crop: Option<Option<Crop>>,
    /// Extra fields the store writes (`watered`, `wateredAt`, ...).
    #[serde(flatten, default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl FarmPlot {
    /// The crop if present and non-null (JS truthiness of `plot.crop`).
    pub fn crop_ref(&self) -> Option<&Crop> {
        self.crop.as_ref().and_then(|c| c.as_ref())
    }
}

// ---------------------------------------------------------------- ranching

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnimalKind {
    Chicken,
    Cow,
    Sheep,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Animal {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: AnimalKind,
    pub name: String,
    pub building_id: String,
    pub hunger: f64,
    pub affection: f64,
    pub last_fed_day: f64,
    pub has_product: bool,
    pub position: Vector2D,
    pub rotation: f64,
}

// ---------------------------------------------------------------- buildings

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutomationType {
    SprinklerBasic,
    SprinklerQuality,
    SprinklerIridium,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MachineState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub processing_item_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_time: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_item_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_finished: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FurnitureCustomization {
    pub primary_color: String,
    pub secondary_color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// Opaque canvas image data (render-side concept).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawing_data: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_texture: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Building {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub position: Vector3D,
    pub rotation: f64,
    pub unlocked: bool,
    pub level: f64,
    pub sprite_id: String,
    /// Arbitrary customization blob (see `FurnitureCustomization`); the store accepts `any`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub customization: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automation_type: Option<AutomationType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimensions: Option<Vector2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine_state: Option<MachineState>,
    /// Unknown fields kept verbatim (dams placed via `buildDam` land in `buildings` with their extra fields).
    #[serde(flatten, default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HomeType {
    Cottage,
    RanchHouse,
    ForestCabin,
    VictorianHouse,
    Farmhouse,
    LakeHouse,
    Mansion,
    TreehouseEstate,
    BeachVilla,
    GreenhouseHome,
    WindmillResidence,
    WizardTower,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HomeBenefitType {
    CropBoost,
    CoinGen,
    Storage,
    WeatherProtection,
    Irrigation,
    Efficiency,
    AnimalBoost,
    TreeBoost,
    Tourism,
    SeasonOverride,
    EnergyGen,
    MagicalBonuses,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HomeTier {
    Starter,
    MidTier,
    Premium,
    Special,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeBuilding {
    #[serde(flatten)]
    pub base: Building,
    pub home_type: HomeType,
    pub benefit_type: HomeBenefitType,
    pub benefit_value: f64,
    pub upgrade_level: f64,
    pub max_upgrade_level: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_coins_generated: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_benefit_claimed: Option<f64>,
    pub occupied: bool,
    pub required_level: f64,
    pub base_cost: f64,
    pub upgrade_costs: Vec<f64>,
    pub description: String,
    pub tier: HomeTier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DamType {
    SmallDam,
    MediumDam,
    LargeDam,
}

/// `DamBuilding extends Omit<Building, 'type'>` with a narrowed `type`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DamBuilding {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: DamType,
    pub position: Vector3D,
    pub rotation: f64,
    pub unlocked: bool,
    pub level: f64,
    pub sprite_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub customization: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automation_type: Option<AutomationType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine_state: Option<MachineState>,
    pub protection_level: f64,
    pub integrity: f64,
    pub max_flood_level: f64,
    pub protected_areas: Vec<Vector2D>,
    /// Dam dimensions (overrides Building.dimensions, required here).
    pub size: Vector2D,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimensions: Option<Vector2D>,
    pub operational: bool,
}

// ---------------------------------------------------------------- mining / wood

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OreDeposit {
    pub id: String,
    pub position: Vector2D,
    pub depth: f64,
    pub ore_type: String,
    pub quantity: f64,
    pub durability: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_mined_at: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WoodSource {
    pub id: String,
    pub position: Vector2D,
    pub tree_type: String,
    pub health: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_harvested_at: Option<f64>,
    pub regrowth_time: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fruit_stage: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fruit_count: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fruit_type: Option<String>,
}

// ---------------------------------------------------------------- tools / recipes

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolType {
    Hoe,
    Axe,
    Pickaxe,
    WateringCan,
    Scythe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolTier {
    Wood,
    Stone,
    Iron,
    Gold,
    Diamond,
}

/// `Tool extends Item` (type is always `tool`). Fields are listed explicitly (an Item with
/// toolType/tier/durability/maxDurability/efficiency extras is what lives in inventories).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: ItemType,
    pub quantity: f64,
    pub sell_value: f64,
    pub sprite_id: String,
    pub rarity: Rarity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<Quality>,
    pub tool_type: ToolType,
    pub tier: ToolTier,
    pub durability: f64,
    pub max_durability: f64,
    pub efficiency: f64,
}

impl Tool {
    /// The inventory-stack view of this tool (an Item carrying the tool fields as extras).
    pub fn to_item(&self) -> Item {
        serde_json::from_value(serde_json::to_value(self).expect("tool serializes"))
            .expect("tool is an item")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecipeOutputKind {
    Item,
    Tool,
    Building,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeOutput {
    #[serde(rename = "type")]
    pub kind: RecipeOutputKind,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_tier: Option<ToolTier>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantity: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecipeType {
    Craft,
    Repair,
    Upgrade,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CraftingRecipe {
    pub id: String,
    pub name: String,
    pub description: String,
    /// itemId -> quantity (insertion order preserved).
    pub inputs: serde_json::Map<String, serde_json::Value>,
    pub output: RecipeOutput,
    #[serde(rename = "type")]
    pub kind: RecipeType,
    pub cost: f64,
    pub required_level: f64,
}

// ---------------------------------------------------------------- player

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayerAction {
    Idle,
    Walk,
    Hoe,
    Water,
    Axe,
    Pickaxe,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerActionAnimation {
    pub action: PlayerAction,
    pub frame: f64,
    /// 0: SE, 1: SW, 2: NW, 3: NE
    pub direction: f64,
    pub is_playing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FacingDirection {
    North,
    South,
    East,
    West,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerAnimationState {
    pub direction: FacingDirection,
    pub frame_index: f64,
    pub elapsed_time: f64,
    pub frame_duration: f64,
    pub is_moving: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerStats {
    pub farming_level: f64,
    pub building_level: f64,
    pub digging_level: f64,
    #[serde(rename = "total_play_time")]
    pub total_play_time: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    pub id: String,
    pub name: String,
    pub level: f64,
    pub experience: f64,
    pub coins: f64,
    pub stamina: f64,
    pub max_stamina: f64,
    pub stamina_regen_rate: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_exhausted: Option<bool>,
    pub play_time: f64,
    pub inventory: Vec<Item>,
    pub tools: BTreeMap<ToolType, Tool>,
    /// TS `Set<string>`, insertion ordered, no duplicates.
    pub unlocks: Vec<String>,
    pub stats: PlayerStats,
    pub animation: PlayerActionAnimation,
    pub position: Vector3D,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_position: Option<Vector3D>,
    pub rotation: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mounted_vehicle_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoadGrade {
    Gravel,
    Paved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoadType {
    Dirt,
    Paved,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Road {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: RoadType,
    pub grade: RoadGrade,
    /// 1 or 2
    pub lanes: u8,
    pub position: Vector2D,
    /// Bitmask: 1=Top, 2=Right, 4=Bottom, 8=Left
    pub connections: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VehicleType {
    Tractor,
    Truck,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vehicle {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: VehicleType,
    pub position: Vector3D,
    pub rotation: f64,
    pub speed: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mounted_by: Option<String>,
    /// Extra store field `isMounted`.
    #[serde(flatten, default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShippedTodayEntry {
    pub name: String,
    pub quantity: f64,
    pub gold: f64,
}

// ---------------------------------------------------------------- world

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameWorld {
    pub id: String,
    pub created_at: f64,
    pub last_played_at: f64,
    pub season: Season,
    pub day_time: f64,
    pub total_days_played: f64,
    pub shipped_today: Vec<ShippedTodayEntry>,
    pub player: PlayerState,
    pub farm_plots: Vec<FarmPlot>,
    pub buildings: Vec<Building>,
    pub home_buildings: Vec<HomeBuilding>,
    pub roads: Vec<Road>,
    pub vehicles: Vec<Vehicle>,
    pub ore_deposits: Vec<OreDeposit>,
    pub wood_sources: Vec<WoodSource>,
    pub animals: Vec<Animal>,
    pub tilled_land: Vec<Vector2D>,
    pub expansions: Vec<GameExpansion>,
    pub grass_growth: serde_json::Map<String, serde_json::Value>,
    pub land_expansions: Vec<LandExpansion>,
    pub map_size: Vector2D,
    pub current_weather: WeatherType,
    pub active_weather_events: Vec<WeatherEvent>,
    pub dam_buildings: Vec<DamBuilding>,
    pub last_weather_event_time: f64,
    /// Vehicle id counter stamped on the world by the store (`nextVehicleId`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_vehicle_id: Option<f64>,
    /// Optional soil tile list some screens attach to the world.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tiles: Option<Vec<SoilTile>>,
    #[serde(flatten, default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Soil cell carried on the world (`world.tiles`). Unknown tile fields are kept in `extra`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoilTile {
    pub position: Vector2D,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walkable: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fertilizer: Option<FertilizerType>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "double_option"
    )]
    pub crop: Option<Option<Crop>>,
    #[serde(flatten, default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExpansionTheme {
    Forest,
    Mountain,
    Beach,
    Desert,
    Sky,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameExpansion {
    pub id: String,
    pub name: String,
    pub unlocked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unlocked_at: Option<f64>,
    pub required_level: f64,
    pub map_offset: Vector2D,
    pub map_size: Vector2D,
    pub theme: ExpansionTheme,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LandExpansionType {
    Grassland,
    Forest,
    Riverfront,
    Hillside,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LandExpansion {
    pub id: String,
    pub name: String,
    pub position: Vector2D,
    pub size: Vector2D,
    pub cost: f64,
    pub required_level: f64,
    pub purchased: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purchased_at: Option<f64>,
    #[serde(rename = "type")]
    pub kind: LandExpansionType,
    pub description: String,
}

// ---------------------------------------------------------------- settings / assets

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GraphicsQuality {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSettings {
    pub music_volume: f64,
    pub sfx_volume: f64,
    pub graphics_quality: GraphicsQuality,
    pub enable_offline_progress: bool,
    pub privacy_mode: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpriteCategory {
    Crop,
    Building,
    Decoration,
    Npc,
    Tile,
    Ui,
    Vehicle,
    Item,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpriteSource {
    Builtin,
    Free,
    Custom,
    AiGenerated,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpriteAsset {
    pub id: String,
    pub name: String,
    pub category: SpriteCategory,
    pub source: SpriteSource,
    pub path: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation_frames: Option<f64>,
    pub is_animated: bool,
    pub scale: f64,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimationData {
    pub frame_width: f64,
    pub frame_height: f64,
    pub frame_count: f64,
    pub frame_duration: f64,
    #[serde(rename = "loop")]
    pub looping: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildingType {
    House,
    Barn,
    Silo,
    Coop,
    Greenhouse,
    Shed,
    Windmill,
    Cottage,
    RanchHouse,
    ForestCabin,
    VictorianHouse,
    Farmhouse,
    LakeHouse,
    Mansion,
    TreehouseEstate,
    BeachVilla,
    GreenhouseHome,
    WindmillResidence,
    WizardTower,
}

macro_rules! as_str_enum {
    ($t:ty) => {
        impl $t {
            /// The serialized (JSON string) form of this variant.
            pub fn as_str(&self) -> String {
                match serde_json::to_value(self) {
                    Ok(serde_json::Value::String(s)) => s,
                    _ => String::new(),
                }
            }
        }
    };
}
as_str_enum!(ItemType);
as_str_enum!(ToolType);
as_str_enum!(ToolTier);
as_str_enum!(Season);
as_str_enum!(WeatherType);
as_str_enum!(HomeType);
as_str_enum!(HomeBenefitType);
as_str_enum!(Quality);
as_str_enum!(FertilizerType);
as_str_enum!(AnimalKind);
as_str_enum!(VehicleType);
as_str_enum!(RoadGrade);
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_multipliers() {
        assert_eq!(get_quality_multiplier(Some(Quality::Iridium)), 2.0);
        assert_eq!(get_quality_multiplier(Some(Quality::Gold)), 1.5);
        assert_eq!(get_quality_multiplier(Some(Quality::Silver)), 1.25);
        assert_eq!(get_quality_multiplier(Some(Quality::Normal)), 1.0);
        assert_eq!(get_quality_multiplier(None), 1.0);
    }

    #[test]
    fn crop_stage_is_numeric_and_plot_crop_null_roundtrips() {
        assert_eq!(serde_json::to_string(&CropStage::Harvestable).unwrap(), "4");
        let p: FarmPlot = serde_json::from_str(
            r#"{"id":"p","position":{"x":1,"y":2},"size":{"x":1,"y":1},"tilled":true,"crop":null}"#,
        )
        .unwrap();
        assert_eq!(p.crop, Some(None));
        assert!(serde_json::to_string(&p).unwrap().contains("\"crop\":null"));
        let q: FarmPlot = serde_json::from_str(
            r#"{"id":"p","position":{"x":1,"y":2},"size":{"x":1,"y":1},"tilled":true}"#,
        )
        .unwrap();
        assert_eq!(q.crop, None);
        assert!(!serde_json::to_string(&q).unwrap().contains("crop"));
    }

    #[test]
    fn tool_flattens_item() {
        let t: Tool = serde_json::from_str(
            r#"{"id":"hoe","name":"Hoe","type":"tool","quantity":1,"sellValue":0,"spriteId":"x","rarity":"common","toolType":"watering_can","tier":"wood","durability":5,"maxDurability":5,"efficiency":1}"#,
        )
        .unwrap();
        assert_eq!(t.tool_type, ToolType::WateringCan);
        assert_eq!(t.kind, ItemType::Tool);
        assert_eq!(t.to_item().extra["toolType"], "watering_can");
    }
}
