import { it } from 'vitest';
import { plain, withSeed, writeGolden } from '../helper';
import { CoreSystemsManager } from '@base/src/systems/CoreSystemsManager';

const tzAt = (now: number) => -new Date(now).getTimezoneOffset();
const midAt = (now: number) => new Date(now).setHours(0, 0, 0, 0);
const H = 3600_000, D = 24 * H;

function run(input: { seed: number; start: number; ops: any[] }) {
  return withSeed(input.seed, () => {
    Date.now = () => input.start;
    const m = new CoreSystemsManager();
    const out: any[] = [];
    const snap = (result: any) => out.push(plain({ result, save: m.save(), progress: m.getPlayerProgress(), checklist: m.getDailyChecklist(), player: m.savePlayerData(), coins: m.getPlayerCurrency(), time: m.getFormattedTime(), stats: [m.getResourceStats(), m.getInventoryStats(), m.getEconomyStats()] }));
    snap(null);
    for (const op of input.ops) {
      let result: any = null;
      Date.now = () => op.now;
      switch (op.op) {
        case 'update': m.update(16); break;
        case 'mine': result = m.mineRock(op.id); break;
        case 'fossil': result = m.excavateFossil(op.id); break;
        case 'tree': result = m.harvestTree(op.id); break;
        case 'fish': result = m.fish(op.id); break;
        case 'forage': result = m.forage(op.id); break;
        case 'buy': result = m.buyItem('general_store', op.id, op.qty); break;
        case 'sell': result = m.sellItem('general_store', op.id, op.qty); break;
        case 'check': result = m.checkDailyChecklist(); break;
        case 'area': result = m.getResourcesInArea(op.center, op.radius); break;
        case 'reload': m.load(JSON.parse(JSON.stringify(m.save()))); m.loadPlayerData(JSON.parse(JSON.stringify(m.savePlayerData()))); break;
      }
      snap(result);
    }
    return out;
  });
}

it('core systems golden', () => {
  const cases: any[] = [];
  [Date.UTC(2024, 3, 12, 10, 0), Date.UTC(2024, 9, 30, 23, 0)].forEach((start, k) => {
    const ops: any[] = [];
    let now = start;
    for (let i = 0; i < 70; i++) {
      now += [15 * 60_000, 2 * H, D + H, 4 * D, 800][i % 5];
      ops.push({ op: 'update', now, tz: tzAt(now), mid: midAt(now) });
      ops.push({ op: 'mine', id: `rock_${i % 6}`, now }, { op: 'fossil', id: `fossil_${i % 4}`, now });
      ops.push({ op: 'tree', id: `tree_${i % 20}`, now }, { op: 'fish', id: `fishing_${i % 12}`, now }, { op: 'forage', id: `forageable_${(i * 7) % 30}`, now });
      if (i % 6 === 1) ops.push({ op: 'buy', id: 'wheat_seeds', qty: 2, now }, { op: 'sell', id: 'oak_wood', qty: 1, now }, { op: 'check', now });
      if (i % 9 === 2) ops.push({ op: 'area', center: { x: 100, y: 100 }, radius: 80, now });
      if (i % 20 === 19) ops.push({ op: 'reload', now });
    }
    const input = { seed: 70 + k, start, tz: tzAt(start), mid: midAt(start), ops };
    cases.push({ input, output: run(input) });
  });
  writeGolden('core_systems', cases);
});
