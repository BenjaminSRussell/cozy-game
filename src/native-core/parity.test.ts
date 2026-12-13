/**
 * TS fallback == Rust core. The same seeded action sequences go through the WASM `Game` (loaded from
 * web-pkg/cozy-wasm by src/wasm/test-setup.ts) and the TypeScript fallback `Game` (src/native-core, the
 * original game logic), and every response envelope plus the resulting snapshots must be identical.
 */
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { wasmExports, wasmReady } from '../wasm/loader';
import * as Native from './index';

const available = wasmReady();
// Locally the suite may skip when the wasm package has not been built. In CI (CI env set) the web job builds it
// first, so a missing package must fail the run instead of skipping it silently (review M2).
const inCi = Boolean(process.env.CI);
const d = describe.skipIf(!available && !inCi);

type G = { call(module: string, func: string, args: string): string };
interface Pair {
  wasm: G;
  native: G;
  /** Run one call on both cores, assert identical envelopes, return the (wasm) result. */
  run(module: string, func: string, args?: unknown, tol?: number): any;
}

function close(a: unknown, b: unknown, path: string, tol: number): void {
  if (typeof a === 'number' && typeof b === 'number') {
    if (a === b) return;
    const diff = Math.abs(a - b);
    if (diff > tol * Math.max(1, Math.abs(a), Math.abs(b))) throw new Error(`${path}: ${a} !== ${b}`);
    return;
  }
  if (Array.isArray(a) && Array.isArray(b)) {
    if (a.length !== b.length) throw new Error(`${path}: array length ${a.length} !== ${b.length}`);
    a.forEach((x, i) => close(x, b[i], `${path}[${i}]`, tol));
    return;
  }
  if (a && b && typeof a === 'object' && typeof b === 'object' && !Array.isArray(a) && !Array.isArray(b)) {
    const ka = Object.keys(a as object).sort();
    const kb = Object.keys(b as object).sort();
    if (ka.join('|') !== kb.join('|')) throw new Error(`${path}: keys [${ka}] !== [${kb}]`);
    for (const k of ka) close((a as any)[k], (b as any)[k], `${path}.${k}`, tol);
    return;
  }
  if (a !== b) throw new Error(`${path}: ${JSON.stringify(a)} !== ${JSON.stringify(b)}`);
}

function pair(seed: number): Pair {
  const wasm = new (wasmExports().Game)(seed) as unknown as G;
  const native = new Native.Game(seed) as unknown as G;
  return {
    wasm,
    native,
    run(module, func, args, tol = 1e-9) {
      const json = args === undefined ? '' : JSON.stringify(args);
      const w = JSON.parse(wasm.call(module, func, json));
      const n = JSON.parse(native.call(module, func, json));
      try {
        // Error texts differ (serde vs JS); both failing is parity.
        if ('err' in w || 'err' in n) {
          if (!('err' in w && 'err' in n)) {
            throw new Error(`one side failed: wasm=${JSON.stringify(w).slice(0, 200)} native=${JSON.stringify(n).slice(0, 200)}`);
          }
          return null;
        }
        close(w.ok, n.ok, `${module}.${func}`, tol);
      } catch (e) {
        throw new Error(`${(e as Error).message}\n  call ${module}.${func} ${JSON.stringify(args)?.slice(0, 300)}`);
      }
      return w.ok;
    },
  };
}

function lcg(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

// ------------------------------------------------------------------------------------------------ store

const resource = (id: string, type: string, quantity: number, sellValue: number) => ({
  id, name: id, type, quantity, sellValue, spriteId: id, rarity: 'common',
});

/** Seeded random action stream (the store golden's generator, at dispatcher level). */
function storeSequence(p: Pair, genSeed: number, steps: number): void {
  const gen = lcg(genSeed);
  const pick = <T,>(xs: readonly T[]): T => xs[Math.floor(gen() * xs.length)];
  const int = (lo: number, hi: number) => lo + Math.floor(gen() * (hi - lo + 1));
  const chance = (q: number) => gen() < q;
  let now = 1_700_000_000_000;
  const act = (a: Record<string, unknown>) => {
    p.run('store', 'dispatch', a);
    const log = p.run('store', 'take_log');
    expect(Array.isArray(log)).toBe(true);
    p.run('store', 'snapshot');
  };
  const world = () => JSON.parse(p.wasm.call('store', 'snapshot', '')).ok.world as any;
  const plots = () => (world()?.farmPlots ?? []) as any[];
  const itemIds = () => (world()?.player.inventory ?? []).map((i: any) => i.id) as string[];
  const cropTypes = ['wheat', 'carrot', 'tomato', 'corn', 'potato'];
  const seedIds = ['wheat_seeds', 'carrot_seeds', 'tomato_seeds', 'corn_seeds', 'bogus_seeds'];
  const homeTypes = ['cottage', 'ranch_house', 'forest_cabin', 'victorian_house', 'farmhouse', 'lake_house', 'mansion', 'treehouse_estate', 'beach_villa', 'greenhouse_home', 'windmill_residence', 'wizard_tower'];
  const toolTypes = ['hoe', 'axe', 'pickaxe', 'watering_can', 'scythe'];
  const recipes = JSON.parse(p.wasm.call('store', 'recipes', '')).ok as any[];
  p.run('store', 'recipes');
  for (const t of toolTypes) for (const tier of ['wood', 'stone', 'iron', 'gold', 'diamond']) p.run('store', 'createTool', { type: t, tier });

  act({ type: 'setNow', nowMs: now });
  act({ type: 'createNewGame', playerName: 'Seeded' });
  for (let n = 0; n < steps; n += 1) {
    if (chance(0.85)) act({ type: 'setNow', nowMs: (now += pick([1, 7, 1000, 60_000, 3_600_000, 86_400_000, 172_800_000]) + int(0, 50)) });
    const w = world();
    switch (int(0, 62)) {
      case 0: case 1: act({ type: 'createFarmPlot', position: { x: int(0, 6), y: int(0, 6) } }); break;
      case 2: case 3: if (plots().length) act({ type: 'plantCrop', plotId: pick(plots()).id, cropType: pick(cropTypes) }); break;
      case 4: if (plots().length) act({ type: 'waterCrop', plotId: pick(plots()).id }); break;
      case 5: case 6: {
        const ps = plots();
        if (ps.length) {
          const target = pick(ps);
          const next = ps.map((q: any) => (q.id === target.id && q.crop ? { ...q, crop: { ...q.crop, stage: pick([0, 1, 2, 2.3, 3, 4, 4, 5]), health: pick([100, 80, 29, 10]) } } : q));
          act({ type: 'patchWorld', patch: { farmPlots: next } });
          act(chance(0.5) ? { type: 'harvestCrop', plotId: target.id } : { type: 'sellHarvestableCrops', plotIds: ps.filter(() => chance(0.7)).map((q: any) => q.id) });
        }
        break;
      }
      case 7: case 8: act({ type: 'updateCropGrowth', deltaTime: pick([0.016, 1, 30]) }); break;
      case 9: case 10: case 11: act({ type: 'advanceTime', minutes: pick([1, 10, 59, 60, 300, 719.5, 1439, 1440, 1441, 2000, 2880]) }); break;
      case 12: act({ type: 'advanceSeason' }); break;
      case 13: case 14: act({ type: 'addItem', item: resource(pick(['wood', 'stone', 'iron', 'copper', 'gold', 'ore_iron', 'wheat', 'hay_x']), pick(['wood', 'stone', 'ore', 'crop']), int(1, 40), int(1, 50)) }); break;
      case 15: act({ type: 'removeItem', itemId: itemIds().length && chance(0.8) ? pick(itemIds()) : 'missing', ...(chance(0.3) ? {} : { quantity: int(1, 30) }) }); break;
      case 16: case 17: if (itemIds().length) act({ type: 'sellInventoryItem', itemId: pick(itemIds()), quantity: int(1, 25) }); break;
      case 18: act({ type: 'addCoins', amount: pick([100, -50, 2500]) }); break;
      case 19: act({ type: 'addExperience', amount: pick([100, 999, 1000, 2500, 9000, 12000]) }); break;
      case 20: act({ type: 'unlockFeature', featureId: pick(['a', 'b', 'c']) }); break;
      case 21: act({ type: 'createOreDeposit', position: { x: int(0, 9), y: int(0, 9) }, oreType: pick(['iron', 'copper', 'gold']), depth: int(1, 5) }); break;
      case 22: case 23: { const dep = (w?.oreDeposits ?? []) as any[]; if (dep.length) act({ type: 'mineOre', depositId: pick(dep).id }); break; }
      case 24: act({ type: 'createWoodSource', position: { x: int(0, 9), y: int(0, 9) }, treeType: pick(['oak', 'pine']) }); break;
      case 25: case 26: { const dep = (w?.woodSources ?? []) as any[]; if (dep.length) act({ type: 'harvestWood', sourceId: pick(dep).id }); break; }
      case 27: act({ type: 'purchaseLandExpansion', expansionId: `expansion_${int(1, 5)}` }); break;
      case 28: act({ type: 'triggerWeatherEvent', weatherType: pick(['drought', 'flood', 'rain', 'storm', 'normal']), severity: int(1, 5), center: { x: int(0, 8), y: int(0, 8) }, radius: int(1, 12) }); break;
      case 29: case 30: act({ type: 'updateWeatherEvents', deltaTime: pick([1, 60, 600, 5000]) }); break;
      case 31: {
        const e = (w?.activeWeatherEvents ?? []) as any[];
        act({ type: 'applyWeatherDamage', weatherEvent: e.length ? pick(e) : { id: 'w', type: pick(['drought', 'flood', 'rain', 'storm', 'normal']), startTime: now, duration: 60000, severity: int(1, 4), affectedArea: { center: { x: 3, y: 3 }, radius: 20 }, active: true } });
        break;
      }
      case 32: act({ type: 'buildDam', dam: { id: `dam_${n}`, type: pick(['small_dam', 'medium_dam', 'large_dam']), position: { x: int(0, 8), y: int(0, 8), z: 0 }, rotation: 0, unlocked: true, level: 1, spriteId: 'dam', protectionLevel: int(1, 5), integrity: 100, maxFloodLevel: 3, protectedAreas: [], size: { x: int(1, 3), y: int(1, 3) }, operational: false } }); break;
      case 33: act({ type: 'advanceNature' }); break;
      case 34: act({ type: 'removeDam', damId: `dam_${int(0, steps)}` }); break;
      case 35: case 36: act({ type: 'patchPlayer', patch: { level: pick([1, 5, 20, 45]), coins: pick([50, 3000, 20000]) } }); act({ type: 'purchaseHome', homeType: pick(homeTypes), position: { x: int(0, 9), y: int(0, 9), z: 0 } }); break;
      case 37: { const h = (w?.homeBuildings ?? []) as any[]; if (h.length) act({ type: pick(['upgradeHome', 'claimHomeBenefits', 'removeHome']), homeId: pick(h).id }); break; }
      case 38: case 39:
        act({ type: 'patchPlayer', patch: { level: 9, coins: 20000 } });
        act({ type: 'addItem', item: resource('wood', 'wood', 100, 3) });
        act({ type: 'addItem', item: resource('stone', 'stone', 100, 3) });
        act({ type: 'addItem', item: resource('iron', 'ore', 20, 9) });
        act({ type: 'addItem', item: resource('copper', 'ore', 20, 9) });
        act({ type: 'craftItem', recipeId: pick(recipes).id });
        p.run('store', 'query', { type: 'checkCanCraft', recipeId: pick(recipes).id });
        break;
      case 40: act({ type: 'repairTool', toolType: pick(toolTypes) }); break;
      case 41: case 42: {
        const bType = pick(['preserves_jar', 'keg', 'sprinkler_basic', 'sprinkler_quality', 'sprinkler_iridium']);
        act({ type: 'placeBuilding', building: { id: `b_${n}`, type: bType, position: { x: int(0, 6), y: int(0, 6), z: 0 }, rotation: 0, unlocked: true, level: 1, spriteId: bType, ...(bType.startsWith('sprinkler') ? { automationType: bType } : {}) } });
        break;
      }
      case 43: {
        const bs = ((w?.buildings ?? []) as any[]).filter((b) => b.type === 'preserves_jar' || b.type === 'keg');
        if (bs.length) {
          const b = pick(bs);
          act({ type: 'addItem', item: resource(`crop_${n}`, 'crop', 3, 10) });
          act({ type: 'processItem', buildingId: b.id, itemId: `crop_${n}` });
          if (chance(0.5)) act({ type: 'advanceTime', minutes: pick([100, 300, 500]) });
          act({ type: 'collectMachineOutput', buildingId: b.id });
        }
        break;
      }
      case 44: { const ps = plots(); if (ps.length) { act({ type: 'addItem', item: resource(pick(['fertilizer_speed', 'fertilizer_quality', 'fertilizer_water']), 'decoration', 3, 5) }); const q = pick(ps); act({ type: 'applyFertilizer', position: { x: Math.floor(q.position.x), y: Math.floor(q.position.y) }, fertilizerType: pick(['speed', 'quality', 'water']) }); } break; }
      case 45: { const bs = (w?.buildings ?? []) as any[]; if (bs.length) act({ type: 'buyAnimal', animalType: pick(['chicken', 'cow', 'sheep']), buildingId: pick(bs).id }); break; }
      case 46: case 47: { const a = (w?.animals ?? []) as any[]; if (a.length) { const an = pick(a); act(chance(0.5) ? { type: 'careForAnimal', animalId: an.id, action: pick(['pet', 'feed']) } : { type: 'collectAnimalProduct', animalId: an.id }); } break; }
      case 48: act({ type: 'setPlayerAnimation', action: pick(['idle', 'walk', 'hoe', 'water', 'axe', 'pickaxe']) }); break;
      case 49: act({ type: 'buildRoad', position: { x: int(0, 4), y: int(0, 4) }, ...(chance(0.3) ? {} : { grade: pick(['gravel', 'paved']) }), ...(chance(0.3) ? {} : { lanes: pick([1, 2]) }) }); break;
      case 50: act({ type: 'upgradeRoad', position: { x: int(0, 4), y: int(0, 4) } }); break;
      case 51: act({ type: 'spawnVehicle', vehicleType: pick(['tractor', 'truck']), position: { x: int(0, 9), y: int(0, 9), z: 0 } }); break;
      case 52: { const v = (w?.vehicles ?? []) as any[]; if (v.length) act({ type: 'mountVehicle', vehicleId: pick(v).id }); break; }
      case 53: act({ type: 'dismountVehicle' }); break;
      case 54: act({ type: 'sleep', ...(chance(0.5) ? {} : { passedOut: chance(0.5) }) }); break;
      case 55: act({ type: 'patchPlayer', patch: { stamina: pick([0, 0, 25, 100]), isExhausted: pick([true, false]) } }); act({ type: 'syncExhaustion' }); break;
      case 56: act({ type: 'movePlayer', position: { x: pick([8, 12, 55, 50, int(0, 9)]), y: pick([9, 4, 45, 50, int(0, 9)]), z: int(0, 2) } }); break;
      case 57: act({ type: 'updateSettings', newSettings: pick([{ musicVolume: 0.2 }, { privacyMode: true, graphicsQuality: 'low' }, {}]) }); break;
      case 58: { const bs = (w?.buildings ?? []) as any[]; if (bs.length) act({ type: pick(['removeBuilding', 'customizeBuilding']), buildingId: pick(bs).id, customization: { primaryColor: '#fff', secondaryColor: '#000' } }); break; }
      case 59: act({ type: 'saveGame' }); break;
      case 60: {
        const tiles = [0, 1, 2, 3].map((i) => ({ position: { x: i, y: 1 }, state: pick(['tilled_dry', 'tilled_wet', 'grass']), walkable: pick([true, true, false]), ...(chance(0.5) ? { fertilizer: pick(['speed', 'quality', 'water']) } : {}) }));
        act({ type: 'patchWorld', patch: { tiles } });
        const seedId = pick(seedIds);
        act({ type: 'addItem', item: { id: seedId, name: seedId, type: 'seed', quantity: int(1, 3), sellValue: 5, spriteId: seedId, rarity: 'common' } });
        act({ type: 'plantSeed', tileX: int(0, 3), tileY: 1, seedItemId: seedId });
        break;
      }
      case 61:
        for (const q of ['getCurrentHour', 'getCurrentMinute', 'getAvailableLandExpansions', 'getPurchasedLandExpansions', 'getAvailableHomes', 'getOwnedHomes', 'getTotalHomeBenefits', 'getMarketPrices', 'getSellableItems']) p.run('store', 'query', { type: q });
        p.run('store', 'query', { type: 'getFloodProtection', position: { x: int(0, 8), y: int(0, 8) } });
        if (itemIds().length) p.run('store', 'query', { type: 'getInventoryItem', itemId: pick(itemIds()) });
        p.run('store', 'query', { type: 'getInventoryItem', itemId: 'nope' });
        break;
      case 62: act({ type: 'createFarmPlot', position: { x: int(0, 3), y: int(7, 9) } }); break;
    }
  }
  p.run('store', 'world');
  p.run('store', 'query', { type: 'snapshot' });
}

d('store dispatcher parity', () => {
  for (let c = 0; c < 8; c += 1) {
    it(`seeded action sequence ${c}`, () => storeSequence(pair(1000 + c), 77 + c * 13, 90));
  }

  it('host controls: setWorld / setNextVehicleId / patch / reseed / batch', () => {
    const p = pair(5);
    p.run('store', 'batch', [{ type: 'setNow', nowMs: 5 }, { type: 'createNewGame', playerName: 'A' }, { type: 'addCoins', amount: 7 }]);
    const snap = p.run('store', 'snapshot');
    const p2 = pair(6);
    p2.run('store', 'dispatch', { type: 'setWorld', world: snap.world });
    p2.run('store', 'dispatch', { type: 'setNextVehicleId', value: 4 });
    p2.run('store', 'patch_player', { coins: 11, nickname: null });
    p2.run('store', 'patch_world', { weather: null });
    p2.run('store', 'reseed', 99);
    p2.run('store', 'dispatch', { type: 'spawnVehicle', vehicleType: 'tractor', position: { x: 1, y: 1, z: 0 } });
    p2.run('store', 'dispatch', { type: 'setWorld', world: null });
    p2.run('store', 'snapshot');
    p2.run('store', 'dispatch', { type: 'nope' });
    p2.run('store', 'query', { type: 'nope' });
    p2.run('nope', 'x');
    p2.run('sys', 'echo', { a: [1, 2] });
  });

  it('two games keep independent stores', () => {
    const a = pair(1);
    const b = pair(2);
    a.run('store', 'dispatch', { type: 'createNewGame', playerName: 'A' });
    b.run('store', 'dispatch', { type: 'createNewGame', playerName: 'B' });
    a.run('store', 'dispatch', { type: 'addCoins', amount: 100 });
    b.run('store', 'dispatch', { type: 'addCoins', amount: 5 });
    expect(JSON.parse(a.native.call('store', 'snapshot', '')).ok.world.player.name).toBe('A');
    expect(JSON.parse(b.native.call('store', 'snapshot', '')).ok.world.player.name).toBe('B');
    a.run('store', 'snapshot');
    b.run('store', 'snapshot');
  });

  const goldenFile = resolve(process.cwd(), 'parity/golden/store.json');
  // The web CI job generates parity/golden/store.json before `npm test`; in CI a missing golden is a failure, not a
  // skip, so the replay can't silently stop running (review M2).
  it.skipIf(!existsSync(goldenFile) && !inCi)('replays the store golden op streams (parity/golden/store.json)', () => {
    if (!existsSync(goldenFile)) {
      throw new Error(`missing ${goldenFile}: CI must generate the store golden before running vitest`);
    }
    const cases = JSON.parse(readFileSync(goldenFile, 'utf8')) as Array<{ input: { seed: number; ops: any[] } }>;
    for (const c of cases.slice(0, 6)) {
      const p = pair(c.input.seed);
      for (const op of c.input.ops) {
        if (op.type === 'createTool') continue;
        if (typeof op.type === 'string' && op.type.startsWith('q:')) {
          p.run('store', 'query', { ...op, type: op.type.slice(2) });
          continue;
        }
        p.run('store', 'dispatch', JSON.parse(JSON.stringify(op)));
        p.run('store', 'take_log');
        p.run('store', 'snapshot');
      }
    }
  });
});

// ------------------------------------------------------------------------------------------------ economy / crafting / persist

d('economy, crafting, persistence parity', () => {
  it('economy', () => {
    const p = pair(3);
    const ids = ['wheat', 'corn', 'potato', 'wood', 'stone', 'iron', 'pumpkin', 'strawberry', 'diamond', 'unknown'];
    const seasons = ['spring', 'summer', 'autumn', 'winter'];
    for (let i = 0; i < 70; i += 1) {
      p.run('store', 'set_now', 1_700_000_000_000 + i);
      p.run('economy', 'advanceDay', { season: seasons[Math.floor(i / 5) % 4] });
      if (i % 3 === 0) p.run('economy', 'sellItem', { itemId: ids[i % 10], quantity: 1 + (i % 12) });
      if (i % 4 === 1) p.run('economy', 'noteSale', { itemId: ids[(i * 3) % 10], quantity: (i % 5) + 0.7 });
      if (i % 5 === 2) for (const id of ids) for (const f of ['getPrice', 'getTrend', 'getDemandMultiplier', 'getRecentSoldVolume']) p.run('economy', f, { itemId: id });
      p.run('economy', 'getSaveData');
    }
    p.run('economy', 'loadSaveData', { prices: { wheat: 42 }, day: 5, sales: [{ itemId: 'wheat', day: 3, quantity: 10 }] });
    p.run('economy', 'getSaveData');
    p.run('economy', 'loadSaveData', {});
    p.run('economy', 'getSaveData');
    for (const v of [0, 1, 2.9, 10, 25, 26, 50, 100, -1, 0.5, 13]) p.run('economy', 'demandMultiplierForVolume', { volume: v });
    const sales = [{ day: 1, quantity: 3 }, { day: 5, quantity: 4 }, { day: 9, quantity: 2 }, { day: 10, quantity: -1 }];
    for (const t of [1, 5, 8, 9, 12]) p.run('economy', 'volumeSoldInWindow', { sales, today: t, windowDays: 7 });
  });

  it('crafting inputs', () => {
    const p = pair(1);
    const inventory = [
      { id: 'wood', name: 'Wood', type: 'wood', quantity: 5, sellValue: 1, spriteId: 'wood', rarity: 'common' },
      { id: 'iron', name: 'Iron', type: 'ore', quantity: 2, sellValue: 3, spriteId: 'iron', rarity: 'common' },
      { id: 'stone_b', name: 'Stone', type: 'stone', quantity: 4, sellValue: 2, spriteId: 'stone', rarity: 'common' },
    ];
    for (const inputs of [{ wood: 3 }, { wood: 9 }, { wood: 2, iron: 2 }, {}, { stone: 4 }]) {
      p.run('crafting', 'has', { inventory, inputs });
      p.run('crafting', 'consume', { inventory, inputs });
    }
    for (const inputId of ['wood', 'iron', 'stone', 'none']) p.run('crafting', 'count', { inventory, inputId });
  });

  it('persistence over a mirrored key/value store', () => {
    const p = pair(9);
    const writes = (): unknown => p.run('persist', 'take_writes');
    p.run('persist', 'load_store', {});
    p.run('persist', 'initialize', { now: 1_700_000_000_000 });
    writes();
    const worlds = ['a', 'b', 'c', 'd'].map((id, i) => {
      const g = pair(i + 1);
      g.run('store', 'dispatch', { type: 'setNow', nowMs: 1_700_000_000_000 + i });
      g.run('store', 'dispatch', { type: 'createNewGame', playerName: `P${id}` });
      g.run('store', 'dispatch', { type: 'addCoins', amount: 150 * i });
      return g.run('store', 'world');
    });
    p.run('persist', 'deviceId');
    p.run('persist', 'getCloudEndpoint');
    p.run('persist', 'setCloudEndpoint', { endpoint: 'https://example.test/sync' });
    p.run('persist', 'getCloudEndpoint');
    worlds.forEach((world, i) => {
      p.run('persist', 'saveWorld', { world, now: 1_700_000_001_000 + i });
      writes();
      p.run('persist', 'listSlots');
      p.run('persist', 'createSaveSlot', { world, now: 1_700_000_002_000 + i });
      writes();
    });
    p.run('persist', 'getSaveSlots');
    p.run('persist', 'loadWorld', { worldId: worlds[0].id });
    p.run('persist', 'loadWorld', { worldId: 'missing' });
    for (const slotId of [1, 2, 3, 4, 0]) {
      p.run('persist', 'saveLocalSlot', { slotId, world: worlds[slotId % 4], farmName: slotId === 2 ? 'Farm' : undefined, thumbnailDataUrl: slotId === 1 ? 'data:image/png;base64,AA' : undefined, now: 1_700_000_003_000 + slotId });
      writes();
      p.run('persist', 'loadLocalSlot', { slotId });
    }
    p.run('persist', 'listLocalSlots');
    p.run('persist', 'materializeSlotCards');
    writes();
    p.run('persist', 'deleteLocalSlot', { slotId: 2 });
    writes();
    p.run('persist', 'listLocalSlots');
    for (const slot of [null, JSON.parse(p.wasm.call('persist', 'listLocalSlots', '')).ok[0]]) p.run('persist', 'localSlotCardContent', { slot });
    const exported = p.run('persist', 'exportSave', { worldId: worlds[1].id });
    p.run('persist', 'importSave', { source: exported, now: 1_700_000_004_000 });
    writes();
    p.run('persist', 'importSave', { source: JSON.stringify(worlds[2]), now: 1_700_000_005_000 });
    p.run('persist', 'importSave', { source: 'not json' });
    p.run('persist', 'saveSetting', { key: 'volume', value: '0.5' });
    p.run('persist', 'getSetting', { key: 'volume' });
    p.run('persist', 'getSetting', { key: 'nothing' });
    p.run('persist', 'saveEconomyState', { state: { day: 3, prices: { wheat: 4 } } });
    p.run('persist', 'loadEconomyState');
    writes();
    // cloud state machine
    p.run('persist', 'beginCloudSync');
    p.run('persist', 'beginCloudSync');
    p.run('persist', 'cloudSyncRequest', { world: worlds[0], now: 1_700_000_006_000 });
    p.run('persist', 'finishCloudSync', { now: 1_700_000_006_500 });
    p.run('persist', 'getSyncStatus');
    p.run('persist', 'beginCloudSync');
    p.run('persist', 'finishCloudSync', { error: 'Cloud sync failed: Bad Gateway', now: 1_700_000_007_000 });
    p.run('persist', 'getSyncStatus');
    p.run('persist', 'cloudRestoreUrl', { worldId: 'w9' });
    p.run('persist', 'finishCloudRestore', { response: { data: worlds[3] }, now: 1_700_000_008_000 });
    p.run('persist', 'finishCloudRestore', { response: {} });
    writes();
    p.run('persist', 'clearAllData');
    writes();
    p.run('persist', 'load_store', {});
    p.run('persist', 'listSlots');
  });
});

// ------------------------------------------------------------------------------------------------ engine / wind / audio

d('engine, wind, audio parity', () => {
  it('engine frame loop, camera, terrain and sprite tables', () => {
    const p = pair(11);
    p.run('engine', 'init', { config: {} });
    p.run('engine', 'start', { perfNow: 1000, dateNow: 1_700_000_000_000 });
    p.run('engine', 'start', { perfNow: 5000, dateNow: 1_800_000_000_000 });
    let t = 1000;
    const rnd = lcg(4);
    for (let i = 0; i < 200; i += 1) {
      t += i % 17 === 0 ? 700 : 14 + rnd() * 6;
      const f = p.run('engine', 'beginFrame', { timestamp: t });
      const outs = p.run('engine', 'fixedUpdates', { count: f.steps, step: 1 / 60, hasWorld: i % 5 !== 0 });
      expect(Array.isArray(outs)).toBe(true);
      p.run('engine', 'endFrame', { timestamp: t });
      if (i === 60) p.run('engine', 'pause', { dateNow: 1_700_000_010_000 });
      if (i === 61) p.run('engine', 'resume', { dateNow: 1_700_000_017_500 });
      if (i === 70) p.run('engine', 'setCameraTarget', { target: { x: 5, y: 6, z: 0 }, lerpSpeed: 0.3 });
      if (i > 70) p.run('engine', 'updateCamera', { x: i, y: 2 * i });
      p.run('engine', 'getGameTime');
      p.run('engine', 'getStats');
    }
    p.run('engine', 'stop');
    p.run('engine', 'beginFrame', { timestamp: t + 100 });
    for (const [mw, mh] of [[128, 96], [64, 64], [100, 40]]) {
      p.run('engine', 'regenerateTerrain');
      p.run('engine', 'terrainTiles', { mapW: mw, mapH: mh });
    }
    p.run('engine', 'setRenderedObjects', { count: 12 });
    p.run('engine', 'init', { config: { timeScale: 2.5, enablePhysics: false, targetFPS: 30 } });
    p.run('engine', 'start', { perfNow: 0, dateNow: 0 });
    p.run('engine', 'beginFrame', { timestamp: 33 });
    p.run('engine', 'fixedUpdates', { count: 2, step: 1 / 60, hasWorld: true });
    for (const [type, stage] of [['wheat', 0], ['corn', 1.9], ['tomato', 2], ['x', 3.5], ['y', 4], ['z', 5], ['w', 7], ['v', -3], ['u', 0.2]] as const) p.run('engine', 'cropSprite', { cropType: type, stage });
    p.run('engine', 'cropSprites', { items: [{ cropType: 'wheat', stage: 0 }, { cropType: 'corn', stage: 4 }] });
    for (const kind of ['drought', 'flood', 'rain', 'storm', 'normal']) p.run('engine', 'weatherOverlay', { kind });
    for (const type of ['small_dam', 'medium_dam', 'large_dam', 'x']) p.run('engine', 'damSprite', { type });
    p.run('engine', 'distanceSq', { a: { x: 1, y: 2 }, b: { x: 4, y: 6 } });
    const q = pair(12);
    q.run('engine', 'start', { perfNow: 0, dateNow: 0 }); // not initialised: both fail
  });

  it('wind field and particles', () => {
    const p = pair(21);
    for (let i = 0; i < 120; i += 1) {
      p.run('wind', 'update', { dt: i % 5 === 0 ? 0.5 : 1 / 60 });
      if (i % 20 === 5) p.run('wind', 'getWindAt', { x: i * 0.7, y: 30 - i * 0.1 });
      if (i === 40) p.run('wind', 'disable');
      if (i === 45) p.run('wind', 'update', { dt: 1 });
      if (i === 50) p.run('wind', 'enable');
      if (i === 60) p.run('wind', 'addParticle', { x: 1, y: 2, z: 3, vx: 0, vy: 0, vz: 0, life: 2, maxLife: 2, type: 'exhaust', scale: 1, rotation: 0, rotationSpeed: 1 });
      p.run('wind', 'getParticles');
    }
    // direct typed exports share the same field
    const q = pair(22);
    const w = q.wasm as any;
    const n = q.native as any;
    for (let i = 0; i < 60; i += 1) {
      w.wind_update(0.05);
      n.wind_update(0.05);
      const a = Array.from(w.wind_at(i, i / 2) as Float64Array);
      const b = Array.from(n.wind_at(i, i / 2) as Float64Array);
      close(a, b, 'wind_at', 1e-9);
    }
    q.run('wind', 'getParticles');
  });

  it('synthesized audio beds', () => {
    const q = pair(33);
    const w = q.wasm as any;
    const n = q.native as any;
    for (const [kind, seconds, rate, season] of [
      ['bgm', 0.1, 8000, 'spring'], ['bgm', 0.1, 8000, 'summer'], ['bgm', 0.1, 8000, 'Fall'], ['bgm', 0.1, 8000, 'winter'], ['bgm', 0.05, 0, 'x'],
      ['rain', 0.2, 8000, ''], ['wind', 0.2, 8000, ''], ['crickets', 0.2, 8000, ''], ['thunder', 0.2, 8000, ''], ['ambientWind', 0.2, 8000, ''], ['rain', 0.001, 8000, ''],
    ] as const) {
      const a = Array.from(w.synth(kind, seconds, rate, season) as Float32Array);
      const b = Array.from(n.synth(kind, seconds, rate, season) as Float32Array);
      close(a, b, `synth ${kind}`, 1e-5);
    }
    expect(() => w.synth('nope', 1, 8000, '')).toThrow();
    expect(() => n.synth('nope', 1, 8000, '')).toThrow();
  });

  it('math and isometric projection exports', () => {
    const wm = wasmExports();
    for (const [a, b, t] of [[0, 10, 0.5], [-3, 4, 1.5], [1, 1, 0.3], [5, 100, -1]]) expect(Native.math_lerp(a, b, t)).toBeCloseTo(wm.math_lerp(a, b, t), 12);
    for (const [v, lo, hi] of [[5, 0, 3], [-2, 0, 3], [1, 0, 3]]) expect(Native.math_clamp(v, lo, hi)).toBe(wm.math_clamp(v, lo, hi));
    for (const t of [-1, 0, 0.25, 0.5, 1, 2]) expect(Native.math_smoothstep(t)).toBeCloseTo(wm.math_smoothstep(t), 12);
    for (const [x, y] of [[0, 0], [3, 4], [-2.5, 7.25], [100, 33]]) {
      close(Array.from(Native.iso_grid_to_screen(x, y, 64, 32)), Array.from(wm.iso_grid_to_screen(x, y, 64, 32)), 'iso', 1e-9);
      close(Array.from(Native.iso_screen_to_grid(x * 10, y * 7, 64, 32)), Array.from(wm.iso_screen_to_grid(x * 10, y * 7, 64, 32)), 'iso inv', 1e-9);
    }
  });
});

// ------------------------------------------------------------------------------------------------ ui / screen

d('ui and screen parity', () => {
  it('ui helpers', () => {
    const p = pair(1);
    for (const m of [0, 359, 360, 420, 479, 480, 600, 1019, 1020, 1100, 1199, 1200, 1300, 1439, 1500, 60, 120, 121, -5, null]) p.run('ui', 'ambientColor', { minutes: m });
    for (const kind of ['lantern', 'torch', 'lamp']) p.run('ui', 'placedLightRadius', { kind });
    const world = {
      buildings: [{ type: 'lantern', position: { x: 1, y: 2, z: 3 } }, { spriteId: 'torch_basic', position: { x: 4, y: 5 } }, { type: 'house', position: { x: 0, y: 0 } }],
      homeBuildings: [{ type: 'lamp_post', position: { x: 7, y: 7 } }],
    };
    p.run('ui', 'placedLightSources', { world });
    p.run('ui', 'placedLightSources', { world: null });
    for (const s of ['spring', 'Summer', ' fall ', 'winter', 'monsoon', '']) p.run('ui', 'canonicalSeason', { season: s });
    for (const h of [-1, 0, 1.99, 2, 8, 19.99, 20, 23.5, 24, 30, null]) p.run('ui', 'isCricketHour', { hour: h });
    for (const w of ['rain', 'rainy', 'storm', 'flood', 'sunny', 'Rain', '']) p.run('ui', 'isRainyWeather', { weather: w });
    for (const [pos, b] of [
      [{ x: 1.5, y: 1.5 }, [{ position: { x: 1, y: 1 }, dimensions: { x: 2, y: 2 } }]],
      [{ x: 3.5, y: 1.5 }, [{ position: { x: 1, y: 1 }, size: { x: 2, y: 2 } }]],
      [{ x: 1.2, y: 1.2 }, [{ position: { x: 1, y: 1 } }]],
      [{ x: 0, y: 0 }, null],
    ] as const) p.run('ui', 'isPlayerIndoors', { position: pos, buildings: b });
    const rows = [{ itemId: 'wheat', name: 'Wheat', quantity: 3, gold: 15 }, { itemId: 'corn', name: 'Corn', quantity: 1, gold: 1234.5 }];
    for (const dt of [0, 100, 359, 360, 1379, 1380, 1439, 1500, -60, 2900, null]) {
      for (const f of ['normalizeDayTime', 'isEndOfDay', 'minutesUntilNextSunrise']) p.run('ui', f, { dayTime: dt });
    }
    for (const g of [0, 5, 1234, 1234.5, 1e6, -3, null]) p.run('ui', 'formatShipmentGold', { gold: g });
    for (const r of [[], rows, null]) for (const f of ['shipmentGoldTotal', 'shippingSummaryView', 'shippingTotalLabel']) p.run('ui', f, { rows: r });
    for (const [c, t] of [[0, 100], [50, 100], [99.99, 100], [100, 100], [null, 5], [3, 0]] as const) for (const rm of [false, true]) p.run('ui', 'nextRollingTotal', { current: c, target: t, reducedMotion: rm });
    const recipes = JSON.parse(p.wasm.call('store', 'recipes', '')).ok;
    for (const level of [null, 1, 3, 10, 99]) p.run('ui', 'filterCraftingRecipesByLevel', { recipes, playerLevel: level });
    for (const c of [0, 1, 7]) p.run('ui', 'recipesAvailableLabel', { count: c });
  });

  it('screen logic (movement, hud, footsteps, dialogue)', () => {
    const p = pair(2);
    p.run('screen', 'hotbarSlotFromKey', { code: 'Digit3' });
    expect(p.run('screen', 'moveTick', {})).toBe(null); // no world: both reject
    p.run('store', 'dispatch', { type: 'createNewGame', playerName: 'Walker' });
    p.run('store', 'dispatch', { type: 'patchWorld', patch: { buildings: [{ id: 'h', type: 'house', position: { x: 11, y: 10, z: 0 }, dimensions: { x: 2, y: 1 }, rotation: 0, unlocked: true, level: 1, spriteId: 'house' }], currentWeather: 'rain' } });
    p.run('store', 'dispatch', { type: 'buildRoad', position: { x: 2, y: 2 }, grade: 'paved' });
    p.run('store', 'dispatch', { type: 'createFarmPlot', position: { x: 7, y: 7 } });
    p.run('store', 'dispatch', { type: 'addItem', item: resource('hay', 'crop', 50, 3) });
    const KEYS = ['KeyW', 'KeyA', 'KeyS', 'KeyD', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'];
    const rnd = lcg(8);
    for (const seed of [1, 2, 3]) {
      let held: string[] = [];
      let pos = { x: 9.5 + seed, y: 9.5, z: 1 };
      let vel = { vx: 0, vy: 0, exhausted: false };
      for (let i = 0; i < 300; i += 1) {
        if (i % 25 === 0) held = KEYS.filter(() => rnd() < 0.2);
        const keys = Object.fromEntries(KEYS.map((k) => [k, held.includes(k)]));
        const stick = i % 90 > 60 ? { dx: Math.round((rnd() * 2 - 1) * 100) / 100, dy: Math.round((rnd() * 2 - 1) * 100) / 100 } : { dx: 0, dy: 0 };
        vel = { ...vel, exhausted: i % 120 > 100 };
        const r = p.run('screen', 'moveTick', { velocity: vel, keys, stick, position: pos, dt: i % 37 === 0 ? 0 : i % 41 === 0 ? 0.5 : 1 / 60 });
        vel = { vx: r.vx, vy: r.vy, exhausted: vel.exhausted };
        pos = { x: r.x, y: r.y, z: r.z };
      }
    }
    for (const [x, y] of [[0.5, 0.5], [2.2, 2.9], [7.5, 7.5], [11.2, 10.5], [20, 20], [-1, -1]]) p.run('screen', 'footstepSurface', { x, y });
    for (const sel of [0, 3, 9, -1, 12]) p.run('screen', 'hud', { selected: sel });
    for (const c of ['Digit1', 'Digit9', 'Digit0', 'Numpad3', 'KeyW', '']) for (const k of [undefined, '1', 'a']) p.run('screen', 'hotbarSlotFromKey', { code: c, key: k });
    for (const dy of [0, 120, -40, null]) p.run('screen', 'hotbarWheelDelta', { deltaY: dy });
    for (const cur of [0, 5, 9, -2, 14]) for (const dl of [1, -1, 0, 120]) p.run('screen', 'cycleHotbarSlot', { current: cur, delta: dl });
    for (const i of [0, 4, 9, 10, -1, 5.9]) p.run('screen', 'selectHotbarSlot', { index: i });
    for (const v of [undefined, 'happy', 'sad', 'surprised', 'neutral', 'weird']) p.run('screen', 'dialogueExpression', { value: v });
    for (const ms of [0, 33, 1000, -5, null]) p.run('screen', 'dialogueCharsForElapsed', { elapsedMs: ms });
    for (const [line, typed, rm] of [['Hello there', 0, false], ['Hello there', 5, false], ['Hello', 99, false], ['Hello', 2, true], ['Hi', null, false]] as const) p.run('screen', 'revealedDialogueText', { line, typed, reducedMotion: rm });
    p.run('screen', 'dialogueOptionLabel', { index: 1, label: 'Yes' });
    for (const [rev, len, opt] of [[0, 10, false], [10, 10, false], [10, 10, true], [4, 30, true]] as const) p.run('screen', 'dialoguePressResult', { revealed: rev, lineLength: len, hasOptions: opt });
    for (const [c, e, l] of [[0, 5, 20], [8, 3, 20], [30, 40, 20]] as const) p.run('screen', 'nextTypedCount', { current: c, elapsedCount: e, lineLength: l });
  });
});
