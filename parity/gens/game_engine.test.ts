import { it, vi } from 'vitest';
import { writeGolden } from '../helper';

vi.hoisted(() => {
  const memory = new Map<string, string>();
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true,
    value: {
      getItem: (k: string) => memory.get(k) ?? null,
      setItem: (k: string, v: string) => { memory.set(k, String(v)); },
      removeItem: (k: string) => { memory.delete(k); },
      clear: () => memory.clear(),
      key: (i: number) => Array.from(memory.keys())[i] ?? null,
      get length() { return memory.size; },
    },
  });
});

import { useGameStore } from '@base/src/store/gameStore';
import { GameEngine } from '@base/src/engine/GameEngine';

function snap(e: any) {
  return {
    stats: e.stats, isRunning: e.isRunning, lastTimestamp: e.lastTimestamp, frameCount: e.frameCount,
    fpsUpdateTime: e.fpsUpdateTime, accumulator: e.accumulator, interpolationAlpha: e.interpolationAlpha,
    gameTime: e.getGameTime(), realTimeAtStart: e.realTimeAtStart, pausedTime: e.pausedTime,
    cameraTarget: e.cameraTarget ?? null, cameraLerpSpeed: e.cameraLerpSpeed,
    terrainSeed: e.terrainSeed,
  };
}

function run(ops: any[], config?: any) {
  let pending: ((t: number) => void) | null = null;
  let clock = 0;
  vi.stubGlobal('requestAnimationFrame', (cb: (t: number) => void) => { pending = cb; return 1; });
  vi.stubGlobal('cancelAnimationFrame', () => undefined);
  const perf = vi.spyOn(performance, 'now');
  const dateNow = vi.spyOn(Date, 'now').mockImplementation(() => clock);
  try {
    const engine: any = new GameEngine(undefined, config);
    engine.terrainSeed = 0.5;
    return ops.map((op) => {
      let result: unknown = null;
      switch (op.op) {
        case 'start': clock = op.date; perf.mockReturnValue(op.perf); engine.start(); break;
        case 'frame': { const cb = pending; pending = null; if (cb) cb(op.ts); break; }
        case 'stop': engine.stop(); break;
        case 'pause': clock = op.date; engine.pause(); break;
        case 'resume': clock = op.date; engine.resume(); break;
        case 'camera': engine.setCameraTarget(op.target, op.lerp); break;
        case 'cameraDefault': engine.setCameraTarget(op.target); break;
        case 'sprites': result = op.cases.map(([t, s]: [string, number]) => engine.getCropSpriteForStage(t, s)); break;
        case 'seeded': { const r = engine.seededRandom(op.seed); result = Array.from({ length: 8 }, () => r()); break; }
        case 'terrain': {
          engine.terrainSeed = op.seed;
          useGameStore.setState({ world: { mapSize: { x: op.w, y: op.h } } as any });
          engine.renderer.clearQueue?.();
          engine.renderer.renderQueue = [];
          engine.stats.renderedObjects = 0;
          engine.queueTerrain();
          result = engine.renderer.renderQueue;
          useGameStore.setState({ world: null });
          break;
        }
      }
      return { result: JSON.parse(JSON.stringify(result ?? null)), state: JSON.parse(JSON.stringify(snap(engine))) };
    });
  } finally {
    vi.unstubAllGlobals();
    perf.mockRestore();
    dateNow.mockRestore();
  }
}

it('game engine golden', () => {
  const frames = (ts: number[]) => ts.map((t) => ({ op: 'frame', ts: t }));
  const seqs: Array<{ ops: any[]; config?: any }> = [
    {
      ops: [
        { op: 'frame', ts: 10 },
        { op: 'start', perf: 1000, date: 1_700_000_000_000 },
        { op: 'start', perf: 5000, date: 1_800_000_000_000 },
        ...frames([1000, 1016.7, 1033.4, 1050, 1100, 1500, 2100, 7000, 7010, 7020, 8100, 9200]),
        { op: 'pause', date: 1_700_000_010_000 }, { op: 'resume', date: 1_700_000_017_500 },
        { op: 'camera', target: { x: 5, y: 6, z: 0 }, lerp: 0.3 }, { op: 'cameraDefault', target: { x: -2, y: 8.5, z: 1 } },
        ...frames(Array.from({ length: 130 }, (_, i) => 9300 + i * 16.67)),
        { op: 'stop' }, ...frames([20000]), { op: 'start', perf: 30000, date: 1_700_000_100_000 }, ...frames([30016, 31100]),
      ],
    },
    {
      config: { timeScale: 2.5, enablePhysics: false, targetFPS: 30 },
      ops: [{ op: 'start', perf: 0, date: 0 }, ...frames(Array.from({ length: 80 }, (_, i) => i * 33.3)), { op: 'pause', date: 5 }, { op: 'resume', date: 100 }],
    },
    {
      ops: [
        { op: 'sprites', cases: [['wheat', 0], ['corn', 1.9], ['tomato', 2], ['x', 3.5], ['y', 4], ['z', 5], ['w', 7], ['v', -3], ['u', 0.2], ['t', Number.NaN]] },
        ...[0, 1, 42, 12345, 4294967295, 4294967296 + 7, -5, 1.5].map((seed) => ({ op: 'seeded', seed })),
        { op: 'terrain', seed: 12345, w: 128, h: 96 }, { op: 'terrain', seed: 0.5, w: 64, h: 64 }, { op: 'terrain', seed: 987654321, w: 100, h: 40 },
      ],
    },
  ];
  writeGolden('game_engine', seqs.map((s) => ({ input: s, output: run(s.ops, s.config) })));
});
