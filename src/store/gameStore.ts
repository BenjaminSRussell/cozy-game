import { create } from 'zustand';
import { createJSONStorage, devtools, persist } from 'zustand/middleware';
import {
  GameWorld,
  GameSettings,
  Building,
  HomeBuilding,
  Item,
  LandExpansion,
  WeatherType,
  WeatherEvent,
  DamBuilding,
  Vector2D,
  Vector3D,
  HomeType,
  HomeBenefitType,
  Tool,
  ToolType,
  ToolTier,
  CraftingRecipe,
  PlayerAction,
  RoadGrade,
} from '../types/game';
import { liveIsometricRenderers } from '../rendering/IsometricRenderer';
import { call, game } from '../wasm';
import { setReplacer, worldFromWire, worldToWire } from '../wasm/wire';

/**
 * Thin zustand wrapper over the Rust core (crates/cozy-core `store`, exposed by crates/cozy-wasm).
 * All game state and rules live in the WASM `Game`; every action here is one dispatch call and the
 * zustand state is replaced from the returned snapshot, so selectors/components keep working unchanged.
 * Requires the WASM module to be initialised first (see `WasmGate` / `initGameStore`).
 */

export const createTool = (
  type: ToolType | `${ToolType}`,
  tier: ToolTier | `${ToolTier}`,
): Tool => call<Tool>('store', 'createTool', { type, tier });

/**
 * Crafting recipes (data owned by Rust). Filled in place by `initGameStore()` once WASM is ready,
 * so existing `import { CRAFTING_RECIPES }` call sites keep reading a plain array.
 */
export const CRAFTING_RECIPES: CraftingRecipe[] = [];


/**
 * Game Store Interface - Complete state management for Cozy Haven
 *
 * Manages all game state including world, player, farming, buildings, mining, and settings.
 * Uses Zustand with devtools and persist middleware for state management and persistence.
 * All state mutations are immutable and atomic (single set() call completes entire operation).
 */
interface GameStore {
  // ============================================================================
  // WORLD STATE
  // ============================================================================

  /** The complete game world instance containing all entities, players, and environment */
  world: GameWorld | null;

  /** User-configurable game settings (audio volumes, graphics quality, etc.) */
  settings: GameSettings;

  /**
   * Next suffix for `vehicle_${type}_${n}` ids.
   * Also stamped on the world so the cozy_save blob keeps the sequence.
   */
  nextVehicleId: number;

  // ============================================================================
  // WORLD ACTIONS - Game creation, loading, and persistence
  // ============================================================================

  /**
   * Create a new game with initial world
   * @param playerName - Name of the player character
   */
  createNewGame: (playerName: string) => void;

  /**
   * Load an existing game world from storage
   * @param worldId - ID of the world to load
   */
  loadGame: (worldId: string) => void;

  /**
   * Save current game state to persistent storage
   * Updates world.lastPlayedAt timestamp
   */
  saveGame: () => Promise<void>;

  // ============================================================================
  // TIME & PROGRESSION - Day/night cycle, seasons, and game time
  // ============================================================================

  /**
   * Advance game time by specified minutes
   * Updates crop growth, health decay, and water consumption
   * Handles day transitions and updates crop stages
   * @param minutes - Number of game minutes to advance (0.1 = real-time movement)
   */
  advanceTime: (minutes: number) => void;

  /**
   * Advance to the next season (spring → summer → autumn → winter → spring)
   * Affects crop growth rates and available resources
   */
  advanceSeason: () => void;

  /**
   * Get current hour of the day (0-23)
   * @returns Hour value from dayTime (dayTime / 60)
   */
  getCurrentHour: () => number;

  /**
   * Get current minute of the hour (0-59)
   * @returns Minute value from dayTime (dayTime % 60)
   */
  getCurrentMinute: () => number;

  // ============================================================================
  // INVENTORY MANAGEMENT - Item storage and tracking
  // ============================================================================

  /**
   * Add an item to player inventory
   * Stacks with existing items of the same ID or creates new stack
   * @param item - Item to add with quantity
   */
  addItem: (item: Item) => void;

  /**
   * Remove items from inventory
   * Returns false and changes nothing when the item is missing or the stack is smaller than quantity.
   * Removes the stack when the quantities match, otherwise replaces it with a lower quantity.
   * @param itemId - ID of item to remove
   * @param quantity - Number to remove (default: 1)
   */
  removeItem: (itemId: string, quantity?: number) => boolean;

  /**
   * Get a specific inventory item by ID
   * @param itemId - ID of item to retrieve
   * @returns Item if found, undefined otherwise
   */
  getInventoryItem: (itemId: string) => Item | undefined;

  // ============================================================================
  // FARMING SYSTEM - Crop planting, growth, and harvesting
  // ============================================================================

  /**
   * Create a new farm plot on the map
   * Plots start in tilled state and ready for crop planting
   * @param position - Grid coordinates {x, y} where plot is placed
   */
  createFarmPlot: (position: { x: number; y: number }) => void;

  /**
   * Plant a crop in a farm plot
   * Empty plots and dead crops accept a new seed. A living crop is left unchanged.
   * Initializes crop with SEED stage, full water and health
   * @param plotId - ID of the farm plot
   * @param cropType - Type of crop ('wheat', 'carrot', 'tomato', 'corn')
   */
  plantCrop: (plotId: string, cropType: string) => void;

  /**
   * Plant one seed packet on a soil tile.
   * Untilled or occupied tiles return without spending a seed.
   * A season outside that seed's crop data toasts and does not spend a seed.
   * removeItem spends one seed; a false return does not plant.
   * The sprout starts at stage 0 with currentDaysGrown 0 and the tile's fertilizer.
   * @param tileX - Tile column
   * @param tileY - Tile row
   * @param seedItemId - Inventory id of the seed packet
   */
  plantSeed: (tileX: number, tileY: number, seedItemId: string) => void;

  /**
   * Harvest a mature crop
   * Only works if crop stage is HARVESTABLE
   * Adds harvested items to inventory and clears plot
   * @param plotId - ID of the farm plot containing crop
   */
  harvestCrop: (plotId: string) => void;

  /**
   * Water a crop to replenish water level
   * Increases water level by 50 (max 100)
   * Improves crop health and growth rate
   * @param plotId - ID of the farm plot containing crop
   */
  waterCrop: (plotId: string) => void;

  /**
   * Update crop growth based on elapsed time
   * Called regularly from game loop to progress crops through growth stages
   * Advances stages based on days elapsed and water level thresholds
   * @param deltaTime - Elapsed time in seconds since last update
   */
  updateCropGrowth: (deltaTime: number) => void;

  // ============================================================================
  // BUILDING & PLACEMENT - Structures on the farm
  // ============================================================================

  /**
   * Place a new building on the map
   * Buildings can be customized and are persistent
   * @param building - Building object with position, type, and dimensions
   */
  placeBuilding: (building: Building) => void;

  /**
   * Remove a building from the map
   * Completely deletes the building and clears that map space
   * @param buildingId - ID of building to remove
   */
  removeBuilding: (buildingId: string) => void;

  /**
   * Customize a placed building with custom data/appearance
   * Allows players to modify building properties after placement
   * @param buildingId - ID of building to customize
   * @param customization - Any custom data object to store
   */
  customizeBuilding: (buildingId: string, customization: any) => void;

  // ============================================================================
  // MINING & DIGGING - Underground resource extraction
  // ============================================================================

  /**
   * Create an ore deposit at a location
   * Deposits are finite and deplete with mining (durability-based)
   * @param position - Grid coordinates {x, y} where deposit is placed
   * @param oreType - Type of ore ('iron', 'copper', 'gold', 'diamond', etc.)
   * @param depth - Depth level of deposit (affects difficulty/quality)
   */
  createOreDeposit: (position: { x: number; y: number }, oreType: string, depth: number) => void;

  /**
   * Mine ore from a deposit
   * Decreases deposit durability by 10 per mining action
   * Removes deposit when durability reaches 0
   * Adds ore to player inventory
   * @param depositId - ID of ore deposit to mine
   */
  mineOre: (depositId: string) => void;

  // ============================================================================
  // WOOD HARVESTING - Tree resources
  // ============================================================================

  /**
   * Create a wood source (tree) on the map
   * Trees regenerate after set regrowth time
   * @param position - Grid coordinates {x, y} where tree is placed
   * @param treeType - Type of tree ('oak', 'pine', 'birch', etc.)
   */
  createWoodSource: (position: { x: number; y: number }, treeType: string) => void;

  /**
   * Harvest wood from a tree
   * Tree must have health >= 50 to harvest
   * Sets tree health to 0 and records harvest time for regrowth
   * Adds wood to player inventory
   * @param sourceId - ID of wood source to harvest
   */
  harvestWood: (sourceId: string) => void;

  // ============================================================================
  // PLAYER PROGRESSION - Experience and unlocks
  // ============================================================================

  /**
   * Add experience points to player
   * Player levels up every 1000 XP (level = Math.floor(xp / 1000) + 1)
   * @param amount - Amount of experience to add
   */
  addExperience: (amount: number) => void;

  /**
   * Add coins to player wallet
   * Used for buying seeds, tools, and decorations
   * @param amount - Number of coins to add
   */
  addCoins: (amount: number) => void;

  /**
   * Unlock a feature for the player
   * Features are stored as a Set for quick lookup
   * @param featureId - ID of feature to unlock ('furniture_designer', 'advanced_mining', etc.)
   */
  unlockFeature: (featureId: string) => void;

  // ============================================================================
  // LAND EXPANSION - Purchasing and managing land
  // ============================================================================

  /**
   * Purchase a land expansion
   * Only works if player has enough coins and meets level requirement
   * Deducts cost from player coins and marks expansion as purchased
   * @param expansionId - ID of the land expansion to purchase
   */
  purchaseLandExpansion: (expansionId: string) => void;

  /**
   * Get available land expansions for purchase
   * Returns expansions that haven't been purchased yet
   * @returns Array of available land expansions
   */
  getAvailableLandExpansions: () => LandExpansion[];

  /**
   * Get purchased land expansions
   * Returns expansions that the player has bought
   * @returns Array of purchased land expansions
   */
  getPurchasedLandExpansions: () => LandExpansion[];

  // ============================================================================
  // WEATHER SYSTEM - Droughts, floods, and protection
  // ============================================================================

  /**
   * Trigger a weather event
   * Creates weather events that affect crops based on probability and season
   * @param weatherType - Type of weather to trigger
   * @param severity - Severity level (1-5)
   * @param center - Center position of affected area
   * @param radius - Radius of affected area
   */
  triggerWeatherEvent: (weatherType: WeatherType, severity: number, center: Vector2D, radius: number) => void;

  /**
   * Update active weather events
   * Called from game loop to process weather effects and expire old events
   * @param deltaTime - Time elapsed since last update in seconds
   */
  updateWeatherEvents: (deltaTime: number) => void;

  /**
   * Build a dam for flood protection
   * Multi-block structure that protects crops from flood damage
   * @param dam - Dam building object with position and properties
   */
  buildDam: (dam: DamBuilding) => void;
  // Natural Simulation
  advanceNature: () => void;

  /**
   * Remove a dam building
   * @param damId - ID of dam to remove
   */
  removeDam: (damId: string) => void;

  /**
   * Check if a position is protected by dams
   * Returns protection level based on nearby dams
   * @param position - Position to check for protection
   * @returns Protection level (0-5, 0 = no protection)
   */
  getFloodProtection: (position: Vector2D) => number;

  /**
   * Apply weather damage to crops
   * Called during weather events to damage crops based on type and severity
   * @param weatherEvent - Active weather event
   */
  applyWeatherDamage: (weatherEvent: WeatherEvent) => void;

  // ============================================================================
  // HOME SYSTEM - Purchase, upgrade, and manage homes with benefits
  // ============================================================================

  /**
   * Purchase a new home building
   * Checks level requirements and coin cost before placing
   * @param homeType - Type of home to purchase
   * @param position - Grid position where home will be placed
   */
  purchaseHome: (homeType: HomeType, position: Vector3D) => void;

  /**
   * Upgrade an existing home to next level
   * Increases benefits and unlocks new features
   * @param homeId - ID of home to upgrade
   */
  upgradeHome: (homeId: string) => void;

  /**
   * Claim daily benefits from a home
   * Collects coins, applies passive bonuses
   * @param homeId - ID of home to claim benefits from
   */
  claimHomeBenefits: (homeId: string) => void;

  /**
   * Get available homes for purchase based on player level
   * Returns homes that meet level requirements
   * @returns Array of available home types with data
   */
  getAvailableHomes: () => Array<{
    homeType: HomeType;
    requiredLevel: number;
    baseCost: number;
    description: string;
    tier: string;
    benefitType: HomeBenefitType;
    benefitValue: number;
  }>;

  /**
   * Get all owned homes and their current status
   * @returns Array of owned homes with benefit info
   */
  getOwnedHomes: () => HomeBuilding[];

  /**
   * Calculate total active benefits from all homes
   * Returns combined effects of all owned homes
   * @returns Object with total bonus values
   */
  getTotalHomeBenefits: () => {
    cropGrowthBonus: number;
    dailyCoinGeneration: number;
    storageBonus: number;
    weatherProtection: number;
    irrigationBonus: number;
    efficiencyBonus: number;
  };

  /**
   * Remove a home building
   * @param homeId - ID of home to remove
   */
  removeHome: (homeId: string) => void;

  // ============================================================================
  // MARKETPLACE SYSTEM - Sell crops, ore, and items
  // ============================================================================

  /**
   * Sell harvestable crops from farm plots.
   * Each crop sold appends one shippedToday row. Row gold sums to the coins added.
   * @param plotIds - Array of plot IDs to harvest and sell
   * @returns Total coins earned from selling crops
   */
  sellHarvestableCrops: (plotIds: string[]) => number;

  /**
   * Sell items from inventory.
   * On success, appends one shippedToday row whose gold equals the coins added.
   * A failed removal returns 0 and appends nothing.
   * @param itemId - ID of item to sell
   * @param quantity - Quantity to sell
   * @returns Total coins earned from selling items
   */
  sellInventoryItem: (itemId: string, quantity: number) => number;

  /**
   * Get current market prices for all items
   * @returns Current market prices with demand multipliers
   */
  getMarketPrices: () => { [key: string]: { basePrice: number; currentPrice: number; demandMultiplier: number } };

  /**
   * Update market prices based on supply and demand
   */
  updateMarketPrices: () => void;

  /**
   * Get sellable items from farm and inventory
   * @returns Array of sellable items with current prices
   */
  getSellableItems: () => Array<{
    id: string;
    name: string;
    type: 'crop' | 'ore' | 'wood';
    quantity: number;
    currentPrice: number;
    quality?: number;
  }>;

  /**
   * Update game settings
   * Only specified settings are updated, others remain unchanged
   * @param newSettings - Partial settings object with values to update
   */
  updateSettings: (newSettings: Partial<GameSettings>) => void;

  // ============================================================================
  // CRAFTING & ANIMATIONS
  // ============================================================================

  /**
   * Craft an item or upgrade a tool
   * @param recipeId - ID of the recipe to craft
   */
  craftItem: (recipeId: string) => void;

  /**
   * Repair a tool's durability
   * @param toolType - Type of tool to repair
   */
  repairTool: (toolType: ToolType) => void;

  /**
   * Start processing an item in a machine
   * @param buildingId - ID of the machine building
   * @param itemId - ID of the item to process
   */
  processItem: (buildingId: string, itemId: string) => void;

  /**
   * Collect the output from a finished machine
   * @param buildingId - ID of the machine building
   */
  collectMachineOutput: (buildingId: string) => void;

  /**
   * Apply fertilizer to the crop on the plot at a grid cell.
   * The cell is compared to Math.floor of the plot position, not the plot id.
   * @param position - Grid cell of the plot
   * @param fertilizerType - Fertilizer to store on the plot
   */
  applyFertilizer: (position: Vector2D, fertilizerType: 'speed' | 'quality' | 'water') => void;

  /**
   * Purchase an animal
   * @param type - Animal species
   * @param buildingId - Building to house the animal
   */
  buyAnimal: (type: 'chicken' | 'cow' | 'sheep', buildingId: string) => void;

  /**
   * Interact with an animal
   * @param animalId - ID of animal
   * @param action - Care action ('pet' or 'feed')
   */
  careForAnimal: (animalId: string, action: 'pet' | 'feed') => void;

  /**
   * Collect product from an animal
   * @param animalId - ID of animal
   */
  collectAnimalProduct: (animalId: string) => void;

  /**
   * Set player animation state
   * @param action - Current player action ('idle', 'walk', etc.)
   */
  setPlayerAnimation: (action: PlayerAction) => void;


  // ============================================================================
  // TRANSPORTATION SYSTEM
  // ============================================================================

  buildRoad: (position: Vector2D, grade?: RoadGrade, lanes?: 1 | 2) => void;
  upgradeRoad: (position: Vector2D) => void;
  spawnVehicle: (type: 'tractor' | 'truck', position: Vector3D) => void;
  mountVehicle: (vehicleId: string) => void;
  dismountVehicle: () => void;
  /**
   * Sleep clears exhaustion.
   * Stamina returns to max, or half of max after passing out.
   */
  sleep: (passedOut?: boolean) => void;
  /** Copy empty stamina onto `player.isExhausted`. */
  syncExhaustion: () => void;
  movePlayer: (position: Vector3D) => void;
}

const DEFAULT_SETTINGS: GameSettings = {
  musicVolume: 0.7,
  sfxVolume: 0.8,
  graphicsQuality: 'high',
  enableOfflineProgress: true,
  privacyMode: false,
};

type StoreData = Pick<GameStore, 'world' | 'settings' | 'nextVehicleId'>;
type Action = { type: string } & Record<string, unknown>;

// ----------------------------------------------------------------------------
// Rust <-> zustand plumbing
// ----------------------------------------------------------------------------

let batchDepth = 0;
let batchDirty = false;

/**
 * Read the Rust store and replace the zustand state with it. Like the original `set({ world: {...} })`,
 * every action yields a new `world` object (the renderer's dirty flag keys off that identity).
 */
function syncFromWasm(): void {
  const json = game().call('store', 'snapshot', '');
  const env = JSON.parse(json) as { ok: { world: unknown; settings: GameSettings; nextVehicleId: number } };
  rawSetState({
    world: worldFromWire(env.ok.world),
    settings: env.ok.settings,
    nextVehicleId: env.ok.nextVehicleId,
  });
}

function flushLog(): void {
  for (const line of call<string[]>('store', 'take_log')) console.log(line);
}

/** Dispatch one action (with the current wall clock as `Date.now()`), then refresh state unless batching. */
function act<T = null>(action: Action): T {
  const results = call<unknown[]>('store', 'batch', [{ type: 'setNow', nowMs: Date.now() }, action]);
  flushLog();
  if (batchDepth > 0) batchDirty = true;
  else syncFromWasm();
  return results[1] as T;
}

function query<T>(q: Action): T {
  return call<T>('store', 'query', q);
}

/**
 * Run `fn` with state refreshes deferred: every action still executes in Rust immediately, but the
 * zustand state is replaced once at the end. The game loop uses this for its fixed steps.
 */
export function batchActions<T>(fn: () => T): T {
  batchDepth += 1;
  try {
    return fn();
  } finally {
    batchDepth -= 1;
    if (batchDepth === 0 && batchDirty) {
      batchDirty = false;
      syncFromWasm();
    }
  }
}

/** Push externally supplied state (loaded save, rehydrated storage, tests) into the Rust core. */
function pushToWasm(next: Partial<StoreData>): void {
  const actions: Action[] = [];
  if ('world' in next) actions.push({ type: 'setWorld', world: worldToWire(next.world ?? null) });
  if (next.nextVehicleId !== undefined) actions.push({ type: 'setNextVehicleId', value: next.nextVehicleId });
  if (next.settings) actions.push({ type: 'updateSettings', newSettings: next.settings });
  if (actions.length > 0) call('store', 'batch', actions);
}

/**
 * Initialise the store once the WASM module is ready: load Rust-owned tables, restore the persisted
 * state ('cozy-haven-storage') into the core and mirror the core into zustand.
 */
export function initGameStore(): void {
  CRAFTING_RECIPES.splice(0, CRAFTING_RECIPES.length, ...call<CraftingRecipe[]>('store', 'recipes'));
  // Without localStorage (native Hermes) zustand attaches no persist API; the store then simply is not persisted.
  void useGameStore.persist?.rehydrate();
  syncFromWasm();
}

// ----------------------------------------------------------------------------
// The store
// ----------------------------------------------------------------------------

/** Native Hermes has no localStorage: persist into memory there (same as PersistenceManager's fallback). */
const memoryStorage = (() => {
  const entries = new Map<string, string>();
  return {
    getItem: (key: string) => entries.get(key) ?? null,
    setItem: (key: string, value: string) => void entries.set(key, value),
    removeItem: (key: string) => void entries.delete(key),
  };
})();

function persistStorage(): Pick<Storage, 'getItem' | 'setItem' | 'removeItem'> {
  try {
    const local = (globalThis as { localStorage?: Storage }).localStorage;
    if (local && typeof local.getItem === 'function' && typeof local.setItem === 'function') return local;
  } catch {
    /* storage access denied */
  }
  return memoryStorage;
}

export const useGameStore = create<GameStore>()(
  devtools(
    persist(
      (): GameStore => ({
        world: null,
        settings: DEFAULT_SETTINGS,
        nextVehicleId: 0,

        createNewGame: (playerName: string) => void act({ type: 'createNewGame', playerName }),
        loadGame: (worldId: string) => void act({ type: 'loadGame', worldId }),
        saveGame: async () => void act({ type: 'saveGame' }),

        advanceTime: (minutes: number) => void act({ type: 'advanceTime', minutes }),
        advanceSeason: () => void act({ type: 'advanceSeason' }),
        getCurrentHour: () => query<number>({ type: 'getCurrentHour' }),
        getCurrentMinute: () => query<number>({ type: 'getCurrentMinute' }),

        addItem: (item: Item) => void act({ type: 'addItem', item }),
        removeItem: (itemId: string, quantity?: number) => act<boolean>({ type: 'removeItem', itemId, quantity }),
        getInventoryItem: (itemId: string) => query<Item | null>({ type: 'getInventoryItem', itemId }) ?? undefined,

        createFarmPlot: (position) => void act({ type: 'createFarmPlot', position }),
        plantCrop: (plotId, cropType) => void act({ type: 'plantCrop', plotId, cropType }),
        plantSeed: (tileX, tileY, seedItemId) => void act({ type: 'plantSeed', tileX, tileY, seedItemId }),
        harvestCrop: (plotId) => void act({ type: 'harvestCrop', plotId }),
        waterCrop: (plotId) => void act({ type: 'waterCrop', plotId }),
        updateCropGrowth: (deltaTime) => void act({ type: 'updateCropGrowth', deltaTime }),

        placeBuilding: (building: Building) => void act({ type: 'placeBuilding', building }),
        removeBuilding: (buildingId) => void act({ type: 'removeBuilding', buildingId }),
        customizeBuilding: (buildingId, customization) =>
          void act({ type: 'customizeBuilding', buildingId, customization }),

        createOreDeposit: (position, oreType, depth) => void act({ type: 'createOreDeposit', position, oreType, depth }),
        mineOre: (depositId) => void act({ type: 'mineOre', depositId }),
        createWoodSource: (position, treeType) => void act({ type: 'createWoodSource', position, treeType }),
        harvestWood: (sourceId) => void act({ type: 'harvestWood', sourceId }),

        addExperience: (amount) => void act({ type: 'addExperience', amount }),
        addCoins: (amount) => void act({ type: 'addCoins', amount }),
        unlockFeature: (featureId) => void act({ type: 'unlockFeature', featureId }),

        purchaseLandExpansion: (expansionId) => void act({ type: 'purchaseLandExpansion', expansionId }),
        getAvailableLandExpansions: () => query<LandExpansion[]>({ type: 'getAvailableLandExpansions' }),
        getPurchasedLandExpansions: () => query<LandExpansion[]>({ type: 'getPurchasedLandExpansions' }),

        triggerWeatherEvent: (weatherType: WeatherType, severity, center, radius) =>
          void act({ type: 'triggerWeatherEvent', weatherType, severity, center, radius }),
        updateWeatherEvents: (deltaTime) => void act({ type: 'updateWeatherEvents', deltaTime }),
        buildDam: (dam: DamBuilding) => void act({ type: 'buildDam', dam }),
        advanceNature: () => void act({ type: 'advanceNature' }),
        removeDam: (damId) => void act({ type: 'removeDam', damId }),
        getFloodProtection: (position: Vector2D) => query<number>({ type: 'getFloodProtection', position }),
        applyWeatherDamage: (weatherEvent: WeatherEvent) => void act({ type: 'applyWeatherDamage', weatherEvent }),

        purchaseHome: (homeType: HomeType, position: Vector3D) => void act({ type: 'purchaseHome', homeType, position }),
        upgradeHome: (homeId) => void act({ type: 'upgradeHome', homeId }),
        claimHomeBenefits: (homeId) => void act({ type: 'claimHomeBenefits', homeId }),
        getAvailableHomes: () =>
          query<
            Array<{
              homeType: HomeType;
              requiredLevel: number;
              baseCost: number;
              description: string;
              tier: string;
              benefitType: HomeBenefitType;
              benefitValue: number;
            }>
          >({ type: 'getAvailableHomes' }),
        getOwnedHomes: () => query<HomeBuilding[]>({ type: 'getOwnedHomes' }),
        getTotalHomeBenefits: () =>
          query<{
            cropGrowthBonus: number;
            dailyCoinGeneration: number;
            storageBonus: number;
            weatherProtection: number;
            irrigationBonus: number;
            efficiencyBonus: number;
          }>({ type: 'getTotalHomeBenefits' }),
        removeHome: (homeId) => void act({ type: 'removeHome', homeId }),

        sellHarvestableCrops: (plotIds) => act<number>({ type: 'sellHarvestableCrops', plotIds }),
        sellInventoryItem: (itemId, quantity) => act<number>({ type: 'sellInventoryItem', itemId, quantity }),
        getMarketPrices: () => query<ReturnType<GameStore['getMarketPrices']>>({ type: 'getMarketPrices' }),
        updateMarketPrices: () => void act({ type: 'updateMarketPrices' }),
        getSellableItems: () => query<ReturnType<GameStore['getSellableItems']>>({ type: 'getSellableItems' }),
        updateSettings: (newSettings) => void act({ type: 'updateSettings', newSettings }),

        craftItem: (recipeId) => void act({ type: 'craftItem', recipeId }),
        repairTool: (toolType: ToolType) => void act({ type: 'repairTool', toolType }),
        processItem: (buildingId, itemId) => void act({ type: 'processItem', buildingId, itemId }),
        collectMachineOutput: (buildingId) => void act({ type: 'collectMachineOutput', buildingId }),
        applyFertilizer: (position, fertilizerType) => void act({ type: 'applyFertilizer', position, fertilizerType }),
        buyAnimal: (animalType, buildingId) => void act({ type: 'buyAnimal', animalType, buildingId }),
        careForAnimal: (animalId, action) => void act({ type: 'careForAnimal', animalId, action }),
        collectAnimalProduct: (animalId) => void act({ type: 'collectAnimalProduct', animalId }),
        setPlayerAnimation: (action: PlayerAction) => void act({ type: 'setPlayerAnimation', action }),

        buildRoad: (position, grade?: RoadGrade, lanes?: 1 | 2) => void act({ type: 'buildRoad', position, grade, lanes }),
        upgradeRoad: (position) => void act({ type: 'upgradeRoad', position }),
        spawnVehicle: (vehicleType, position) => void act({ type: 'spawnVehicle', vehicleType, position }),
        mountVehicle: (vehicleId) => void act({ type: 'mountVehicle', vehicleId }),
        dismountVehicle: () => void act({ type: 'dismountVehicle' }),
        sleep: (passedOut?: boolean) => void act({ type: 'sleep', passedOut }),
        syncExhaustion: () => void act({ type: 'syncExhaustion' }),
        movePlayer: (position) => void act({ type: 'movePlayer', position }),
      }),
      {
        // Persist key for localStorage (same key and shape as before; `unlocks` is written as an array).
        name: 'cozy-haven-storage',
        storage: createJSONStorage(persistStorage as () => Storage, { replacer: setReplacer }),
        // Hydrated explicitly by initGameStore() once the WASM core exists.
        skipHydration: true,
        merge: (persisted, current) => {
          const saved = (persisted ?? {}) as Partial<StoreData>;
          if (saved.world === undefined && saved.settings === undefined) return current;
          pushToWasm({ world: saved.world, settings: saved.settings, nextVehicleId: saved.nextVehicleId });
          const snap = call<{ world: unknown; settings: GameSettings; nextVehicleId: number }>('store', 'snapshot');
          return { ...current, world: worldFromWire(snap.world), settings: snap.settings, nextVehicleId: snap.nextVehicleId };
        },
        partialize: (state) =>
          ({ world: state.world, settings: state.settings, nextVehicleId: state.nextVehicleId }) as unknown as GameStore,
      },
    ),
  ),
);

const rawSetState = useGameStore.setState;

/**
 * `useGameStore.setState({ world })` (loading a save, tests) must reach the Rust core, which owns the
 * state: world/settings/nextVehicleId are pushed in, then the store is refreshed from the core.
 */
useGameStore.setState = ((partial: unknown, replace?: unknown) => {
  const next = (typeof partial === 'function' ? (partial as (s: GameStore) => unknown)(useGameStore.getState()) : partial) as
    | Partial<GameStore>
    | null
    | undefined;
  if (!next) return;
  const { world, settings, nextVehicleId, ...rest } = next;
  const owned: Partial<StoreData> = {};
  if ('world' in next) owned.world = world;
  if (settings !== undefined) owned.settings = settings;
  if (nextVehicleId !== undefined) owned.nextVehicleId = nextVehicleId;
  if (Object.keys(rest).length > 0) (rawSetState as (p: unknown, r?: unknown) => void)(rest, replace);
  if (Object.keys(owned).length > 0) {
    pushToWasm(owned);
    syncFromWasm();
  }
}) as typeof useGameStore.setState;

// plantCrop, waterCrop, and the other actions that replace `world` mark the
// isometric voxel cache dirty after the commit. Actions themselves are unchanged.
let seenWorld = useGameStore.getState().world;
useGameStore.subscribe((state) => {
  if (state.world === seenWorld) return;
  seenWorld = state.world;
  for (const renderer of liveIsometricRenderers()) {
    renderer.markDirty();
  }
});

/**
 * True when the current inventory can pay this recipe's material inputs.
 * Level and coin gates stay in `craftItem`.
 */
export function checkCanCraft(recipeId: string): boolean {
  return query<boolean>({ type: 'checkCanCraft', recipeId });
}
