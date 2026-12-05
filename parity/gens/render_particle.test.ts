import { it } from 'vitest';
import { plain, writeGolden, withSeed } from '../helper';
import { ParticleSystem } from '@base/src/rendering/ParticleSystem';

/** Minimal GL stub: every GL call is a no-op returning an object; bufferSubData captures the uploaded array. */
function makeGl() {
  const captured: { data: number[] | null } = { data: null };
  const gl: any = new Proxy({}, {
    get(_t, prop: string) {
      if (prop === 'bufferSubData') return (_t: unknown, _o: number, data: Float32Array) => { captured.data = Array.from(data); };
      if (prop === 'getProgramParameter' || prop === 'getShaderParameter') return () => true;
      if (/^[A-Z_0-9]+$/.test(prop)) return 0;
      return () => ({});
    },
  });
  return { gl, captured };
}

function snap(p: any, captured: { data: number[] | null }) {
  return plain({
    activeParticles: p.activeParticles,
    positions: Array.from(p.positions),
    velocities: Array.from(p.velocities),
    properties: Array.from(p.properties),
    buffer: captured.data,
  });
}

function run(input: { seed: number; ops: any[] }) {
  return withSeed(input.seed, () => {
    const { gl, captured } = makeGl();
    const p: any = new ParticleSystem(gl);
    return input.ops.map((op) => {
      if (op.op === 'update') p.update(op.dt, op.season, op.wind, op.player);
      return plain({ state: snap(p, captured) });
    });
  });
}

it('render particle golden', () => {
  const wind = (a: number) => ({ direction: [Math.cos(a), Math.sin(a)], strength: 0.5 + (a % 3) });
  const seq = (seasons: string[], playerY: number, steps: number, dt: number) =>
    Array.from({ length: steps }, (_, i) => ({
      op: 'update', dt, season: seasons[Math.floor((i * seasons.length) / steps)],
      wind: wind(i * 0.7), player: [i * 0.5, playerY, -i * 0.3],
    }));
  const cases = [
    { seed: 1, ops: seq(['summer'], 0, 120, 1 / 60) },
    { seed: 77, ops: seq(['spring', 'autumn', 'winter'], 2, 150, 0.05) },
    { seed: 4242, ops: seq(['winter', 'bogus'], 1, 200, 0.1) },
    { seed: 9, ops: seq(['autumn'], -50, 20, 0.3) },
  ].map((input) => ({ input, output: run(input) }));
  writeGolden('render_particle', cases);
});
