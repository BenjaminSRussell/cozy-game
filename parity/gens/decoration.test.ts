import { it } from 'vitest';
import { mulberry32, plain, withSeed, writeGolden } from '../helper';
import { DecorationSystem } from '@base/src/rendering/DecorationSystem';

type Op = { func: string; args?: any };

function run(input: { seed: number; ops: Op[] }) {
  return withSeed(input.seed, () => {
    const d: any = new DecorationSystem();
    const initial = plain(d.exportDecorations());
    const steps = input.ops.map((op) => {
      const a = op.args ?? {};
      let result: unknown = null;
      switch (op.func) {
        case 'placeTree': result = d.placeTree(a.x, a.y, a.treeType); break;
        case 'placeFlower': result = d.placeFlower(a.x, a.y, a.flowerType); break;
        case 'placeRock': result = d.placeRock(a.x, a.y, a.rockType); break;
        case 'placeDecoration': result = d.placeDecoration(a.x, a.y, a.decorationType); break;
        case 'updateSeason': d.updateSeason(a.newSeason); break;
        case 'collectFromDecoration': { Date.now = () => a.nowMs; result = d.collectFromDecoration(a.x, a.y); break; }
        case 'getDecorationAt': result = d.getDecorationAt(a.x, a.y); break;
        case 'colorsAll': result = d.getAllDecorations().map((v: any) => d.getDecorationColor(v) ?? null); break;
        case 'getDecorationStats': result = d.getDecorationStats(); break;
        case 'exportDecorations': result = d.exportDecorations(); break;
        case 'importDecorations': d.importDecorations(plain(a.decorations)); break;
        case 'dispose': d.dispose(); break;
        default: throw new Error(op.func);
      }
      return plain({ result, state: d.getAllDecorations() });
    });
    return { initial, steps };
  });
}

function genOps(seed: number): Op[] {
  const r = mulberry32(seed);
  const ri = (n: number) => Math.floor(r() * n);
  const trees = ['oak', 'pine', 'birch', 'willow', 'cherry', 'palm', 'fruit', 'bogus'];
  const flowers = ['tulip', 'rose', 'sunflower', 'lavender', 'daisy', 'lily', 'bogus'];
  const rocks = ['pebble', 'boulder', 'cliff', 'marble', 'bogus'];
  const decos = ['bench', 'lamp', 'fountain', 'statue', 'bogus'];
  const seasons = ['spring', 'summer', 'autumn', 'winter'];
  const ops: Op[] = [{ func: 'colorsAll' }, { func: 'getDecorationStats' }];
  let now = 1_700_000_000_000;
  for (let i = 0; i < 80; i++) {
    const x = ri(20), y = ri(20);
    const k = ri(9);
    if (k === 0) ops.push({ func: 'placeTree', args: { x, y, treeType: trees[ri(trees.length)] } });
    else if (k === 1) ops.push({ func: 'placeFlower', args: { x, y, flowerType: flowers[ri(flowers.length)] } });
    else if (k === 2) ops.push({ func: 'placeRock', args: { x, y, rockType: rocks[ri(rocks.length)] } });
    else if (k === 3) ops.push({ func: 'placeDecoration', args: { x, y, decorationType: decos[ri(decos.length)] } });
    else if (k === 4) ops.push({ func: 'updateSeason', args: { newSeason: seasons[ri(4)] } }, { func: 'colorsAll' });
    else if (k === 5) { now += ri(10) * 86_400_000; ops.push({ func: 'collectFromDecoration', args: { x, y, nowMs: now } }); }
    else if (k === 6) ops.push({ func: 'getDecorationAt', args: { x, y } });
    else ops.push({ func: 'getDecorationStats' });
  }
  // Sweep collects over whole grid at increasing times to hit fruit/rock/respawn paths.
  for (let pass = 0; pass < 2; pass++) {
    now += (pass + 1) * 4 * 86_400_000;
    for (let x = 0; x < 20; x++) for (let y = 0; y < 20; y += 3) ops.push({ func: 'collectFromDecoration', args: { x, y, nowMs: now } });
  }
  ops.push({ func: 'exportDecorations' }, { func: 'getDecorationStats' }, { func: 'colorsAll' });
  return ops;
}

it('decoration golden', () => {
  const cases = [5, 2024, 99001].map((seed) => {
    const input = { seed, ops: genOps(seed + 1) };
    return { input, output: run(input) };
  });
  // import/dispose lifecycle
  const base = cases[0].output.initial as any[];
  const lifecycle = { seed: 8, ops: [
    { func: 'dispose' }, { func: 'getDecorationStats' },
    { func: 'importDecorations', args: { decorations: base.concat(base.slice(0, 3)) } },
    { func: 'getDecorationStats' }, { func: 'colorsAll' },
    { func: 'placeTree', args: { x: 1, y: 1, treeType: 'oak' } }, { func: 'placeDecoration', args: { x: 1, y: 1, decorationType: 'bench' } },
    { func: 'updateSeason', args: { newSeason: 'winter' } }, { func: 'colorsAll' }, { func: 'exportDecorations' },
  ] as Op[] };
  cases.push({ input: lifecycle, output: run(lifecycle) });
  writeGolden('decoration', cases);
});
