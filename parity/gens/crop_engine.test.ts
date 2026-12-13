import { it } from 'vitest';
import { withSeed, writeGolden } from '../helper';
import { AdvancedCropSystem } from '@base/src/engine/CropSystem';

it('engine crop golden', () => {
  const sys = new AdvancedCropSystem();
  const cases: any[] = [];
  const crops = ['wheat', 'carrot', 'tomato', 'corn', 'potato'];
  for (const c of crops) {
    for (const d of [0, 0.1, 0.25, 0.3, 0.9, 1, 1.5, 2, 3, 4, 5, 10]) {
      cases.push({ input: { op: 'stage', crop: c, days: d }, output: sys.getGrowthStage(c, d) });
    }
    cases.push({ input: { op: 'personality', crop: c }, output: sys.getCropPersonality(c) });
    for (const s of ['spring', 'summer', 'fall', 'autumn', 'winter', 'x']) cases.push({ input: { op: 'season', crop: c, season: s }, output: sys.getSeasonalGrowthModifier(c, s) });
    for (const [d, h, w, t] of [[0, 100, 100, 0], [1, 50, 20, 123.5], [5, 80, 60, 9999], [3, 71, 51, 42], [4, 10, 0, 1e5]]) {
      cases.push({ input: { op: 'anim', crop: c, days: d, health: h, water: w, time: t }, output: sys.calculateAnimation(c, d, h, w, t) });
    }
    for (const seed of [1, 2]) for (const d of [0.1, 1, 3, 4]) {
      cases.push({ input: { op: 'particles', crop: c, days: d, seed, x: 5, y: 7 }, output: withSeed(seed, () => Array.from({ length: 60 }, () => sys.generateCropParticles(c, d, 90, 90, 5, 7)).flat()) });
    }
  }
  writeGolden('crop_engine', cases);
});
