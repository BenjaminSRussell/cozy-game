import { it } from 'vitest';
import { withSeed, writeGolden } from '../helper';
import {
  canonicalSeason, isCricketHour, isPlayerIndoors, isRainyWeather, renderBgm, SeasonalAudioSystem,
} from '@base/src/systems/SeasonalAudioSystem';

const RATE = 800;

function makeCtx(log: Array<{ kind: string; data: number[] }>) {
  const param = () => ({ value: 1, setValueAtTime() {}, linearRampToValueAtTime() {}, cancelScheduledValues() {} });
  const node = () => ({ connect: (n: unknown) => n, disconnect() {}, gain: param(), frequency: param(), Q: param(), start() {}, stop() {} });
  return class {
    state = 'running'; currentTime = 0; sampleRate = RATE; destination = {};
    resume() { return Promise.resolve(); }
    createGain() { return node(); }
    createBiquadFilter() { return node(); }
    createBufferSource() { return node(); }
    createBuffer(_c: number, length: number) {
      const data = new Float32Array(length);
      const stack = new Error().stack ?? '';
      const kind = ['startMusic', 'startRain', 'startWind', 'startCrickets', 'maybeThunder'].find((k) => stack.includes(k)) ?? 'unknown';
      const entry = { kind, data: [] as number[] };
      log.push(entry);
      pending.push({ entry, data });
      return { getChannelData: () => data, length, sampleRate: RATE };
    }
  };
}
const pending: Array<{ entry: { kind: string; data: number[] }; data: Float32Array }> = [];

function runSystem(seed: number, steps: any[]) {
  return withSeed(seed, () => {
    const log: Array<{ kind: string; data: number[] }> = [];
    pending.length = 0;
    (globalThis as any).AudioContext = makeCtx(log);
    (globalThis as any).document = undefined;
    const sys = new SeasonalAudioSystem();
    try {
      for (const st of steps) sys.update(st);
    } finally {
      delete (globalThis as any).AudioContext;
    }
    for (const p of pending) p.entry.data = Array.from(p.data);
    return log;
  });
}

it('seasonal audio golden', () => {
  const seasons = ['spring', 'Summer', ' fall ', 'winter', 'monsoon', ''];
  const pure = {
    seasons: seasons.map((s) => canonicalSeason(s)),
    cricket: [-1, 0, 1.99, 2, 8, 19.99, 20, 23.5, 24, 30, Number.NaN].map((h) => isCricketHour(h)),
    rainy: ['rain', 'rainy', 'storm', 'flood', 'sunny', 'Rain', ''].map((w) => isRainyWeather(w)),
    indoors: [
      [{ x: 1.5, y: 1.5 }, [{ position: { x: 1, y: 1 }, dimensions: { x: 2, y: 2 } }]],
      [{ x: 3.5, y: 1.5 }, [{ position: { x: 1, y: 1 }, size: { x: 2, y: 2 } }]],
      [{ x: 1.2, y: 1.2 }, [{ position: { x: 1, y: 1 } }]],
      [{ x: 2.2, y: 1.2 }, [{ position: { x: 1, y: 1 } }]],
      [{ x: 0, y: 0 }, null],
      [{ x: -0.5, y: 0 }, [{ position: { x: -1, y: 0 }, dimensions: { x: 0.2, y: 0 } }]],
    ].map(([p, b]) => isPlayerIndoors(p as any, b as any)),
    bgm: ['spring', 'summer', 'autumn', 'winter'].flatMap((s) => [800, 0, 44100 / 20].map((rate) => {
      const d = new Float32Array(1000);
      renderBgm(d, rate, s as any);
      return { season: s, rate, data: Array.from(d) };
    })),
  };
  const scenarios = [
    { seed: 5, steps: [{ season: 'winter', weather: 'rain', hour: 21, indoors: false }, { hour: 12 }, { weather: 'storm', season: 'summer' }, { weather: 'clear' }] },
    { seed: 77, steps: [{ season: 'autumn', weather: 'sunny', hour: 3 }, { weather: 'flood', hour: 22 }, { season: 'spring' }] },
  ];
  writeGolden('seasonal_audio_system', [
    { input: { kind: 'pure' }, output: pure },
    ...scenarios.map((s) => ({ input: { kind: 'system', ...s }, output: runSystem(s.seed, s.steps) })),
  ]);
});
