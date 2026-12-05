import { it, vi } from 'vitest';

// The game store persists through localStorage; install a memory shim before it loads.
vi.hoisted(() => {
  const memory = new Map<string, string>();
  const storage = {
    getItem: (key: string) => memory.get(key) ?? null,
    setItem: (key: string, value: string) => { memory.set(key, String(value)); },
    removeItem: (key: string) => { memory.delete(key); },
    clear: () => { memory.clear(); },
    key: (index: number) => Array.from(memory.keys())[index] ?? null,
    get length() { return memory.size; },
  };
  Object.defineProperty(globalThis, 'localStorage', { value: storage, configurable: true });
});

import { mulberry32, withSeed, writeGolden } from '../helper';
import { createTool, useGameStore, CRAFTING_RECIPES } from '@base/src/store/gameStore';

// Seeded multi-step action sequences against the REAL zustand store (original TS). Every step records the
// action, its result, the console.log lines it produced, and the full store snapshot after it.

const DEFAULTS = JSON.parse(JSON.stringify(useGameStore.getState().settings));
const snapshot = () => {
  const s = useGameStore.getState();
  return JSON.parse(JSON.stringify(
    { world: s.world, settings: s.settings, nextVehicleId: s.nextVehicleId },
    (_k, v) => (v instanceof Set ? Array.from(v) : v),
  ));
};

type Op = Record<string, any>;

function applyOp(op: Op, setNow: (n: number) => void): any {
  const st: any = useGameStore.getState();
  switch (op.type) {
    case 'setNow': setNow(op.nowMs); return null;
    case 'patchWorld':
      useGameStore.setState((s: any) => (s.world ? { world: { ...s.world, ...op.patch } } : s));
      return null;
    case 'patchPlayer':
      useGameStore.setState((s: any) => (s.world ? { world: { ...s.world, player: { ...s.world.player, ...op.patch } } } : s));
      return null;
    case 'createNewGame': return st.createNewGame(op.playerName);
    case 'loadGame': st.loadGame(op.worldId); return null;
    case 'saveGame': st.saveGame(); return null; // async in TS, but runs synchronously
    case 'advanceTime': return st.advanceTime(op.minutes);
    case 'advanceSeason': return st.advanceSeason();
    case 'addItem': return st.addItem(op.item);
    case 'removeItem': return st.removeItem(op.itemId, op.quantity);
    case 'createFarmPlot': return st.createFarmPlot(op.position);
    case 'plantCrop': return st.plantCrop(op.plotId, op.cropType);
    case 'plantSeed': return st.plantSeed(op.tileX, op.tileY, op.seedItemId);
    case 'harvestCrop': return st.harvestCrop(op.plotId);
    case 'waterCrop': return st.waterCrop(op.plotId);
    case 'updateCropGrowth': return st.updateCropGrowth(op.deltaTime);
    case 'placeBuilding': return st.placeBuilding(op.building);
    case 'removeBuilding': return st.removeBuilding(op.buildingId);
    case 'customizeBuilding': return st.customizeBuilding(op.buildingId, op.customization);
    case 'createOreDeposit': return st.createOreDeposit(op.position, op.oreType, op.depth);
    case 'mineOre': return st.mineOre(op.depositId);
    case 'createWoodSource': return st.createWoodSource(op.position, op.treeType);
    case 'harvestWood': return st.harvestWood(op.sourceId);
    case 'addExperience': return st.addExperience(op.amount);
    case 'addCoins': return st.addCoins(op.amount);
    case 'unlockFeature': return st.unlockFeature(op.featureId);
    case 'purchaseLandExpansion': return st.purchaseLandExpansion(op.expansionId);
    case 'triggerWeatherEvent': return st.triggerWeatherEvent(op.weatherType, op.severity, op.center, op.radius);
    case 'updateWeatherEvents': return st.updateWeatherEvents(op.deltaTime);
    case 'buildDam': return st.buildDam(op.dam);
    case 'advanceNature': return st.advanceNature();
    case 'removeDam': return st.removeDam(op.damId);
    case 'applyWeatherDamage': return st.applyWeatherDamage(op.weatherEvent);
    case 'purchaseHome': return st.purchaseHome(op.homeType, op.position);
    case 'upgradeHome': return st.upgradeHome(op.homeId);
    case 'claimHomeBenefits': return st.claimHomeBenefits(op.homeId);
    case 'removeHome': return st.removeHome(op.homeId);
    case 'sellHarvestableCrops': return st.sellHarvestableCrops(op.plotIds);
    case 'sellInventoryItem': return st.sellInventoryItem(op.itemId, op.quantity);
    case 'updateMarketPrices': return st.updateMarketPrices();
    case 'updateSettings': return st.updateSettings(op.newSettings);
    case 'craftItem': return st.craftItem(op.recipeId);
    case 'repairTool': return st.repairTool(op.toolType);
    case 'processItem': return st.processItem(op.buildingId, op.itemId);
    case 'collectMachineOutput': return st.collectMachineOutput(op.buildingId);
    case 'applyFertilizer': return st.applyFertilizer(op.position, op.fertilizerType);
    case 'buyAnimal': return st.buyAnimal(op.animalType, op.buildingId);
    case 'careForAnimal': return st.careForAnimal(op.animalId, op.action);
    case 'collectAnimalProduct': return st.collectAnimalProduct(op.animalId);
    case 'setPlayerAnimation': return st.setPlayerAnimation(op.action);
    case 'buildRoad': return st.buildRoad(op.position, op.grade, op.lanes);
    case 'upgradeRoad': return st.upgradeRoad(op.position);
    case 'spawnVehicle': return st.spawnVehicle(op.vehicleType, op.position);
    case 'mountVehicle': return st.mountVehicle(op.vehicleId);
    case 'dismountVehicle': return st.dismountVehicle();
    case 'sleep': return st.sleep(op.passedOut);
    case 'syncExhaustion': return st.syncExhaustion();
    case 'movePlayer': return st.movePlayer(op.position);
    // getters
    case 'q:getCurrentHour': return st.getCurrentHour();
    case 'q:getCurrentMinute': return st.getCurrentMinute();
    case 'q:getInventoryItem': return st.getInventoryItem(op.itemId) ?? null;
    case 'q:getAvailableLandExpansions': return st.getAvailableLandExpansions();
    case 'q:getPurchasedLandExpansions': return st.getPurchasedLandExpansions();
    case 'q:getFloodProtection': return st.getFloodProtection(op.position);
    case 'q:getAvailableHomes': return st.getAvailableHomes();
    case 'q:getOwnedHomes': return st.getOwnedHomes();
    case 'q:getTotalHomeBenefits': return st.getTotalHomeBenefits();
    case 'q:getMarketPrices': return st.getMarketPrices();
    case 'q:getSellableItems': return st.getSellableItems();
    case 'q:checkCanCraft': return null; // exercised through craftItem; checkCanCraft is a module export
    default: throw new Error(`unknown op ${op.type}`);
  }
}

function runCase(input: { seed: number; genSeed: number; steps: number }) {
  const gen = mulberry32(input.genSeed);
  const pick = <T,>(xs: readonly T[]): T => xs[Math.floor(gen() * xs.length)];
  const int = (lo: number, hi: number) => lo + Math.floor(gen() * (hi - lo + 1));
  const chance = (p: number) => gen() < p;

  let now = 1_700_000_000_000;
  const setNow = (n: number) => { now = n; };
  const realNow = Date.now;
  const realLog = console.log;
  let logs: string[] = [];
  Date.now = () => now;
  console.log = (...args: unknown[]) => { logs.push(args.map(String).join(' ')); };

  const ops: Op[] = [];
  const steps: any[] = [];
  const run = (op: Op) => {
    ops.push(op);
    logs = [];
    const result = applyOp(op, setNow);
    steps.push({ result: result === undefined ? null : result, log: logs, state: op.type === 'setNow' ? null : snapshot() });
  };

  try {
    useGameStore.setState({ world: null, settings: JSON.parse(JSON.stringify(DEFAULTS)), nextVehicleId: 0 } as any, false);
    run({ type: 'setNow', nowMs: now });
    run({ type: 'createNewGame', playerName: 'Seeded' });

    const world = () => (useGameStore.getState() as any).world;
    const plots = () => (world()?.farmPlots ?? []) as any[];
    const itemIds = () => (world()?.player.inventory ?? []).map((i: any) => i.id) as string[];
    const cropTypes = ['wheat', 'carrot', 'tomato', 'corn', 'potato'];
    const seedIds = ['wheat_seeds', 'carrot_seeds', 'tomato_seeds', 'corn_seeds', 'bogus_seeds'];
    const homeTypes = ['cottage', 'ranch_house', 'forest_cabin', 'victorian_house', 'farmhouse', 'lake_house', 'mansion', 'treehouse_estate', 'beach_villa', 'greenhouse_home', 'windmill_residence', 'wizard_tower'];
    const toolTypes = ['hoe', 'axe', 'pickaxe', 'watering_can', 'scythe'];
    const resource = (id: string, type: string, quantity: number) => ({ id, name: id, type, quantity, sellValue: int(1, 50), spriteId: id, rarity: 'common' });

    for (let n = 0; n < input.steps; n += 1) {
      // Time moves between steps (sometimes not at all, so same-millisecond id collisions are covered).
      if (chance(0.85)) run({ type: 'setNow', nowMs: now + pick([1, 7, 1000, 60_000, 3_600_000, 86_400_000, 172_800_000]) + int(0, 50) });
      const w = world();
      const kind = int(0, 62);
      switch (kind) {
        case 0: case 1: run({ type: 'createFarmPlot', position: { x: int(0, 6), y: int(0, 6) } }); break;
        case 2: case 3: if (plots().length) run({ type: 'plantCrop', plotId: pick(plots()).id, cropType: pick(cropTypes) }); break;
        case 4: if (plots().length) run({ type: 'waterCrop', plotId: pick(plots()).id }); break;
        case 5: case 6: {
          // Force a crop to a random stage (including fractional/dead), then harvest or sell it.
          const ps = plots();
          if (ps.length) {
            const target = pick(ps);
            const next = ps.map((p: any) => (p.id === target.id && p.crop ? { ...p, crop: { ...p.crop, stage: pick([0, 1, 2, 2.3, 3, 4, 4, 5]), health: pick([100, 80, 29, 10]) } } : p));
            run({ type: 'patchWorld', patch: { farmPlots: next } });
            run(chance(0.5) ? { type: 'harvestCrop', plotId: target.id } : { type: 'sellHarvestableCrops', plotIds: ps.filter(() => chance(0.7)).map((p: any) => p.id) });
          }
          break;
        }
        case 7: case 8: run({ type: 'updateCropGrowth', deltaTime: pick([0.016, 1, 30]) }); break;
        case 9: case 10: case 11: run({ type: 'advanceTime', minutes: pick([1, 10, 59, 60, 300, 719.5, 1439, 1440, 1441, 2000, 2880]) }); break;
        case 12: run({ type: 'advanceSeason' }); break;
        case 13: case 14: run({ type: 'addItem', item: resource(pick(['wood', 'stone', 'iron', 'copper', 'gold', 'ore_iron', 'wheat', 'hay_x']), pick(['wood', 'stone', 'ore', 'crop']), int(1, 40)) }); break;
        case 15: run({ type: 'removeItem', itemId: itemIds().length && chance(0.8) ? pick(itemIds()) : 'missing', quantity: chance(0.3) ? undefined : int(1, 30) }); break;
        case 16: case 17: if (itemIds().length) run({ type: 'sellInventoryItem', itemId: pick(itemIds()), quantity: int(1, 25) }); break;
        case 18: run({ type: 'addCoins', amount: pick([100, -50, 2500]) }); break;
        case 19: run({ type: 'addExperience', amount: pick([100, 999, 1000, 2500, 9000, 12000]) }); break;
        case 20: run({ type: 'unlockFeature', featureId: pick(['a', 'b', 'c']) }); break;
        case 21: run({ type: 'createOreDeposit', position: { x: int(0, 9), y: int(0, 9) }, oreType: pick(['iron', 'copper', 'gold']), depth: int(1, 5) }); break;
        case 22: case 23: { const d = (w?.oreDeposits ?? []) as any[]; if (d.length) run({ type: 'mineOre', depositId: pick(d).id }); break; }
        case 24: run({ type: 'createWoodSource', position: { x: int(0, 9), y: int(0, 9) }, treeType: pick(['oak', 'pine']) }); break;
        case 25: case 26: { const d = (w?.woodSources ?? []) as any[]; if (d.length) run({ type: 'harvestWood', sourceId: pick(d).id }); break; }
        case 27: run({ type: 'purchaseLandExpansion', expansionId: `expansion_${int(1, 5)}` }); break;
        case 28: run({ type: 'triggerWeatherEvent', weatherType: pick(['drought', 'flood', 'rain', 'storm', 'normal']), severity: int(1, 5), center: { x: int(0, 8), y: int(0, 8) }, radius: int(1, 12) }); break;
        case 29: case 30: run({ type: 'updateWeatherEvents', deltaTime: pick([1, 60, 600, 5000]) }); break;
        case 31: { const e = (w?.activeWeatherEvents ?? []) as any[]; if (e.length) run({ type: 'applyWeatherDamage', weatherEvent: pick(e) }); else run({ type: 'applyWeatherDamage', weatherEvent: { id: 'w', type: pick(['drought', 'flood', 'rain', 'storm', 'normal']), startTime: now, duration: 60000, severity: int(1, 4), affectedArea: { center: { x: 3, y: 3 }, radius: 20 }, active: true } }); break; }
        case 32: run({ type: 'buildDam', dam: { id: `dam_${n}`, type: pick(['small_dam', 'medium_dam', 'large_dam']), position: { x: int(0, 8), y: int(0, 8), z: 0 }, rotation: 0, unlocked: true, level: 1, spriteId: 'dam', protectionLevel: int(1, 5), integrity: 100, maxFloodLevel: 3, protectedAreas: [], size: { x: int(1, 3), y: int(1, 3) }, operational: false } }); break;
        case 33: run({ type: 'advanceNature' }); break;
        case 34: run({ type: 'removeDam', damId: `dam_${int(0, input.steps)}` }); break;
        case 35: case 36: run({ type: 'patchPlayer', patch: { level: pick([1, 5, 20, 45]), coins: pick([50, 3000, 20000]) } }); run({ type: 'purchaseHome', homeType: pick(homeTypes), position: { x: int(0, 9), y: int(0, 9), z: 0 } }); break;
        case 37: { const h = (w?.homeBuildings ?? []) as any[]; if (h.length) run({ type: pick(['upgradeHome', 'claimHomeBenefits', 'removeHome']), homeId: pick(h).id }); break; }
        case 38: case 39: {
          run({ type: 'patchPlayer', patch: { level: 9, coins: 20000 } });
          run({ type: 'addItem', item: resource('wood', 'wood', 100) });
          run({ type: 'addItem', item: resource('stone', 'stone', 100) });
          run({ type: 'addItem', item: resource('iron', 'ore', 20) });
          run({ type: 'addItem', item: resource('copper', 'ore', 20) });
          run({ type: 'craftItem', recipeId: pick(CRAFTING_RECIPES).id });
          break;
        }
        case 40: run({ type: 'repairTool', toolType: pick(toolTypes) }); break;
        case 41: case 42: {
          const bType = pick(['preserves_jar', 'keg', 'sprinkler_basic', 'sprinkler_quality', 'sprinkler_iridium']);
          run({ type: 'placeBuilding', building: { id: `b_${n}`, type: bType, position: { x: int(0, 6), y: int(0, 6), z: 0 }, rotation: 0, unlocked: true, level: 1, spriteId: bType, ...(bType.startsWith('sprinkler') ? { automationType: bType } : {}) } });
          break;
        }
        case 43: {
          const bs = ((w?.buildings ?? []) as any[]).filter((b) => b.type === 'preserves_jar' || b.type === 'keg');
          if (bs.length) {
            const b = pick(bs);
            run({ type: 'addItem', item: { id: `crop_${n}`, name: 'Crop', type: 'crop', quantity: 3, sellValue: 10, spriteId: pick(['wheat', 'tomato', 'corn', 'carrot', 'potato']), rarity: 'common' } });
            run({ type: 'processItem', buildingId: b.id, itemId: `crop_${n}` });
            if (chance(0.5)) run({ type: 'advanceTime', minutes: pick([100, 300, 500]) });
            run({ type: 'collectMachineOutput', buildingId: b.id });
          }
          break;
        }
        case 44: { const ps = plots(); if (ps.length) { run({ type: 'addItem', item: resource(pick(['fertilizer_speed', 'fertilizer_quality', 'fertilizer_water']), 'decoration', 3) }); const p = pick(ps); run({ type: 'applyFertilizer', position: { x: Math.floor(p.position.x), y: Math.floor(p.position.y) }, fertilizerType: pick(['speed', 'quality', 'water']) }); } break; }
        case 45: { const bs = (w?.buildings ?? []) as any[]; if (bs.length) run({ type: 'buyAnimal', animalType: pick(['chicken', 'cow', 'sheep']), buildingId: pick(bs).id }); break; }
        case 46: case 47: { const a = (w?.animals ?? []) as any[]; if (a.length) { const an = pick(a); run(chance(0.5) ? { type: 'careForAnimal', animalId: an.id, action: pick(['pet', 'feed']) } : { type: 'collectAnimalProduct', animalId: an.id }); } break; }
        case 48: run({ type: 'setPlayerAnimation', action: pick(['idle', 'walk', 'hoe', 'water', 'axe', 'pickaxe']) }); break;
        case 49: run({ type: 'buildRoad', position: { x: int(0, 4), y: int(0, 4) }, grade: chance(0.3) ? undefined : pick(['gravel', 'paved']), lanes: chance(0.3) ? undefined : pick([1, 2]) }); break;
        case 50: run({ type: 'upgradeRoad', position: { x: int(0, 4), y: int(0, 4) } }); break;
        case 51: run({ type: 'spawnVehicle', vehicleType: pick(['tractor', 'truck']), position: { x: int(0, 9), y: int(0, 9), z: 0 } }); break;
        case 52: { const v = (w?.vehicles ?? []) as any[]; if (v.length) run({ type: 'mountVehicle', vehicleId: pick(v).id }); break; }
        case 53: run({ type: 'dismountVehicle' }); break;
        case 54: run({ type: 'sleep', passedOut: chance(0.5) ? undefined : chance(0.5) }); break;
        case 55: run({ type: 'patchPlayer', patch: { stamina: pick([0, 0, 25, 100]), isExhausted: pick([true, false]) } }); run({ type: 'syncExhaustion' }); break;
        case 56: run({ type: 'movePlayer', position: { x: pick([8, 12, 55, 50, int(0, 9)]), y: pick([9, 4, 45, 50, int(0, 9)]), z: int(0, 2) } }); break;
        case 57: run({ type: 'updateSettings', newSettings: pick([{ musicVolume: 0.2 }, { privacyMode: true, graphicsQuality: 'low' }, {}]) }); break;
        case 58: { const bs = (w?.buildings ?? []) as any[]; if (bs.length) run({ type: pick(['removeBuilding', 'customizeBuilding']), buildingId: pick(bs).id, customization: { primaryColor: '#fff', secondaryColor: '#000' } }); break; }
        case 59: run({ type: 'saveGame' }); break;
        case 60: {
          // Soil tiles + seeds: exercises plantSeed (season gating, tilled soil, seed spending).
          const tiles = [0, 1, 2, 3].map((i) => ({ position: { x: i, y: 1 }, state: pick(['tilled_dry', 'tilled_wet', 'grass']), walkable: pick([true, true, false]), ...(chance(0.5) ? { fertilizer: pick(['speed', 'quality', 'water']) } : {}) }));
          run({ type: 'patchWorld', patch: { tiles } });
          const seedId = pick(seedIds);
          run({ type: 'addItem', item: { id: seedId, name: seedId, type: 'seed', quantity: int(1, 3), sellValue: 5, spriteId: seedId, rarity: 'common' } });
          run({ type: 'plantSeed', tileX: int(0, 3), tileY: 1, seedItemId: seedId });
          break;
        }
        case 61: {
          run({ type: pick(['q:getCurrentHour', 'q:getCurrentMinute', 'q:getAvailableLandExpansions', 'q:getPurchasedLandExpansions', 'q:getAvailableHomes', 'q:getOwnedHomes', 'q:getTotalHomeBenefits', 'q:getMarketPrices', 'q:getSellableItems']) });
          run({ type: 'q:getFloodProtection', position: { x: int(0, 8), y: int(0, 8) } });
          if (itemIds().length) run({ type: 'q:getInventoryItem', itemId: pick(itemIds()) });
          break;
        }
        case 62: run({ type: 'createFarmPlot', position: { x: int(0, 3), y: int(7, 9) } }); break;
      }
    }
    // createTool is a module export: pin it too.
    ops.push({ type: 'createTool' });
    steps.push({ result: ['hoe', 'axe', 'pickaxe', 'watering_can', 'scythe'].flatMap((t) => ['wood', 'stone', 'iron', 'gold', 'diamond'].map((tier) => createTool(t as any, tier as any))), log: [], state: null });
  } finally {
    Date.now = realNow;
    console.log = realLog;
  }
  return { ops, steps };
}

it('store golden', () => {
  const cases: any[] = [];
  for (let c = 0; c < 28; c += 1) {
    const input = { seed: 1000 + c, genSeed: 77 + c * 13, steps: 90 };
    const { ops, steps } = withSeed(input.seed, () => runCase(input));
    cases.push({ input: { ...input, ops }, output: steps });
  }
  writeGolden('store', cases);
});
