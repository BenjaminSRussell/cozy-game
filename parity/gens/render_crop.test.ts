import { it } from 'vitest';
import { writeGolden } from '../helper';
import { CropSystem } from '@base/src/rendering/CropSystem';

const NOW = 1_700_000_000_000;

function run(ops: any[]) {
  const realNow = Date.now;
  Date.now = () => NOW;
  try {
    const c: any = new CropSystem();
    return ops.map((op) => {
      let result: unknown = null;
      switch (op.op) {
        case 'plant': result = c.plantCrop(op.x, op.y, op.type); break;
        case 'update': c.updateCrops(op.dt, op.season); break;
        case 'water': result = c.waterCrop(op.x, op.y, op.amount); break;
        case 'harvest': result = c.harvestCrop(op.x, op.y); break;
        case 'wither': c.witherOnSeasonAdvance(op.season); break;
        case 'at': result = c.getCropAt(op.x, op.y); break;
        case 'stats': result = c.getCropStats(); break;
        case 'colors': result = c.getAllCrops().map((k: any) => c.getCropColor(k)); break;
        case 'roundtrip': { const e = JSON.parse(JSON.stringify(c.exportCrops())); c.importCrops(e); break; }
      }
      return { result: JSON.parse(JSON.stringify(result ?? null)), state: JSON.parse(JSON.stringify({ crops: c.exportCrops(), currentTime: c.currentTime, observedSeason: c.observedSeason ?? null })) };
    });
  } finally {
    Date.now = realNow;
  }
}

it('render crop golden', () => {
  const types = ['wheat', 'carrot', 'tomato', 'corn', 'strawberry', 'blueberry', 'cranberry', 'potato'];
  const plants = types.map((type, i) => ({ op: 'plant', x: i, y: i % 3, type }));
  const seasons = ['spring', 'summer', 'autumn', 'winter', 'bogus'];
  const long: any[] = [...plants, { op: 'plant', x: 0, y: 0, type: 'wheat' }];
  for (let i = 0; i < 60; i++) {
    const season = seasons[Math.floor(i / 8) % seasons.length];
    long.push({ op: 'update', dt: [16, 1000, 60000, 300000, 5000][i % 5], season });
    if (i % 3 === 0) long.push({ op: 'water', x: i % 8, y: (i % 8) % 3, amount: i % 2 ? 30 : 100 });
    if (i % 4 === 0) long.push({ op: 'harvest', x: i % 8, y: (i % 8) % 3 });
    if (i % 11 === 0) long.push({ op: 'stats' }, { op: 'colors' });
  }
  long.push({ op: 'roundtrip' }, { op: 'wither', season: 'winter' }, { op: 'wither', season: 'nope' }, { op: 'stats' }, { op: 'at', x: 1, y: 1 });
  const grow: any[] = [{ op: 'plant', x: 0, y: 0, type: 'tomato' }];
  for (let i = 0; i < 40; i++) {
    grow.push({ op: 'water', x: 0, y: 0, amount: 100 }, { op: 'update', dt: 120000, season: 'summer' }, { op: 'harvest', x: 0, y: 0 });
  }
  const dry: any[] = [{ op: 'plant', x: 3, y: 3, type: 'corn' }, ...Array.from({ length: 30 }, () => ({ op: 'update', dt: 20000, season: 'summer' })), { op: 'stats' }];
  writeGolden('render_crop', [long, grow, dry].map((ops) => ({ input: { ops }, output: run(ops) })));
});
