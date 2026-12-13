import { it } from 'vitest';
import { plain, writeGolden, withSeed } from '../helper';
import { MiningSystem } from '@base/src/rendering/MiningSystem';

function snap(m: any) {
  return plain({
    ores: Array.from(m.oreVoxels.entries()),
    mines: Array.from(m.mineEntrances.entries()),
    caves: Array.from(m.caveSystems.entries()),
    tools: Array.from(m.playerTools.entries()),
    discovered: Array.from(m.discoveredOres),
  });
}

function run(input: { seed: number; ops: any[] }) {
  return withSeed(input.seed, () => {
    const m: any = new MiningSystem();
    const out: unknown[] = [{ result: null, state: snap(m) }];
    for (const op of input.ops) {
      let result: unknown = null;
      switch (op.op) {
        case 'createOreDeposit': result = m.createOreDeposit(op.x, op.y, op.depth, op.oreType); break;
        case 'createMineEntrance': result = m.createMineEntrance(op.x, op.y, op.depth); break;
        case 'mineOre': result = m.mineOre(op.x, op.y, op.depth, op.power); break;
        case 'getOreAt': result = m.getOreAt(op.x, op.y, op.depth); break;
        case 'surface': result = m.getSurfaceOres(); break;
        case 'underground': result = m.getUndergroundOres(); break;
        case 'colors': {
          const ore = m.getOreAt(op.x, op.y, op.depth);
          result = ore ? [m.getOreColor(ore), m.getOreGlowColor(ore)] : null;
          break;
        }
        case 'stats': result = m.getMiningStats(); break;
        case 'export': result = m.exportMiningData(); break;
        case 'reimport': m.importMiningData(plain(m.exportMiningData())); break;
        case 'dispose': m.dispose(); break;
      }
      out.push(plain({ result, state: snap(m) }));
    }
    return out;
  });
}

it('mining golden', () => {
  const mineSeq = (seed: number) => {
    const ops: any[] = [{ op: 'surface' }, { op: 'stats' }];
    for (let i = 0; i < 6; i++) ops.push({ op: 'createOreDeposit', x: i, y: i * 2, depth: i + 1 });
    ops.push({ op: 'createOreDeposit', x: 0, y: 0, depth: 1, oreType: 'gold' });
    ops.push({ op: 'createOreDeposit', x: 0, y: 0, depth: 1, oreType: 'gold' });
    ops.push({ op: 'createOreDeposit', x: 3, y: 3, depth: 9, oreType: 'nope' });
    ops.push({ op: 'createMineEntrance', x: 10, y: 10, depth: 5 }, { op: 'createMineEntrance', x: 10, y: 10 });
    ops.push({ op: 'createMineEntrance', x: -4, y: 7, depth: 12 }, { op: 'createMineEntrance', x: 0, y: 0, depth: 1 });
    ops.push({ op: 'underground' }, { op: 'stats' }, { op: 'colors', x: 0, y: 0, depth: 1 });
    for (let k = 0; k < 40; k++) ops.push({ op: 'mineOre', x: k % 6, y: (k % 6) * 2, depth: (k % 6) + 1, power: 1 + (k % 4) * 3 });
    for (let k = 0; k < 12; k++) ops.push({ op: 'mineOre', x: 0, y: 0, depth: 1, power: k < 6 ? undefined : 4 });
    ops.push({ op: 'getOreAt', x: 1, y: 2, depth: 2 }, { op: 'colors', x: 2, y: 4, depth: 3 }, { op: 'stats' }, { op: 'export' }, { op: 'reimport' }, { op: 'stats' });
    if (seed % 2) ops.push({ op: 'dispose' }, { op: 'stats' });
    return ops;
  };
  const cases = [11, 2024, 90210, 5].map((seed) => {
    const input = { seed, ops: mineSeq(seed) };
    return { input, output: run(input) };
  });
  writeGolden('mining', cases);
});
