import { it } from 'vitest';
import { plain, withSeed, writeGolden } from '../helper';
import { WindSystem } from '@base/src/systems/WindSystem';

function run(input: { seed: number; ops: any[] }) {
  return withSeed(input.seed, () => {
    const w: any = WindSystem.getInstance();
    // reset the singleton to a fresh state
    w.time = 0; w.particles = []; w.particleIdCounter = 0; w.active = true;
    const out: any[] = [];
    for (const op of input.ops) {
      let result: unknown = null;
      if (op.op === 'update') w.update(op.dt);
      else if (op.op === 'disable') w.disable();
      else if (op.op === 'enable') w.enable();
      else if (op.op === 'add') w.addParticle(op.particle);
      else if (op.op === 'wind') result = w.getWindAt(op.x, op.y);
      out.push(plain({ result, time: w.time, particles: w.getParticles(), idCounter: w.particleIdCounter, active: w.active }));
    }
    return out;
  });
}

it('wind golden', () => {
  const cases = [3, 7, 99].map((seed) => {
    const ops: any[] = [];
    for (let i = 0; i < 120; i++) {
      ops.push({ op: 'update', dt: i % 5 === 0 ? 0.5 : 1 / 60 });
      if (i % 20 === 5) ops.push({ op: 'wind', x: i * 0.7, y: 30 - i * 0.1 });
      if (i === 40) ops.push({ op: 'disable' });
      if (i === 45) ops.push({ op: 'update', dt: 1 });
      if (i === 50) ops.push({ op: 'enable' });
      if (i === 60) ops.push({ op: 'add', particle: { x: 1, y: 2, z: 3, vx: 0, vy: 0, vz: 0, life: 2, maxLife: 2, type: 'exhaust', scale: 1, rotation: 0, rotationSpeed: 1 } });
    }
    const input = { seed, ops };
    return { input, output: run(input) };
  });
  writeGolden('wind', cases);
});
