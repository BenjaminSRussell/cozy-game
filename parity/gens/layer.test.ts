import { it, vi } from 'vitest';
import { mulberry32, plain, writeGolden } from '../helper';
import { LayerSystem } from '@base/src/rendering/LayerSystem';
import { CameraSystem } from '@base/src/rendering/CameraSystem';

type Op = { func: string; args?: any };

const layerJson = (l: any) => ({
  config: l.config, objects: Array.from(l.objects.values()), dirty: l.dirty, lastRenderTime: l.lastRenderTime, stats: l.stats,
});

function run(rawOps: Op[]) {
  const ops: Op[] = plain(rawOps); // TS mutates objects passed in; keep the recorded input pristine
  vi.spyOn(performance, 'now').mockReturnValue(5);
  const cam = new CameraSystem(800, 600);
  const sys: any = new LayerSystem({} as any, cam);
  const snap = () => plain({ layers: sys.getAllLayers().map(layerJson), order: sys.renderOrder });
  const initial = snap();
  const steps = ops.map((op) => {
    const a = op.args ?? {};
    let result: unknown = null;
    try {
      switch (op.func) {
        case 'setCamera': cam.position = a.position; cam.zoom = a.zoom; cam.rotation = a.rotation; break;
        case 'createLayer': result = layerJson(sys.createLayer(a.config)); break;
        case 'removeLayer': result = sys.removeLayer(a.layerId); break;
        case 'getLayer': { const l = sys.getLayer(a.layerId); result = l ? layerJson(l) : null; break; }
        case 'getVisibleLayers': result = sys.getVisibleLayers().map(layerJson); break;
        case 'addObjectToLayer': result = sys.addObjectToLayer(a.object, a.layerId); break;
        case 'removeObjectFromLayer': result = sys.removeObjectFromLayer(a.objectId, a.layerId); break;
        case 'moveObjectToLayer': result = sys.moveObjectToLayer(a.objectId, a.fromLayerId, a.toLayerId); break;
        case 'setLayerVisibility': sys.setLayerVisibility(a.layerId, a.visible); break;
        case 'setLayerOpacity': sys.setLayerOpacity(a.layerId, a.opacity); break;
        case 'setLayerParallax': sys.setLayerParallax(a.layerId, a.factor); break;
        case 'addLayerEffect': result = sys.addLayerEffect(a.layerId, a.effect); break;
        case 'removeLayerEffect': result = sys.removeLayerEffect(a.layerId, a.effectId); break;
        case 'update': sys.update(a.deltaTime); break;
        case 'renderPlan': {
          const draws: any[] = [];
          let cur: any = null;
          const ctx: any = {
            canvas: { width: 800, height: 600 }, globalAlpha: 1, globalCompositeOperation: 'source-over', filter: '', fillStyle: '', strokeStyle: '',
            save() {}, restore() {}, scale() {}, rotate() {}, fillRect() {},
            translate(x: number, y: number) { cur = { x, y }; },
            strokeRect(_x: number, _y: number, w: number, h: number) { draws.push({ ...cur, w, h }); },
          };
          sys.render(ctx);
          result = draws;
          break;
        }
        case 'recordRenderTime': { const l = sys.getLayer(a.layerId); if (l) { l.lastRenderTime = a.ms; l.stats.renderTime = a.ms; } break; }
        case 'getLayerStats': result = sys.getLayerStats(); break;
        case 'getSystemStats': result = sys.getSystemStats(); break;
        case 'clearAllLayers': sys.clearAllLayers(); break;
        case 'layer.updateObject': sys.getLayer(a.layerId).updateObject(a.objectId, a.updates); break;
        case 'layer.getVisibleObjects': result = sys.getLayer(a.layerId).getVisibleObjects(cam).map((o: any) => o.id); break;
        case 'layer.getEffect': result = sys.getLayer(a.layerId).getEffect(a.effectId) ?? null; break;
        case 'layer.clearObjects': sys.getLayer(a.layerId).clearObjects(); break;
        case 'dispose': sys.dispose(); break;
        default: throw new Error(op.func);
      }
    } catch (e: any) {
      result = { error: e.message };
    }
    return plain({ result, state: snap() });
  });
  vi.restoreAllMocks();
  return { initial, steps };
}

const ids = ['background', 'far_background', 'terrain', 'buildings', 'objects', 'characters', 'effects', 'ui'];

function genOps(seed: number): Op[] {
  const r = mulberry32(seed);
  const ri = (n: number) => Math.floor(r() * n);
  const ops: Op[] = [];
  let n = 0;
  const mkObj = () => {
    const o: any = { id: `o${n++}`, layerId: 'terrain', position: { x: Math.round((r() - 0.3) * 1600), y: Math.round((r() - 0.3) * 1200) }, size: { x: 16 + ri(48), y: 16 + ri(48) }, textureId: `tex${ri(3)}` };
    if (r() < 0.3) o.scale = { x: 1 + r(), y: 1 + r() };
    if (r() < 0.2) o.visible = false;
    if (r() < 0.2) o.tint = '#ff8800';
    if (r() < 0.2) o.opacity = 0.5;
    if (r() < 0.2) o.rotation = r();
    return o;
  };
  for (let i = 0; i < 70; i++) {
    const k = ri(14);
    if (k < 5) ops.push({ func: 'addObjectToLayer', args: { object: mkObj(), layerId: ids[ri(ids.length + 1)] ?? 'nope' } });
    else if (k === 5) ops.push({ func: 'removeObjectFromLayer', args: { objectId: `o${ri(n + 1)}`, layerId: r() < 0.5 ? undefined : ids[ri(ids.length)] } });
    else if (k === 6) ops.push({ func: 'moveObjectToLayer', args: { objectId: `o${ri(n + 1)}`, fromLayerId: ids[ri(ids.length)], toLayerId: ids[ri(ids.length)] } });
    else if (k === 7) ops.push({ func: 'setCamera', args: { position: { x: Math.round((r() - 0.5) * 800), y: Math.round((r() - 0.5) * 600) }, zoom: 0.5 + r() * 2, rotation: r() < 0.5 ? 0 : (r() - 0.5) } });
    else if (k === 8) ops.push({ func: 'setLayerVisibility', args: { layerId: ids[ri(ids.length)], visible: r() < 0.7 } });
    else if (k === 9) ops.push({ func: 'setLayerOpacity', args: { layerId: ids[ri(ids.length)], opacity: (r() - 0.2) * 1.6 } });
    else if (k === 10) ops.push({ func: 'layer.updateObject', args: { layerId: 'terrain', objectId: `o${ri(n + 1)}`, updates: { position: { x: ri(900), y: ri(700) }, visible: true } } });
    else if (k === 11) ops.push({ func: 'layer.getVisibleObjects', args: { layerId: ids[ri(ids.length)] } });
    else ops.push({ func: 'renderPlan' });
    if (i % 17 === 0) ops.push({ func: 'renderPlan' });
  }
  ops.push({ func: 'getLayerStats' }, { func: 'getSystemStats' });
  return ops;
}

it('layer golden', () => {
  const eff = (id: string) => ({ id, type: 'blur', enabled: true, parameters: { radius: 2 } });
  const extra = (id: string, z: number) => ({ id, name: id, zIndex: z, visible: true, parallaxFactor: { x: 0.9, y: 0.9 }, opacity: 1, blendMode: 'source-over', effects: [], cullingEnabled: true, batchingEnabled: false, renderOrder: 'back-to-front' });
  const lifecycle: Op[] = [
    { func: 'setCamera', args: { position: { x: 100, y: 50 }, zoom: 1.5, rotation: 0.2 } },
    { func: 'createLayer', args: { config: extra('extra_a', 150) } },
    { func: 'createLayer', args: { config: extra('extra_b', 20) } },
    { func: 'createLayer', args: { config: extra('extra_c', 350) } },
    { func: 'createLayer', args: { config: extra('extra_d', 360) } },
    { func: 'createLayer', args: { config: extra('extra_over', 370) } },
    { func: 'createLayer', args: { config: { ...extra('terrain', 90), name: 'Terrain2', effects: [eff('x')] } } },
    { func: 'addLayerEffect', args: { layerId: 'ui', effect: eff('e1') } },
    { func: 'addLayerEffect', args: { layerId: 'nope', effect: eff('e1') } },
    { func: 'layer.getEffect', args: { layerId: 'ui', effectId: 'e1' } },
    { func: 'removeLayerEffect', args: { layerId: 'ui', effectId: 'e1' } },
    { func: 'removeLayerEffect', args: { layerId: 'ui', effectId: 'e1' } },
    { func: 'setLayerParallax', args: { layerId: 'terrain', factor: { x: 0.4, y: 0.7 } } },
    { func: 'getVisibleLayers' },
    { func: 'removeLayer', args: { layerId: 'extra_a' } },
    { func: 'removeLayer', args: { layerId: 'extra_a' } },
    { func: 'createLayer', args: { config: extra('extra_over', 370) } },
    { func: 'update', args: { deltaTime: 0.016 } },
    { func: 'recordRenderTime', args: { layerId: 'terrain', ms: 3.5 } },
    { func: 'getSystemStats' },
    { func: 'clearAllLayers' },
    { func: 'getLayer', args: { layerId: 'terrain' } },
    { func: 'dispose' },
    { func: 'getSystemStats' },
  ];
  const cases = [genOps(1), genOps(77), genOps(31337), lifecycle].map((ops) => ({ input: { ops }, output: run(ops) }));
  writeGolden('layer', cases);
});
