/**
 * FALLBACK core for runtimes without WebAssembly (native Hermes on iOS/Android).
 *
 * The app talks to one interface: `Game.call(module, func, argsJson) -> '{"ok":..}' | '{"err":..}'` plus a few
 * typed exports (see src/wasm/loader.ts). On web that interface is served by the Rust core compiled to WASM.
 * Here the SAME interface is served by the ORIGINAL TypeScript game logic (recovered from the merge-base into
 * ./legacy/src, mirroring the original file layout so the parity generators can run against it unchanged).
 *
 * Do not import this from web code paths: the loader pulls it in only through the platform-split
 * `src/wasm/nativeFallback.native.ts`, so the web bundle stays slim. Parity with the Rust core is enforced by
 * src/native-core/parity.test.ts.
 */
import { createTool, CRAFTING_RECIPES, DEFAULT_SETTINGS, checkCanCraft, useGameStore } from './legacy/src/store/gameStore';
import { consumeCraftingInputs, countCraftingInput, hasCraftingInputs } from './legacy/src/store/craftingInputs';
import {
  EconomySystem,
  demandMultiplierForVolume,
  volumeSoldInWindow,
} from './legacy/src/systems/EconomySystem';
import {
  PersistenceManager,
  localSlotCardContent,
  setStoreOverride,
  type KeyValueStore,
} from './legacy/src/systems/PersistenceManager';
import { WindSystem } from './legacy/src/systems/WindSystem';
import { worldFromWire, worldToWire } from '../wasm/wire';
import { GameEngineCore, damSprite, distanceSq, getCropSpriteForStage, terrainTiles, weatherOverlay } from './engine';
import { Rng, withClock } from './rng';
import { screenCall } from './screen';
import { synthesize } from './synth';
import { uiCall } from './ui';

type Json = unknown;
type Args = any;

/** Recording key/value store: the dispatcher mirrors localStorage in and replays the writes out. */
class RecordingStore implements KeyValueStore {
  mem = new Map<string, string>();
  writes: Array<[string, string | null]> = [];
  getItem(key: string): string | null {
    return this.mem.get(key) ?? null;
  }
  setItem(key: string, value: string): void {
    this.mem.set(key, value);
    this.writes.push([key, value]);
  }
  removeItem(key: string): void {
    this.mem.delete(key);
    this.writes.push([key, null]);
  }
  keys(): string[] {
    return Array.from(this.mem.keys());
  }
}

interface StoreData {
  world: any;
  settings: any;
  nextVehicleId: number;
}

// The legacy zustand store is a module singleton; the game that touched it last owns it, others park their data.
let storeOwner: NativeGame | null = null;
const useLegacy = useGameStore as unknown as {
  getState(): any;
  setState(partial: unknown, replace?: boolean): void;
};

function activateStore(game: NativeGame): void {
  if (storeOwner === game) return;
  if (storeOwner) {
    const s = useLegacy.getState();
    storeOwner.parked = { world: s.world, settings: s.settings, nextVehicleId: s.nextVehicleId };
  }
  useLegacy.setState({ ...game.parked }, false);
  storeOwner = game;
}

function readStore(game: NativeGame): StoreData {
  if (storeOwner === game) {
    const s = useLegacy.getState();
    return { world: s.world, settings: s.settings, nextVehicleId: s.nextVehicleId };
  }
  return game.parked;
}

/** Action name -> legacy store method, arguments in the legacy parameter order. */
const ACTIONS: Record<string, (s: any, a: Args) => unknown> = {
  createNewGame: (s, a) => s.createNewGame(a.playerName),
  loadGame: (s, a) => s.loadGame(a.worldId),
  saveGame: (s) => s.saveGame(),
  advanceTime: (s, a) => s.advanceTime(a.minutes),
  advanceSeason: (s) => s.advanceSeason(),
  addItem: (s, a) => s.addItem(a.item),
  removeItem: (s, a) => s.removeItem(a.itemId, a.quantity ?? undefined),
  createFarmPlot: (s, a) => s.createFarmPlot(a.position),
  plantCrop: (s, a) => s.plantCrop(a.plotId, a.cropType),
  plantSeed: (s, a) => s.plantSeed(a.tileX, a.tileY, a.seedItemId),
  harvestCrop: (s, a) => s.harvestCrop(a.plotId),
  waterCrop: (s, a) => s.waterCrop(a.plotId),
  updateCropGrowth: (s, a) => s.updateCropGrowth(a.deltaTime),
  placeBuilding: (s, a) => s.placeBuilding(a.building),
  removeBuilding: (s, a) => s.removeBuilding(a.buildingId),
  customizeBuilding: (s, a) => s.customizeBuilding(a.buildingId, a.customization ?? undefined),
  createOreDeposit: (s, a) => s.createOreDeposit(a.position, a.oreType, a.depth),
  mineOre: (s, a) => s.mineOre(a.depositId),
  createWoodSource: (s, a) => s.createWoodSource(a.position, a.treeType),
  harvestWood: (s, a) => s.harvestWood(a.sourceId),
  addExperience: (s, a) => s.addExperience(a.amount),
  addCoins: (s, a) => s.addCoins(a.amount),
  unlockFeature: (s, a) => s.unlockFeature(a.featureId),
  purchaseLandExpansion: (s, a) => s.purchaseLandExpansion(a.expansionId),
  triggerWeatherEvent: (s, a) => s.triggerWeatherEvent(a.weatherType, a.severity, a.center, a.radius),
  updateWeatherEvents: (s, a) => s.updateWeatherEvents(a.deltaTime),
  buildDam: (s, a) => s.buildDam(a.dam),
  advanceNature: (s) => s.advanceNature(),
  removeDam: (s, a) => s.removeDam(a.damId),
  applyWeatherDamage: (s, a) => s.applyWeatherDamage(a.weatherEvent),
  purchaseHome: (s, a) => s.purchaseHome(a.homeType, a.position),
  upgradeHome: (s, a) => s.upgradeHome(a.homeId),
  claimHomeBenefits: (s, a) => s.claimHomeBenefits(a.homeId),
  removeHome: (s, a) => s.removeHome(a.homeId),
  sellHarvestableCrops: (s, a) => s.sellHarvestableCrops(a.plotIds),
  sellInventoryItem: (s, a) => s.sellInventoryItem(a.itemId, a.quantity),
  updateMarketPrices: (s) => s.updateMarketPrices(),
  updateSettings: (s, a) => s.updateSettings(a.newSettings),
  craftItem: (s, a) => s.craftItem(a.recipeId),
  repairTool: (s, a) => s.repairTool(a.toolType),
  processItem: (s, a) => s.processItem(a.buildingId, a.itemId),
  collectMachineOutput: (s, a) => s.collectMachineOutput(a.buildingId),
  applyFertilizer: (s, a) => s.applyFertilizer(a.position, a.fertilizerType),
  buyAnimal: (s, a) => s.buyAnimal(a.animalType, a.buildingId),
  careForAnimal: (s, a) => s.careForAnimal(a.animalId, a.action),
  collectAnimalProduct: (s, a) => s.collectAnimalProduct(a.animalId),
  setPlayerAnimation: (s, a) => s.setPlayerAnimation(a.action),
  buildRoad: (s, a) => s.buildRoad(a.position, a.grade ?? undefined, a.lanes ?? undefined),
  upgradeRoad: (s, a) => s.upgradeRoad(a.position),
  spawnVehicle: (s, a) => s.spawnVehicle(a.vehicleType, a.position),
  mountVehicle: (s, a) => s.mountVehicle(a.vehicleId),
  dismountVehicle: (s) => s.dismountVehicle(),
  sleep: (s, a) => s.sleep(a.passedOut ?? undefined),
  syncExhaustion: (s) => s.syncExhaustion(),
  movePlayer: (s, a) => s.movePlayer(a.position),
};

/** Actions whose result the caller reads; every other action yields null (as in the Rust core). */
const RESULT_ACTIONS = new Set(['removeItem', 'sellHarvestableCrops', 'sellInventoryItem']);

const QUERIES: Record<string, (s: any, a: Args) => unknown> = {
  getCurrentHour: (s) => s.getCurrentHour(),
  getCurrentMinute: (s) => s.getCurrentMinute(),
  getInventoryItem: (s, a) => s.getInventoryItem(a.itemId) ?? null,
  getAvailableLandExpansions: (s) => s.getAvailableLandExpansions(),
  getPurchasedLandExpansions: (s) => s.getPurchasedLandExpansions(),
  getFloodProtection: (s, a) => s.getFloodProtection(a.position),
  getAvailableHomes: (s) => s.getAvailableHomes(),
  getOwnedHomes: (s) => s.getOwnedHomes(),
  getTotalHomeBenefits: (s) => s.getTotalHomeBenefits(),
  getMarketPrices: (s) => s.getMarketPrices(),
  getSellableItems: (s) => s.getSellableItems(),
};

/** Set values cross the boundary as arrays (the core's `player.unlocks` shape). */
function setReplacer(_key: string, value: unknown): unknown {
  return value instanceof Set ? Array.from(value) : value;
}

/** JSON round trip, exactly what a serde value would hold (undefined dropped, NaN -> null, Set -> array). */
function plain<T>(value: T): T {
  return JSON.parse(JSON.stringify(value === undefined ? null : value, setReplacer));
}

/** A number argument. JSON has no NaN/Infinity, so the shell sends non-finite values as null: read back as NaN. */
export function num(args: Args, key: string): number {
  const v = args?.[key];
  if (v === null) return NaN;
  if (typeof v !== 'number') throw new Error(v === undefined ? `missing number argument ${key}` : `argument ${key} is not a number`);
  return v;
}

export function text(args: Args, key: string): string {
  const v = args?.[key];
  if (typeof v !== 'string') throw new Error(`missing string argument ${key}`);
  return v;
}

export class NativeGame {
  seed: number;
  calls = 0;
  parked: StoreData;
  /** Stand-in for Date.now() (ms), set by store.set_now / setNow and the `now` of persist calls. */
  nowMs = 0;
  rng: Rng;
  log: string[] = [];
  economy: EconomySystem | null = null;
  persist = new PersistenceManager();
  kv = new RecordingStore();
  engineRng: Rng;
  engine: GameEngineCore | null = null;
  wind: WindSystem;
  audioRng: Rng;

  constructor(seed: number) {
    this.seed = seed >>> 0;
    this.rng = new Rng(this.seed);
    this.engineRng = new Rng((this.seed ^ 0x9e3779b9) >>> 0);
    this.audioRng = new Rng((this.seed ^ 0x85ebca6b) >>> 0);
    this.parked = { world: null, settings: JSON.parse(JSON.stringify(DEFAULT_SETTINGS)), nextVehicleId: 0 };
    // The legacy singleton's constructor is private; a game owns its own wind field.
    this.wind = new (WindSystem as unknown as new () => WindSystem)();
  }

  /** `Game.call`: JSON in, `{"ok"}` / `{"err"}` envelope out. */
  call(module: string, func: string, argsJson: string): string {
    try {
      return JSON.stringify({ ok: this.dispatch(module, func, argsJson) ?? null }, setReplacer);
    } catch (e) {
      return JSON.stringify({ err: e instanceof Error ? e.message : String(e) });
    }
  }

  dispatch(module: string, func: string, argsJson: string): Json {
    this.calls += 1;
    const args: Args = argsJson.trim() === '' ? null : JSON.parse(argsJson);
    switch (module) {
      case 'sys':
        switch (func) {
          case 'version':
            return '0.1.0-native-fallback';
          case 'echo':
            return args;
          case 'seed':
            return this.seed;
          case 'calls':
            return this.calls;
          default:
            throw new Error(`unknown function sys.${func}`);
        }
      case 'store':
        return this.storeCall(func, args);
      case 'economy':
        return this.economyCall(func, args);
      case 'crafting':
        return this.craftingCall(func, args);
      case 'persist':
        return this.persistCall(func, args);
      case 'engine':
        return this.engineCall(func, args);
      case 'wind':
        return this.windCall(func, args);
      case 'ui':
        return uiCall(func, args);
      case 'screen':
        return screenCall(readStore(this).world, func, args);
      default:
        throw new Error(`unknown module ${module}`);
    }
  }

  // ---------------------------------------------------------------- store

  private inStore<T>(fn: () => T): T {
    activateStore(this);
    const realLog = console.log;
    console.log = (...a: unknown[]) => {
      this.log.push(a.map(String).join(' '));
    };
    try {
      return withClock(this.rng, () => this.nowMs, fn);
    } finally {
      console.log = realLog;
    }
  }

  private runAction(action: Args): Json {
    const type = action?.type;
    if (typeof type !== 'string') throw new Error('bad action: missing type');
    switch (type) {
      case 'setNow':
        this.nowMs = num(action, 'nowMs');
        return null;
      case 'setSeed':
        this.rng = new Rng(action.seed);
        return null;
      case 'setWorld':
        activateStore(this);
        useLegacy.setState({ world: action.world == null ? null : worldFromWire(action.world) }, false);
        return null;
      case 'setNextVehicleId':
        activateStore(this);
        useLegacy.setState({ nextVehicleId: num(action, 'value') }, false);
        return null;
      case 'patchWorld':
      case 'patchPlayer':
        this.patchWorld(action.patch, type === 'patchPlayer');
        return null;
    }
    const run = ACTIONS[type];
    if (!run) throw new Error(`bad action: unknown variant \`${type}\``);
    const result = this.inStore(() => run(useLegacy.getState(), action));
    return RESULT_ACTIONS.has(type) ? (result ?? null) : null;
  }

  /** Shallow-merge a JSON patch into the world (or the player); null removes the key. */
  private patchWorld(patch: Record<string, unknown>, player: boolean): void {
    activateStore(this);
    const world = useLegacy.getState().world;
    if (!world) return;
    const target = player ? { ...world.player } : { ...world };
    for (const [k, v] of Object.entries(patch ?? {})) {
      if (v === null) delete target[k];
      else target[k] = k === 'unlocks' && Array.isArray(v) ? new Set(v) : v;
    }
    useLegacy.setState({ world: player ? { ...world, player: target } : target }, false);
  }

  private snapshot(): Json {
    const s = readStore(this);
    return plain({ world: s.world, settings: s.settings, nextVehicleId: s.nextVehicleId });
  }

  private storeCall(func: string, args: Args): Json {
    switch (func) {
      case 'dispatch':
        return this.runAction(args);
      case 'batch': {
        if (!Array.isArray(args)) throw new Error('batch expects an array of actions');
        return args.map((a) => this.runAction(a));
      }
      case 'query': {
        const type = args?.type;
        if (type === 'snapshot') return this.snapshot();
        if (type === 'checkCanCraft') return this.inStore(() => checkCanCraft(args.recipeId));
        const q = QUERIES[type];
        if (!q) throw new Error(`bad query: unknown variant \`${String(type)}\``);
        return plain(this.inStore(() => q(useLegacy.getState(), args)));
      }
      case 'snapshot':
        return this.snapshot();
      case 'recipes':
        return plain(CRAFTING_RECIPES);
      case 'createTool':
        return plain(createTool(args?.type, args?.tier));
      case 'world':
        return plain(readStore(this).world);
      case 'patch_world':
      case 'patch_player':
        if (args === null || typeof args !== 'object' || Array.isArray(args)) throw new Error('patch must be a JSON object');
        this.patchWorld(args, func === 'patch_player');
        return null;
      case 'take_log': {
        const out = this.log;
        this.log = [];
        return out;
      }
      case 'set_now':
        if (typeof args !== 'number') throw new Error('set_now expects a number (ms)');
        this.nowMs = args;
        return null;
      case 'reseed':
        if (typeof args !== 'number') throw new Error('reseed expects an unsigned integer');
        this.seed = args >>> 0;
        this.rng = new Rng(this.seed);
        return null;
      default:
        throw new Error(`unknown function store.${func}`);
    }
  }

  // ---------------------------------------------------------------- economy / crafting

  private economyCall(func: string, args: Args): Json {
    switch (func) {
      case 'demandMultiplierForVolume':
        return demandMultiplierForVolume(num(args, 'volume'));
      case 'volumeSoldInWindow':
        return volumeSoldInWindow(args?.sales ?? [], num(args, 'today'), args?.windowDays ?? 7);
      default:
        break;
    }
    if (!this.economy) {
      this.economy = new (EconomySystem as unknown as new () => EconomySystem)();
    }
    const e = this.economy;
    return withClock(this.rng, () => this.nowMs, () => {
      switch (func) {
        case 'noteSale':
          e.noteSale(text(args, 'itemId'), num(args, 'quantity'));
          return null;
        case 'advanceDay':
          e.advanceDay(args?.season);
          return null;
        case 'getPrice':
          return e.getPrice(text(args, 'itemId'));
        case 'getTrend':
          return e.getTrend(text(args, 'itemId'));
        case 'sellItem':
          return e.sellItem(text(args, 'itemId'), num(args, 'quantity'));
        case 'getRecentSoldVolume':
          return e.getRecentSoldVolume(text(args, 'itemId'));
        case 'getDemandMultiplier':
          return e.getDemandMultiplier(text(args, 'itemId'));
        case 'getSaveData':
          return plain(e.getSaveData());
        case 'loadSaveData':
          e.loadSaveData(args);
          return null;
        default:
          throw new Error(`unknown function economy.${func}`);
      }
    });
  }

  private craftingCall(func: string, args: Args): Json {
    const inventory = args?.inventory ?? [];
    const inputs = args?.inputs ?? {};
    switch (func) {
      case 'count':
        return countCraftingInput(inventory, text(args, 'inputId'));
      case 'has':
        return hasCraftingInputs(inventory, inputs);
      case 'consume':
        return plain(consumeCraftingInputs(inventory, inputs));
      default:
        throw new Error(`unknown function crafting.${func}`);
    }
  }

  // ---------------------------------------------------------------- persistence

  private persistCall(func: string, args: Args): Json {
    if (typeof args?.now === 'number') this.nowMs = args.now;
    const p = this.persist;
    const kv = this.kv;
    const world = () => args?.world ?? null;
    switch (func) {
      case 'load_store':
        if (args === null || typeof args !== 'object') throw new Error('load_store expects an object');
        kv.mem = new Map(Object.entries(args).filter(([, v]) => typeof v === 'string') as Array<[string, string]>);
        return null;
      case 'take_writes': {
        const out = kv.writes;
        kv.writes = [];
        return out;
      }
      default:
        break;
    }
    setStoreOverride(kv);
    try {
      return withClock(this.rng, () => this.nowMs, () => {
        switch (func) {
          case 'initialize':
            p.initialize();
            return null;
          case 'setCloudEndpoint':
            p.setCloudEndpoint(text(args, 'endpoint'));
            return null;
          case 'getCloudEndpoint':
            return p.getCloudEndpoint();
          case 'deviceId':
            return p.getDeviceId();
          case 'saveWorld':
            p.saveWorld(world());
            return null;
          case 'listSlots':
            return plain(p.listSlots());
          case 'loadWorld':
            return plain(p.loadWorld(text(args, 'worldId')));
          case 'createSaveSlot':
            return plain(p.createSaveSlot(world()));
          case 'getSaveSlots':
            return plain(p.getSaveSlots());
          case 'listLocalSlots':
            return plain(p.listLocalSlots());
          case 'saveLocalSlot': {
            const options: { farmName?: string; thumbnailDataUrl?: string } = {};
            if (typeof args?.farmName === 'string') options.farmName = args.farmName;
            if (typeof args?.thumbnailDataUrl === 'string') options.thumbnailDataUrl = args.thumbnailDataUrl;
            return plain(p.saveLocalSlot(num(args, 'slotId'), world(), options));
          }
          case 'loadLocalSlot':
            return plain(p.loadLocalSlot(num(args, 'slotId')));
          case 'deleteLocalSlot':
            p.deleteLocalSlot(num(args, 'slotId'));
            return null;
          case 'materializeSlotCards':
            return plain(p.materializeSlotCards());
          case 'deleteSaveSlot':
            p.deleteSaveSlot(text(args, 'worldId'));
            return null;
          case 'beginCloudSync':
            return p.beginCloudSync();
          case 'cloudSyncRequest':
            return plain(p.cloudSyncRequest(world(), this.nowMs));
          case 'finishCloudSync':
            return p.finishCloudSync(this.nowMs, typeof args?.error === 'string' ? args.error : undefined);
          case 'cloudRestoreUrl':
            return p.cloudRestoreUrl(text(args, 'worldId'));
          case 'finishCloudRestore':
            return plain(p.finishCloudRestore(args?.response ?? null));
          case 'getSyncStatus':
            return plain(p.getSyncStatus());
          case 'exportSave':
            return p.exportSave(text(args, 'worldId'));
          case 'importSave':
            return plain(p.importSave(text(args, 'source')));
          case 'clearAllData':
            p.clearAllData();
            return null;
          case 'saveSetting':
            p.saveSetting(text(args, 'key'), text(args, 'value'));
            return null;
          case 'getSetting':
            return p.getSetting(text(args, 'key'));
          case 'saveEconomyState':
            p.saveEconomyState(args?.state ?? null);
            return null;
          case 'loadEconomyState':
            return plain(p.loadEconomyState());
          case 'localSlotCardContent':
            return plain(localSlotCardContent(args?.slot ?? null));
          default:
            throw new Error(`unknown function persist.${func}`);
        }
      });
    } finally {
      setStoreOverride(null);
    }
  }

  // ---------------------------------------------------------------- engine / wind

  private engineCall(func: string, args: Args): Json {
    if (func === 'init') {
      const c = args?.config;
      const config = c && typeof c === 'object' ? c : undefined;
      this.engine = new GameEngineCore(config, this.engineRng.next());
      return null;
    }
    switch (func) {
      case 'cropSprite':
        return getCropSpriteForStage(text(args, 'cropType'), args?.stage ?? NaN);
      case 'cropSprites': {
        if (!Array.isArray(args?.items)) throw new Error('missing array argument items');
        return args.items.map((it: Args) => getCropSpriteForStage(it?.cropType ?? '', it?.stage ?? NaN));
      }
      case 'weatherOverlay':
        return weatherOverlay(text(args, 'kind'));
      case 'damSprite':
        return damSprite(text(args, 'type'));
      case 'distanceSq':
        return distanceSq(args.a, args.b);
      default:
        break;
    }
    const e = this.engine;
    if (!e) throw new Error('engine not initialised: call engine.init first');
    switch (func) {
      case 'start':
        return e.start(num(args, 'perfNow'), num(args, 'dateNow'));
      case 'stop':
        e.stop();
        return null;
      case 'pause':
        e.pause(num(args, 'dateNow'));
        return null;
      case 'resume':
        e.resume(num(args, 'dateNow'));
        return null;
      case 'beginFrame':
        return e.beginFrame(num(args, 'timestamp'));
      case 'fixedUpdates': {
        const count = num(args, 'count');
        const step = num(args, 'step');
        const hasWorld = args?.hasWorld === true;
        return Array.from({ length: count }, () => e.fixedUpdate(step, hasWorld));
      }
      case 'endFrame':
        return e.endFrame(num(args, 'timestamp'));
      case 'setCameraTarget':
        e.setCameraTarget(args.target, args.lerpSpeed ?? 0.1);
        return null;
      case 'updateCamera':
        return e.updateCamera(num(args, 'x'), num(args, 'y'));
      case 'getGameTime':
        return e.getGameTime();
      case 'getStats':
        return e.getStats();
      case 'setRenderedObjects':
        e.stats.renderedObjects = num(args, 'count');
        return null;
      case 'regenerateTerrain':
        e.terrainSeed = this.engineRng.next();
        return null;
      case 'terrainTiles':
        return terrainTiles(e.terrainSeed, num(args, 'mapW'), num(args, 'mapH'));
      default:
        throw new Error(`unknown function engine.${func}`);
    }
  }

  private windCall(func: string, args: Args): Json {
    // The legacy enable()/disable() also start/stop Web Audio; the live WindSystem owns audio, so only the flag moves.
    const w = this.wind as unknown as { active: boolean };
    switch (func) {
      case 'enable':
        w.active = true;
        return null;
      case 'disable':
      case 'stop':
        w.active = false;
        return null;
      case 'update':
        this.windUpdate(num(args, 'dt'));
        return null;
      case 'addParticle':
        this.wind.addParticle(args);
        return null;
      case 'getParticles':
        return plain(this.wind.getParticles());
      case 'getWindAt':
        return plain(this.wind.getWindAt(num(args, 'x'), num(args, 'y')));
      default:
        throw new Error(`unknown function wind.${func}`);
    }
  }

  windUpdate(dt: number): void {
    withClock(this.engineRng, null, () => this.wind.update(dt));
  }

  windAt(x: number, y: number): Float64Array {
    const v = this.wind.getWindAt(x, y);
    return Float64Array.of(v.x, v.y, v.strength);
  }

  synth(kind: string, seconds: number, sampleRate: number, season: string): Float32Array {
    return synthesize(this.audioRng, kind, seconds, sampleRate, season);
  }
}
