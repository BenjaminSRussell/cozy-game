import { it } from 'vitest';
import { withSeed, writeGolden } from '../helper';
import { BuildingSystem } from '@base/src/rendering/BuildingSystem';

const NOW = 1_700_000_000_000;

function run(seed: number, ops: any[]) {
  return withSeed(seed, () => {
    const b: any = new BuildingSystem();
    return ops.map((op) => {
      let result: unknown = null;
      switch (op.op) {
        case 'place': result = b.placeBuilding(op.x, op.y, op.type, op.level); break;
        case 'upgrade': result = b.upgradeBuilding(op.x, op.y); break;
        case 'customize': result = b.customizeBuilding(op.x, op.y, op.c); break;
        case 'furniture': result = b.addFurniture(op.x, op.y, op.item); break;
        case 'decoration': result = b.addDecoration(op.x, op.y, op.item); break;
        case 'at': result = b.getBuildingAt(op.x, op.y); break;
        case 'blocked': result = b.isPositionBlocked(op.x, op.y); break;
        case 'resources': result = [b.getResourceString(op.type), b.getBuildingResources(op.type), b.canAffordBuilding(op.type, op.have)]; break;
        case 'colors': result = b.getAllBuildings().map((k: any) => ['primary', 'secondary', 'roof', 'door'].map((f) => b.getBuildingColor(k, f))); break;
        case 'footprint': result = b.getAllBuildings().map((k: any) => b.getBuildingFootprint(k)); break;
        case 'stats': result = b.getBuildingStats(); break;
        case 'types': result = b.getAvailableBuildingTypes(); break;
        case 'roundtrip': { const e = JSON.parse(JSON.stringify(b.exportBuildings())); b.importBuildings(e); break; }
      }
      return { result: JSON.parse(JSON.stringify(result ?? null)), state: JSON.parse(JSON.stringify({ buildings: b.exportBuildings() })) };
    });
  }, { now: NOW });
}

it('render building golden', () => {
  const kinds = ['barn', 'house', 'shed', 'greenhouse', 'windmill', 'well', 'coop', 'beehive', 'fence', 'tower', 'bridge', 'market', 'castle'];
  const ops: any[] = kinds.map((type, i) => ({ op: 'place', x: i * 5, y: 0, type, level: 1 + (i % 3) }));
  ops.push({ op: 'place', x: 0, y: 0, type: 'barn', level: 1 }, { op: 'place', x: 100, y: 0, type: 'barn', level: 4 }, { op: 'place', x: 100, y: 0, type: 'barn', level: 0 });
  kinds.forEach((type, i) => {
    ops.push({ op: 'upgrade', x: i * 5 + 1, y: 0 }, { op: 'upgrade', x: i * 5, y: 0 }, { op: 'upgrade', x: i * 5, y: 0 }, { op: 'upgrade', x: i * 5, y: 0 });
    ops.push({ op: 'furniture', x: i * 5, y: 0, item: { type: 'table', position: { x: 1, y: 1, z: 0 }, rotation: 90, color: '#fff' } });
    ops.push({ op: 'decoration', x: i * 5, y: 0, item: { type: 'rug', position: { x: 0, y: 1, z: 0 }, color: '#abc' } });
    ops.push({ op: 'resources', type, have: { wood: 50, stone: i * 5, gold: i } });
  });
  ops.push({ op: 'customize', x: 5, y: 0, c: { roofColor: '#123456', hasChimney: false, windowStyle: 'elegant' } }, { op: 'customize', x: 999, y: 0, c: {} });
  ops.push({ op: 'at', x: 6, y: 1 }, { op: 'at', x: 7, y: 1 }, { op: 'blocked', x: 1, y: 2 }, { op: 'blocked', x: 3, y: 3 }, { op: 'colors' }, { op: 'footprint' }, { op: 'stats' }, { op: 'types' }, { op: 'roundtrip' }, { op: 'stats' });
  writeGolden('render_building', [{ seed: 7, ops }, { seed: 99, ops: ops.slice(0, 20) }].map((i) => ({ input: i, output: run(i.seed, i.ops) })));
});
