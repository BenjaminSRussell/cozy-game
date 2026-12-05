import { it } from 'vitest';
import { plain, withSeed, writeGolden } from '../helper';
import { ResourceManager, ResourceType } from '@base/src/systems/ResourceManager';
import { TimeSystem } from '@base/src/systems/TimeSystem';

const tzAt = (now: number) => -new Date(now).getTimezoneOffset();
const midAt = (now: number) => new Date(now).setHours(0, 0, 0, 0);
const H = 3600_000, D = 24 * H;

function run(input: { seed: number; start: number; ops: any[] }) {
  return withSeed(input.seed, () => {
    Date.now = () => input.start;
    const time = new TimeSystem();
    const rm = new ResourceManager(time);
    const out: any[] = [];
    const snap = (result: any) => out.push(plain({ result, save: rm.save(), stats: rm.getResourceStats(), time: time.save() }));
    snap(null);
    for (const op of input.ops) {
      let result: any = null;
      Date.now = () => op.now;
      switch (op.op) {
        case 'tUpdate': time.update(16); break;
        case 'rUpdate': rm.update(16); break;
        case 'mine': result = time.mineRock(op.id); break;
        case 'excavate': result = time.excavateFossil(op.id); break;
        case 'tree': result = rm.harvestTree(op.id); break;
        case 'fish': result = rm.fish(op.id); break;
        case 'forage': result = rm.forage(op.id); break;
        case 'add': rm.addResource(op.type, op.amount); result = rm.getResource(op.type.toLowerCase()); break;
        case 'get': result = rm.getResource(op.type); break;
        case 'avail': result = rm.getAvailableResources(op.rtype as ResourceType); break;
        case 'area': result = rm.getResourcesInArea(op.center, op.radius); break;
        case 'reload': rm.load(rm.save()); break;
      }
      snap(result);
    }
    return out;
  });
}

it('resource manager golden', () => {
  const cases: any[] = [];
  const types = ['rock', 'fossil', 'tree', 'fishing_spot', 'forageable', 'crop'];
  const starts = [Date.UTC(2024, 2, 10, 7, 0), Date.UTC(2024, 7, 20, 14, 0), Date.UTC(2024, 10, 5, 20, 0), Date.UTC(2024, 0, 3, 2, 0)];
  starts.forEach((start, k) => {
    const ops: any[] = [];
    let now = start;
    for (let i = 0; i < 60; i++) {
      now += [20 * 60_000, 3 * H, D, 36 * H, 5_000][i % 5];
      ops.push({ op: 'tUpdate', now, tz: tzAt(now), mid: midAt(now) }, { op: 'rUpdate', now });
      ops.push({ op: 'tree', id: `tree_${i % 20}`, now }, { op: 'fish', id: `fishing_${i % 12}`, now }, { op: 'forage', id: `forageable_${(i * 3) % 30}`, now });
      if (i % 4 === 0) ops.push({ op: 'mine', id: `rock_${i % 6}`, now }, { op: 'excavate', id: `fossil_${i % 4}`, now });
      if (i % 7 === 1) ops.push({ op: 'avail', rtype: types[i % 6], now });
      if (i % 9 === 2) ops.push({ op: 'area', center: { x: 100, y: 100 }, radius: 40 + (i % 5) * 20, now });
      if (i % 11 === 3) ops.push({ op: 'reload', now }, { op: 'mine', id: 'rock_5', now });
      if (i % 5 === 0) ops.push({ op: 'add', type: ['Wood', 'WOOD', 'stone'][i % 3], amount: i, now }, { op: 'get', type: 'Wood', now });
    }
    const input = { seed: 100 + k, start, tz: tzAt(start), mid: midAt(start), ops };
    cases.push({ input, output: run(input) });
  });
  writeGolden('resource_manager', cases);
});
