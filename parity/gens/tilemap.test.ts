import { it } from 'vitest';
import { writeGolden } from '../helper';
import { TileMap, gridToScreen, screenToGrid } from '@base/src/engine/TileMap';

const house = (id: string, type: string, spriteId: string, x: number, y: number) => ({ id, type, position: { x, y, z: 0 }, rotation: 0, unlocked: true, level: 1, spriteId });

function run(input: { config: any; ops: any[] }) {
  const m = new TileMap(input.config);
  const out: any[] = [];
  out.push({ result: null, tiles: m.getAllTiles(), collision: Array.from(m.collisionMatrix) });
  for (const op of input.ops) {
    let result: unknown = null;
    if (op.op === 'setTile') {
      // JSON null in patch means "undefined" in TS (clear the field)
      const patch: any = {};
      for (const [k, v] of Object.entries(op.patch)) patch[k] = v === null ? undefined : v;
      m.setTile(op.x, op.y, patch);
    } else if (op.op === 'placeBuilding') result = m.placeBuilding(op.x, op.y, op.building);
    else if (op.op === 'placeCrop') result = m.placeCrop(op.x, op.y, op.crop);
    else if (op.op === 'walkable') result = [m.isWalkable(op.x, op.y), m.isTileWalkable(op.x, op.y)];
    else if (op.op === 'range') result = m.getTilesInRange(op.x, op.y, op.r);
    else if (op.op === 'getTile') result = m.getTile(op.x, op.y);
    else if (op.op === 'toWorld') result = m.tileToWorldPosition(m.getTile(op.x, op.y)!);
    else if (op.op === 'toTile') result = m.worldToTilePosition({ x: op.x, y: op.y });
    out.push({ result, tiles: m.getAllTiles(), collision: Array.from(m.collisionMatrix) });
  }
  return out;
}

it('tilemap golden', () => {
  const configs = [
    { width: 3, height: 2, tileSize: 16, elevationScale: 8 },
    { width: 12, height: 9, tileSize: 32, elevationScale: 4 },
    { width: 24, height: 24, tileSize: 16, elevationScale: 8 },
  ];
  const cases = configs.map((config) => {
    const ops: any[] = [];
    for (let x = 0; x < Math.min(config.width, 6); x++) {
      ops.push({ op: 'setTile', x, y: 1, patch: { type: 'grass', walkable: true, building: null, crop: null } });
      ops.push({ op: 'placeCrop', x, y: 1, crop: 'wheat' });
      if (x % 2 === 0) ops.push({ op: 'placeBuilding', x, y: 1, building: house(`b${x}`, x % 4 === 0 ? 'tree' : 'barn', x % 4 === 0 ? 'oak' : 'barn', x, 1) });
      ops.push({ op: 'walkable', x, y: 1 });
    }
    ops.push({ op: 'placeBuilding', x: 0, y: 0, building: house('w', 'Apple Tree', 'x', 0, 0) });
    ops.push({ op: 'placeBuilding', x: 1, y: 0, building: house('w2', 'street-tree', 'sprite_tree_1', 1, 0) });
    ops.push({ op: 'placeBuilding', x: 2, y: 0, building: house('w3', 'treehouse', 'forest', 2, 0) });
    ops.push({ op: 'walkable', x: -1, y: 0 }, { op: 'walkable', x: 1.5, y: 0 }, { op: 'walkable', x: 99, y: 99 });
    ops.push({ op: 'setTile', x: 1, y: 1, patch: { elevation: 2, type: 'water' } });
    ops.push({ op: 'range', x: 2, y: 2, r: 2 }, { op: 'range', x: 0, y: 0, r: 3.5 });
    ops.push({ op: 'getTile', x: 1, y: 1 }, { op: 'getTile', x: -1, y: 1 }, { op: 'toWorld', x: 1, y: 1 });
    ops.push({ op: 'toTile', x: 100, y: 33 }, { op: 'toTile', x: -1, y: -17 });
    const input = { config, ops };
    return { input, output: run(input) };
  });
  const iso: any[] = [];
  for (const [w, h] of [[64, 32], [48, 24]]) for (const [gx, gy] of [[0, 0], [3, 4], [-2, 5], [7, -1]]) {
    const s = gridToScreen(gx, gy, w, h);
    iso.push({ input: { iso: true, w, h, gx, gy, probe: [s.x + 0.3, s.y + 0.2] }, output: { screen: s, grid: screenToGrid(s.x + 0.3, s.y + 0.2, w, h) } });
  }
  writeGolden('tilemap', [...cases, ...iso]);
});
