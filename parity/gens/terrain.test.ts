import { it } from 'vitest';
import { plain, withSeed, writeGolden } from '../helper';
import { TerrainSystem } from '@base/src/rendering/TerrainSystem';

type Op = { func: string; args?: any };

function cfg(size: number, season: string) {
  return { tileSize: 32, voxelHeight: 8, worldSize: size, season, moistureMap: [], fertilityMap: [] };
}

function run(input: { seed: number; config: any; ops: Op[] }) {
  return withSeed(input.seed, () => {
    const t: any = new TerrainSystem(plain(input.config));
    const initial = plain(t.exportTerrain());
    const steps = input.ops.map((op) => {
      const a = op.args ?? {};
      let result: unknown = null;
      switch (op.func) {
        case 'generateTerrain': t.generateTerrain(a.width); break;
        case 'colorsAll': result = t.getAllTerrainVoxels().map((v: any) => t.getTerrainColor(v)); break;
        case 'updateSeason': t.updateSeason(a.newSeason); break;
        case 'updateMoisture': t.updateMoisture(a.change, a.area ?? undefined); break;
        case 'getTerrainVoxel': result = t.getTerrainVoxel(a.x, a.y); break;
        case 'isFarmable': result = t.isFarmable(a.x, a.y); break;
        case 'tillSoil': result = t.tillSoil(a.x, a.y); break;
        case 'waterTerrain': result = t.waterTerrain(a.x, a.y, a.amount); break;
        case 'getTerrainStats': result = t.getTerrainStats(); break;
        case 'exportTerrain': result = t.exportTerrain(); break;
        case 'importTerrain': t.importTerrain(plain(a.data)); break;
        case 'dispose': t.dispose(); break;
        default: throw new Error(op.func);
      }
      return plain({ result, state: t.exportTerrain() });
    });
    return { initial, steps };
  });
}

it('terrain golden', () => {
  const seeds = [11, 4242, 987654];
  const cases = seeds.map((seed, i) => {
    const size = [8, 10, 6][i];
    const ops: Op[] = [
      { func: 'colorsAll' },
      { func: 'getTerrainStats' },
      { func: 'updateMoisture', args: { change: 35 } },
      { func: 'updateMoisture', args: { change: -80, area: { x: 3, y: 3, radius: 2.5 } } },
      { func: 'colorsAll' },
      ...Array.from({ length: size * size }, (_, k) => ({ func: k % 3 === 0 ? 'tillSoil' : k % 3 === 1 ? 'waterTerrain' : 'isFarmable', args: { x: Math.floor(k / size), y: k % size, amount: 17 } })),
      { func: 'tillSoil', args: { x: 99, y: 0 } },
      { func: 'getTerrainVoxel', args: { x: 2, y: 2 } },
      { func: 'getTerrainVoxel', args: { x: -1, y: 2 } },
      { func: 'updateSeason', args: { newSeason: 'winter' } },
      { func: 'colorsAll' },
      { func: 'updateSeason', args: { newSeason: 'spring' } },
      { func: 'updateSeason', args: { newSeason: 'spring' } },
      { func: 'updateSeason', args: { newSeason: 'autumn' } },
      { func: 'colorsAll' },
      { func: 'getTerrainStats' },
      { func: 'generateTerrain', args: { width: 5 } },
      { func: 'getTerrainStats' },
      { func: 'exportTerrain' },
      { func: 'dispose' },
      { func: 'getTerrainStats' },
    ];
    const season = ['spring', 'summer', 'winter'][i];
    const input = { seed, config: cfg(size, season), ops };
    return { input, output: run(input) };
  });
  writeGolden('terrain', cases);
});
