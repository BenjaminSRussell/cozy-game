import { it } from 'vitest';
import { mulberry32, writeGolden } from '../helper';
import { PersistenceManager, localSlotCardContent } from '@base/src/systems/PersistenceManager';

function installStorage() {
  const memory = new Map<string, string>();
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true,
    value: {
      getItem: (k: string) => memory.get(k) ?? null,
      setItem: (k: string, v: string) => { memory.set(k, String(v)); },
      removeItem: (k: string) => { memory.delete(k); },
      clear: () => memory.clear(),
      key: (i: number) => Array.from(memory.keys())[i] ?? null,
      get length() { return memory.size; },
    },
  });
  return memory;
}

async function run(seed: number, ops: any[]) {
  const memory = installStorage();
  const realRandom = Math.random, realNow = Date.now, realErr = console.error;
  let clock = 0;
  Math.random = mulberry32(seed);
  Date.now = () => clock;
  console.error = () => undefined;
  try {
    const pm: any = new PersistenceManager();
    const out: any[] = [];
    for (const op of ops) {
      clock = op.now ?? clock;
      let result: unknown = null;
      switch (op.op) {
        case 'init': await pm.initialize(); result = pm.deviceId; break;
        case 'save': await pm.saveWorld(op.world); break;
        case 'listSlots': result = pm.listSlots(); break;
        case 'load': result = await pm.loadWorld(op.id); break;
        case 'create': result = await pm.createSaveSlot(op.world); break;
        case 'getSlots': result = await pm.getSaveSlots(); break;
        case 'saveLocal': result = await pm.saveLocalSlot(op.slot, op.world, op.options); break;
        case 'listLocal': result = pm.listLocalSlots(); break;
        case 'loadLocal': result = await pm.loadLocalSlot(op.slot); break;
        case 'deleteLocal': await pm.deleteLocalSlot(op.slot); break;
        case 'materialize': result = await pm.materializeSlotCards(); break;
        case 'delete': await pm.deleteSaveSlot(op.id); break;
        case 'export': result = await pm.exportSave(op.id); break;
        case 'import': result = await pm.importSave(op.source); break;
        case 'setting': await pm.saveSetting(op.key, op.value); break;
        case 'getSetting': result = await pm.getSetting(op.key); break;
        case 'saveEconomy': await pm.saveEconomyState(op.state); break;
        case 'loadEconomy': result = await pm.loadEconomyState(); break;
        case 'cards': result = pm.listLocalSlots().map((s: any) => localSlotCardContent(s)); break;
        case 'clear': await pm.clearAllData(); break;
        case 'status': result = pm.getSyncStatus(); break;
      }
      out.push({ result: JSON.parse(JSON.stringify(result ?? null)), store: Object.fromEntries(Array.from(memory.entries()).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) });
    }
    return out;
  } finally {
    Math.random = realRandom; Date.now = realNow; console.error = realErr;
    delete (globalThis as any).localStorage;
  }
}

const world = (id: string, extra: any = {}) => ({
  id, createdAt: 1000, lastPlayedAt: 2000, player: { name: `P-${id}`, level: 3, coins: 150, playTime: 3725, stats: { total_play_time: 600000 } },
  farmPlots: [{ x: 1, y: 2 }], buildings: [], season: 'autumn', totalDaysPlayed: 130, ...extra,
});

it('persistence golden', async () => {
  const w1 = world('w1', { farmName: 'Sunny Acres' });
  const w2 = world('w2', { thumbnail: 'data:image/png;base64,AAA', date: 'Custom Date' });
  const w3 = world('w3', { player: { name: 'Old', level: 1 }, season: undefined, totalDaysPlayed: undefined });
  const w4: any = { id: 'w4', createdAt: 5, lastPlayedAt: 6 };
  const oldSave = { id: 'old', player: { name: 'X' } };
  const sequences: any[][] = [
    [
      { op: 'init', now: 1_700_000_000_123 },
      { op: 'save', world: w1, now: 10_000 }, { op: 'listSlots' }, { op: 'create', world: w1, now: 10_500 },
      { op: 'save', world: { ...w1, player: { ...w1.player, level: 9 } }, now: 20_000 }, { op: 'getSlots' }, { op: 'listSlots' },
      { op: 'load', id: 'w1' }, { op: 'load', id: 'nope' },
      { op: 'saveLocal', slot: 1, world: w1, options: { thumbnailDataUrl: 'data:image/png;base64,Zm9v' }, now: 30_000 },
      { op: 'saveLocal', slot: 2, world: w2, options: { farmName: '  Bee Farm  ' }, now: 31_000 },
      { op: 'saveLocal', slot: 3, world: w3, now: 32_000 }, { op: 'saveLocal', slot: 4, world: w3 }, { op: 'saveLocal', slot: 0, world: w3 },
      { op: 'saveLocal', slot: 1, world: w1, now: 33_000 },
      { op: 'listLocal' }, { op: 'cards' }, { op: 'loadLocal', slot: 2 }, { op: 'loadLocal', slot: 9 },
      { op: 'deleteLocal', slot: 3 }, { op: 'listLocal' }, { op: 'deleteLocal', slot: 1 }, { op: 'listLocal' },
      { op: 'export', id: 'w2' }, { op: 'export', id: 'zzz' },
      { op: 'setting', key: 'volume', value: '0.5' }, { op: 'getSetting', key: 'volume' }, { op: 'getSetting', key: 'none' },
      { op: 'setting', key: 'empty', value: '' }, { op: 'getSetting', key: 'empty' },
      { op: 'saveEconomy', state: { prices: { wheat: 3.5 }, n: 2 } }, { op: 'loadEconomy' },
      { op: 'delete', id: 'w1' }, { op: 'listSlots' }, { op: 'getSlots' },
      { op: 'clear' }, { op: 'listSlots' }, { op: 'listLocal' }, { op: 'status' },
    ],
    [
      { op: 'save', world: oldSave, now: 1 }, { op: 'save', world: w4, now: 2 }, { op: 'load', id: 'old' }, { op: 'load', id: 'w4' },
      { op: 'init', now: 777 }, { op: 'init', now: 888 },
      { op: 'materialize' }, { op: 'listLocal' },
      { op: 'import', source: JSON.stringify(w2), now: 50 }, { op: 'getSlots' },
      { op: 'import', source: 'data:application/json,' + encodeURIComponent(JSON.stringify(w1)), now: 60 },
      { op: 'import', source: 'not json', now: 70 }, { op: 'import', source: 'data:bad', now: 71 },
      { op: 'materialize' }, { op: 'cards' }, { op: 'listSlots' }, { op: 'getSlots' },
      { op: 'saveLocal', slot: 2, world: w3, now: 80 }, { op: 'deleteLocal', slot: 2 }, { op: 'listSlots' },
    ],
  ];
  const cases = [];
  for (const [i, ops] of sequences.entries()) cases.push({ input: { seed: 11 + i, ops }, output: await run(11 + i, ops) });
  writeGolden('persistence_manager', cases);
});
