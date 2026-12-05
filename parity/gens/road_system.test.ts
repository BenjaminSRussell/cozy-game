import { it } from 'vitest';
import { writeGolden } from '../helper';
import { RoadSystem } from '@base/src/systems/RoadSystem';

it('road system golden', () => {
  const tiles: any[] = [];
  for (let x = 0; x < 6; x++) for (let y = 0; y < 6; y++) {
    const t: any = { position: { x, y }, type: (x + y) % 7 === 0 ? 'water' : 'grass', walkable: (x * y) % 5 !== 4 };
    if ((x + 2 * y) % 9 === 0) delete t.walkable;
    if ((x + y) % 11 === 0) delete t.type;
    tiles.push(t);
  }
  const grades = ['gravel', 'paved'];
  const cases = [0, 1, 2].map((variant) => {
    const placements = Array.from({ length: 30 }, (_, i) => ({
      position: { x: (i * (3 + variant)) % 7 - (i % 5 === 0 ? 1 : 0), y: (i * (2 + variant)) % 6 },
      grade: grades[(i + variant) % 2],
    }));
    const input = { tiles: variant === 2 ? undefined : tiles, placements };
    const steps: any[] = [];
    let roads: any[] = [];
    for (const p of placements) {
      const r = RoadSystem.buildRoad(p.position as any, p.grade as any, { tiles: input.tiles, roads });
      if (r.success) roads = r.roads!;
      steps.push({ result: r, roads });
    }
    const refreshed = RoadSystem.refreshAllConnections(roads.map((r) => ({ ...r, connections: 0 })));
    const calc = roads.map((r) => RoadSystem.calculateConnections(r, roads));
    return { input, output: { steps, refreshed, calc } };
  });
  writeGolden('road_system', cases);
});
