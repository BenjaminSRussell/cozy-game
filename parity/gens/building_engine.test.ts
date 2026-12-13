import { it } from 'vitest';
import { plain, withSeed, writeGolden } from '../helper';
import { InteractiveBuildingSystem } from '@base/src/engine/BuildingSystem';

const dump = (s: any) => plain({
  time: s.time, animationFrame: s.animationFrame,
  buildings: (Array.from(s.buildings.entries()) as [string, any][]).map(([k, b]) => [k, { ...b, animations: Array.from(b.animations.values()) }]),
});

function run(input: { seed: number; ops: any[] }) {
  return withSeed(input.seed, () => {
    const s = new InteractiveBuildingSystem();
    const out: any[] = [{ result: null, dump: dump(s) }];
    for (const op of input.ops) {
      let result: any = null;
      switch (op.op) {
        case 'update': s.update(op.dt, op.wind, op.tod); break;
        case 'create': try { result = s.createBuilding(op.type, op.position); } catch (e: any) { result = { error: e.message }; } break;
        case 'anim': result = s.getAnimationState(op.id, op.name); break;
        case 'particles': result = s.getParticleEffects(op.id); break;
        case 'open': s.openDoor(op.id); break;
        case 'close': s.closeDoor(op.id); break;
        case 'lights': s.toggleLights(op.id); break;
        case 'upgrade': s.upgradeBuilding(op.id); break;
        case 'all': result = s.getAllBuildings().length; break;
      }
      out.push({ result, dump: dump(s) });
    }
    return out;
  });
}

it('engine building golden', () => {
  const cases = [1, 2].map((seed) => {
    const ops: any[] = [{ op: 'create', type: 'barn', position: { x: 1, y: 2 } }, { op: 'all' }];
    const ids = ['barn', 'house', 'greenhouse', 'windmill', 'nope'];
    const names = ['door_open', 'door_close', 'lights_on', 'smoke_rise', 'window_glow', 'chimney_smoke', 'glass_shimmer', 'plant_grow', 'ventilation', 'blades_rotate', 'wind_response', 'sail_adjust'];
    for (let i = 0; i < 80; i++) {
      ops.push({ op: 'update', dt: 16 + (i % 5) * 7, wind: (i * 3) % 14, tod: (i * 2.3) % 24 });
      if (i % 4 === 0) for (const id of ids) for (const name of names.filter((_, j) => (j + i) % 3 === 0)) ops.push({ op: 'anim', id, name });
      if (i % 6 === 1) ops.push({ op: 'particles', id: ids[i % 5] });
      if (i % 9 === 2) ops.push({ op: 'open', id: ids[i % 4] });
      if (i % 9 === 3) ops.push({ op: 'lights', id: ids[i % 4] });
      if (i % 13 === 4) ops.push({ op: 'upgrade', id: ids[i % 4] }, { op: 'close', id: ids[(i + 1) % 4] });
    }
    return { input: { seed, ops }, output: run({ seed, ops }) };
  });
  writeGolden('building_engine', cases);
});
