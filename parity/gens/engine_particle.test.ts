import { it } from 'vitest';
import { plain, writeGolden, withSeed } from '../helper';
import { AdvancedParticleSystem } from '@base/src/engine/ParticleSystem';

function snap(p: any) {
  return plain({
    particles: p.particles, particleIdCounter: p.particleIdCounter, config: p.config,
    lastSpawnTime: p.lastSpawnTime, playerPosition: p.playerPosition, time: p.time,
  });
}

function run(input: { seed: number; config: any; w: number; h: number; ops: any[] }) {
  return withSeed(input.seed, () => {
    // Only logic runs: a canvas stub with width/height and a 2d context placeholder.
    const canvas: any = { width: input.w, height: input.h, getContext: () => ({}) };
    const p: any = new AdvancedParticleSystem(canvas, input.config);
    const out: unknown[] = [{ state: snap(p) }];
    // Date.now is overridden per 'seasonal' op; withSeed restores the real one afterwards.
    for (const op of input.ops) {
      switch (op.op) {
        case 'spawn': p.spawnParticle(op.type, op.x, op.y); break;
        case 'update': p.update(op.dt); break;
        case 'seasonal': Date.now = () => op.now; p.spawnSeasonalParticles(op.season, op.weather); break;
        case 'player': p.setPlayerPosition(op.x, op.y); break;
        case 'config': p.updateConfig(op.config); break;
        case 'clear': p.clear(); break;
        case 'resize': canvas.width = op.w; canvas.height = op.h; break;
      }
      out.push(plain({ count: p.getParticleCount(), state: snap(p) }));
    }
    return out;
  });
}

it('engine particle golden', () => {
  const types = ['firefly', 'leaf', 'snow', 'rain', 'pollen', 'sparkle', 'dust', 'unknown'];
  const seasons = ['spring', 'summer', 'fall', 'winter', 'monsoon'];
  const weathers = ['clear', 'rain', 'snow'];
  const mk = (seed: number, config: any) => {
    const ops: any[] = [];
    types.forEach((t, i) => ops.push({ op: 'spawn', type: t, x: i % 2 ? undefined : 100 + i * 20, y: i % 3 ? undefined : 150 }));
    ops.push({ op: 'player', x: 120, y: 120 });
    for (let i = 0; i < 160; i++) {
      ops.push({ op: 'seasonal', season: seasons[Math.floor(i / 12) % seasons.length], weather: weathers[i % 3], now: 5000 + i * 300 });
      ops.push({ op: 'update', dt: 1 / 60 });
      if (i === 40) ops.push({ op: 'player', x: 300, y: 200 }, { op: 'config', config: { gravity: 0.2, windForce: { x: -0.05, y: 0 } } });
      if (i === 90) ops.push({ op: 'resize', w: 500, h: 300 }, { op: 'config', config: { enabled: false } }, { op: 'update', dt: 1 }, { op: 'config', config: { enabled: true } });
      if (i === 120) ops.push({ op: 'clear' }, { op: 'spawn', type: 'firefly', x: 120, y: 120 }, { op: 'update', dt: 0.1 });
    }
    return { seed, config, w: 800, h: 600, ops };
  };
  const cases = [mk(3, {}), mk(31337, { maxParticles: 25, spawnRate: 10 }), mk(8, { maxParticles: 500, spawnRate: 5 })]
    .map((input) => ({ input, output: run(input) }));
  writeGolden('engine_particle', cases);
});
