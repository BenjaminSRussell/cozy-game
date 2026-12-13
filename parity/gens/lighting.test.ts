import { it } from 'vitest';
import { withSeed, writeGolden } from '../helper';
import { DynamicLightingSystem, LightingSystem, placedLightSources } from '@base/src/engine/LightingSystem';

function run(input: { seed: number; ops: any[] }) {
  return withSeed(input.seed, () => {
    const s = new DynamicLightingSystem();
    const out: any[] = [];
    out.push({ result: null, state: JSON.parse(JSON.stringify(s)) , clouds: s.getClouds() });
    for (const op of input.ops) {
      let result: unknown = null;
      if (op.op === 'update') { Date.now = () => op.now; s.update(op.dt); }
      else if (op.op === 'setTime') s.setTime(op.hour, op.minute);
      else if (op.op === 'setSeason') s.setSeason(op.season);
      else if (op.op === 'speed') s.setTimeSpeed(op.speed);
      else if (op.op === 'addCaster') s.addShadowCaster(op.caster);
      else if (op.op === 'removeCaster') s.removeShadowCaster(op.id);
      else if (op.op === 'shadow') result = s.calculateShadow(op.x, op.y, op.height);
      else if (op.op === 'point') result = s.calculatePointLighting(op.x, op.y, op.height);
      else if (op.op === 'weather') result = s.getWeatherLightingModification(op.weather);
      else if (op.op === 'lightning') result = s.createLightning();
      out.push({ result, state: JSON.parse(JSON.stringify(s)), clouds: s.getClouds(), stars: s.getStars().length, vis: s.getSunMoonVisibility(), casters: s.getShadowCasters() });
    }
    return out;
  });
}

it('lighting golden', () => {
  const cases: any[] = [];
  for (const seed of [1, 2, 3]) {
    const ops: any[] = [];
    const seasons = ['spring', 'summer', 'autumn', 'winter'];
    for (let i = 0; i < 60; i++) {
      if (i % 6 === 0) ops.push({ op: 'setSeason', season: seasons[(i / 6) % 4] });
      if (i % 4 === 1) ops.push({ op: 'setTime', hour: (i * 5) % 26, minute: (i * 7) % 61 });
      ops.push({ op: 'update', dt: 30_000 + i * 1000, now: 1_700_000_000_000 + i * 1000 });
      if (i % 5 === 0) ops.push({ op: 'shadow', x: i, y: 2 * i, height: 10 + i });
      if (i % 5 === 1) ops.push({ op: 'point', x: 0, y: 0, height: 0 });
      if (i % 9 === 0) ops.push({ op: 'addCaster', caster: { id: `c${i % 3}`, position: { x: i, y: i }, size: { width: 1, height: 2 }, height: i, type: 'tree', shadowQuality: 'low' } });
      if (i === 30) ops.push({ op: 'removeCaster', id: 'c1' });
      if (i === 31) ops.push({ op: 'speed', speed: 60 });
    }
    ops.push({ op: 'weather', weather: 'rain' }, { op: 'weather', weather: 'snow' }, { op: 'weather', weather: 'clear' });
    for (let i = 0; i < 2000; i++) if (i % 400 === 0) ops.push({ op: 'lightning' });
    const input = { seed, ops };
    cases.push({ input, output: run(input) });
  }
  // lightning needs a hit: scan many
  const ln = { seed: 5, ops: Array.from({ length: 3000 }, () => ({ op: 'lightning' })) };
  cases.push({ input: ln, output: run(ln).map((o: any) => ({ result: o.result })) });
  const amb = [0, 59, 360, 400, 480, 600, 1019, 1020, 1100, 1200, 1300, 1439, 1440, 1500, 120, 200, -120, -1, 3000.5, 5 * 60 + 59]
    .map((m) => ({ input: { ambient: m }, output: LightingSystem.getAmbientColor(m) }));
  const world = { buildings: [{ type: 'barn', position: { x: 1, y: 1, z: 0 } }, { type: 'Wall-Lantern', spriteId: 'lamp', position: { x: 3, y: 4, z: 1 } }, { type: 'torch', position: { x: 0, y: 2 } }, { type: 'lamp post', position: { x: 2, y: 2 } }, { type: 'house', position: { x: 5, y: 1 } }, { type: 'x' }], homeBuildings: [{ type: 'shed', spriteId: 'porch_lamp', position: { x: 8, y: 1, z: 2 } }] };
  cases.push({ input: { lights: world }, output: placedLightSources(world as any) }, ...amb);
  writeGolden('lighting', cases);
});
