/**
 * The native (Hermes) path end to end: WebAssembly is removed from the runtime, the loader picks the
 * TypeScript fallback core, and the app-level wrappers (zustand store, persistence, economy, wind, ui,
 * screen, math, iso) run the same scenario as on the WASM core with identical results.
 */
import { afterEach, describe, expect, it, vi } from 'vitest';
import { wasmReady } from '../wasm/loader';

const hasWasm = wasmReady();

const replacer = (_k: string, v: unknown) => (v instanceof Set ? Array.from(v) : v);
const plain = (v: unknown) => JSON.parse(JSON.stringify(v ?? null, replacer));

async function scenario(mode: 'wasm' | 'native') {
  vi.resetModules();
  vi.unstubAllGlobals();
  globalThis.localStorage.clear();
  if (mode === 'native') vi.stubGlobal('WebAssembly', undefined);
  expect(typeof WebAssembly === 'undefined').toBe(mode === 'native');

  let tick = 1_700_000_000_000;
  vi.spyOn(Date, 'now').mockImplementation(() => (tick += 37));

  const core = await import('../wasm');
  if (mode === 'native') {
    // What a native bundle does: the platform-split module hands the loader the fallback core.
    const native = await import('../wasm/nativeFallback.native');
    await core.bootWasm(7, { fallbackCore: native.loadNativeFallback() });
  } else {
    await core.bootWasm(7, { importModule: (url) => import(/* @vite-ignore */ url) });
  }
  expect(core.usingNativeFallback()).toBe(mode === 'native');

  const { useGameStore, initGameStore, batchActions, CRAFTING_RECIPES } = await import('../store/gameStore');
  initGameStore();
  const out: Record<string, unknown> = {};

  const s = () => useGameStore.getState();
  s().createNewGame('Hermes');
  s().createFarmPlot({ x: 3, y: 3 });
  const plotId = s().world!.farmPlots[0].id;
  s().plantCrop(plotId, 'wheat');
  s().waterCrop(plotId);
  batchActions(() => {
    for (let i = 0; i < 30; i += 1) {
      s().advanceTime(1.7);
      s().updateCropGrowth(1 / 60);
      s().updateWeatherEvents(1 / 60);
    }
  });
  s().addItem({ id: 'wood', name: 'Wood', type: 'wood', quantity: 12, sellValue: 2, spriteId: 'wood', rarity: 'common' } as never);
  out.removed = s().removeItem('wood', 2);
  out.sold = s().sellInventoryItem('wood', 3);
  s().addCoins(5000);
  s().movePlayer({ x: 5, y: 5, z: 0 });
  s().advanceTime(1500);
  s().updateSettings({ musicVolume: 0.4 });
  out.hour = s().getCurrentHour();
  out.recipes = CRAFTING_RECIPES.length;
  out.homes = s().getAvailableHomes();
  out.market = s().getMarketPrices();
  out.state = plain({ world: s().world, settings: s().settings, nextVehicleId: s().nextVehicleId });

  // persistence wrapper over the mirrored localStorage keys
  const { PersistenceManager } = await import('../systems/PersistenceManager');
  const pm = new PersistenceManager();
  await pm.initialize();
  await pm.saveWorld(s().world!);
  const slot = await pm.saveLocalSlot(1, s().world!, { farmName: 'Hermes Farm' });
  out.slots = plain(pm.listSlots());
  out.local = plain(await pm.listLocalSlots());
  out.loaded = plain(await pm.loadLocalSlot(1));
  out.slotCreated = plain(slot?.worldId);

  // economy
  const { EconomySystem } = await import('../systems/EconomySystem');
  const eco = EconomySystem.getInstance();
  eco.advanceDay('summer');
  eco.advanceDay('autumn');
  out.price = [eco.getPrice('wheat'), eco.getTrend('wheat'), eco.sellItem('wheat', 4), eco.getSaveData()];

  // wind field + audio beds
  const { WindSystem } = await import('../systems/WindSystem');
  const wind = WindSystem.getInstance();
  wind.update(0.5);
  wind.update(0.25);
  out.wind = [wind.getWindAt(3, 4), wind.getParticles().length];
  const wasm = await import('../wasm');
  const bed = wasm.game().synth('crickets', 0.05, 8000, '');
  out.bed = Array.from(bed).slice(0, 40).map((x) => Math.round(x * 1e5) / 1e5);

  // ui / screen / math / iso wrappers
  const ui = await import('../wasm/ui');
  const screen = await import('../wasm/screen');
  const math = await import('../wasm/math');
  const iso = await import('../wasm/iso');
  out.ui = [ui.getAmbientColor(1300), ui.shippingTotalLabel([]), ui.canonicalSeason('Fall'), ui.recipesAvailableLabel(4)];
  out.screen = [
    screen.hud(2),
    screen.hotbarSlotFromKey('Digit4'),
    screen.moveTick({
      velocity: { vx: 0, vy: 0 },
      keys: { KeyW: false, KeyA: false, KeyS: false, KeyD: true, ArrowUp: false, ArrowDown: false, ArrowLeft: false, ArrowRight: false },
      stick: { dx: 0, dy: 0 },
      position: { x: 10, y: 10, z: 0 },
      dt: 1 / 60,
    }),
    screen.footstepSurface(5, 5),
  ];
  out.math = [math.lerp(0, 10, 0.25), math.clamp(12, 0, 10), math.smoothstep(0.5)];
  out.iso = [iso.gridToScreen(3, 4, 64, 32), iso.screenToGrid(100, 50, 64, 32)];

  vi.restoreAllMocks();
  core.shutdownCoreForTests();
  return plain(out);
}

describe.skipIf(!hasWasm)('native fallback end to end (WebAssembly removed)', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it('runs the app store and wrappers on the TS core with the same results as WASM', async () => {
    const viaWasm = await scenario('wasm');
    const viaNative = await scenario('native');
    expect(viaNative).toEqual(viaWasm);
    expect(viaNative.sold).toBeGreaterThan(0);
    expect((viaNative.state as { world: { player: { name: string } } }).world.player.name).toBe('Hermes');
  });

  it('refuses to boot only when neither WebAssembly nor a fallback exists', async () => {
    vi.resetModules();
    vi.stubGlobal('WebAssembly', undefined);
    const core = await import('../wasm');
    await expect(core.bootWasm(1)).rejects.toThrow(/no native fallback/);
    const native = await import('./index');
    await expect(core.bootWasm(1, { fallbackCore: native })).resolves.toBeDefined();
    expect(core.usingNativeFallback()).toBe(true);
  });
});
