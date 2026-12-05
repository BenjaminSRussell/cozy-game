import { it } from 'vitest';
import { plain, writeGolden } from '../helper';
import { CameraSystem } from '@base/src/rendering/CameraSystem';

function snap(c: any) {
  return plain({
    position: c.position, zoom: c.zoom, rotation: c.rotation, targetPosition: c.targetPosition,
    targetZoom: c.targetZoom, shakeOffset: c.shakeOffset, shake: c.shake ?? null, bounds: c.bounds,
    world: c.getWorldBounds(), matrix: c.getMatrix(),
  });
}

function run(input: { ops: any[] }) {
  const c: any = new CameraSystem(800, 600);
  return input.ops.map((op) => {
    let result: unknown = null;
    switch (op.op) {
      case 'update': c.update(op.dt); break;
      case 'moveTo': c.moveTo(op.p); break;
      case 'moveBy': c.moveBy(op.p); break;
      case 'setPosition': c.setPosition(op.p); break;
      case 'zoomTo': c.zoomTo(op.v); break;
      case 'zoomBy': c.zoomBy(op.v); break;
      case 'setZoom': c.setZoom(op.v); break;
      case 'rotateTo': c.rotateTo(op.v); break;
      case 'rotateBy': c.rotateBy(op.v); break;
      case 'shake': c.startShake(op.i, op.d, op.f); break;
      case 'follow': c.followPlayer(op.p, op.farm); break;
      case 'bounds': c.setBounds({ min: op.min, max: op.max, enabled: true }); break;
      case 'resize': c.resize(op.w, op.h); break;
      case 'w2s': result = c.worldToScreen(op.p); break;
      case 's2w': result = c.screenToWorld(op.p); break;
      case 'cull': {
        const r = c.cullObjects(op.objects, op.padding);
        result = { visible: r.visibleObjects.map((o: any) => o.id), culled: r.culledObjects.map((o: any) => o.id), ratio: r.cullingRatio };
        break;
      }
    }
    return plain({ result, state: snap(c) });
  });
}

it('camera golden', () => {
  const farm = { minX: -300, minY: -200, maxX: 900, maxY: 700 };
  const objects = [0, 1, 2, 3, 4].map((i) => ({ id: String(i), position: { x: i * 300 - 200, y: i * 120 - 100 }, size: { x: 64, y: 64 }, scale: i % 2 ? { x: 2, y: 2 } : undefined, visible: i === 3 ? false : undefined }));
  const cases = [
    [
      { op: 'moveTo', p: { x: 240, y: -80 } }, { op: 'zoomTo', v: 2 }, { op: 'rotateTo', v: 0.3 },
      ...Array.from({ length: 40 }, (_, i) => ({ op: 'update', dt: i % 7 === 0 ? 0.05 : 1 / 60 })),
      { op: 'w2s', p: { x: 10, y: 20 } }, { op: 's2w', p: { x: 400, y: 300 } }, { op: 'cull', objects, padding: 10 },
    ],
    [
      { op: 'setZoom', v: 1.5 }, { op: 'setPosition', p: { x: 400, y: 300 } }, { op: 'follow', p: { x: 1200, y: -300 }, farm },
      ...Array.from({ length: 60 }, () => ({ op: 'update', dt: 1 / 60 })), { op: 'resize', w: 1024, h: 768 },
      ...Array.from({ length: 10 }, () => ({ op: 'update', dt: 1 / 30 })),
    ],
    [
      { op: 'shake', i: 12, d: 0.6, f: 15 }, { op: 'moveBy', p: { x: 100, y: 50 } }, { op: 'zoomBy', v: 1.7 }, { op: 'rotateBy', v: -0.4 },
      ...Array.from({ length: 50 }, () => ({ op: 'update', dt: 1 / 60 })),
      { op: 'bounds', min: { x: -50, y: -50 }, max: { x: 400, y: 300 } },
      ...Array.from({ length: 20 }, () => ({ op: 'update', dt: 1 / 60 })),
    ],
  ].map((ops) => ({ input: { ops }, output: run({ ops }) }));
  writeGolden('camera', cases);
});
