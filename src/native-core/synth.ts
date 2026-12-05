/**
 * FALLBACK for `Game.synth`: the audio beds exactly as the ORIGINAL SeasonalAudioSystem / WindSystem filled
 * their buffers (the per-sample loops are lifted out of those classes), drawing noise from the game's audio rng.
 */
import { canonicalSeason, renderBgm } from './legacy/src/systems/SeasonalAudioSystem';
import { Rng } from './rng';

export function synthesize(rng: Rng, kind: string, seconds: number, sampleRate: number, season: string): Float32Array {
  const rate = sampleRate > 0 ? sampleRate : 44100;
  const length = Math.max(1, Math.floor(rate * seconds));
  const data = new Float32Array(length);
  const random = () => rng.next();
  switch (kind) {
    case 'bgm':
      renderBgm(data, rate, canonicalSeason(season));
      break;
    case 'rain': {
      let low = 0;
      for (let i = 0; i < data.length; i++) {
        const white = random() * 2 - 1;
        low += 0.05 * (white - low);
        data[i] = Math.max(-1, Math.min(1, low * 3.5));
      }
      break;
    }
    case 'wind': {
      let low = 0;
      for (let i = 0; i < data.length; i++) {
        const white = random() * 2 - 1;
        low += 0.03 * (white - low);
        const gust = 0.25 + 0.75 * (0.5 + 0.5 * Math.sin((2 * Math.PI * i) / data.length));
        data[i] = Math.max(-1, Math.min(1, low * 6 * gust));
      }
      break;
    }
    case 'crickets':
      for (let i = 0; i < data.length; i++) {
        const t = i / rate;
        const gate = Math.sin(2 * Math.PI * 14 * t);
        const chirp = gate > 0.85 ? (gate - 0.85) / 0.15 : 0;
        data[i] = Math.sin(2 * Math.PI * 4700 * t) * chirp * 0.5;
      }
      break;
    case 'thunder':
      for (let i = 0; i < data.length; i++) {
        const t = i / rate;
        const env = Math.exp(-t * 4);
        const noise = (random() * 2 - 1) * env;
        const boom = Math.sin(2 * Math.PI * 55 * t) * env;
        data[i] = Math.max(-1, Math.min(1, boom * 0.8 + noise * 0.5));
      }
      break;
    case 'ambientWind': {
      let low = 0;
      for (let i = 0; i < data.length; i++) {
        const white = random() * 2 - 1;
        low += 0.02 * (white - low);
        data[i] = Math.max(-1, Math.min(1, low * 8));
      }
      break;
    }
    default:
      throw new Error(`unknown audio bed ${kind}`);
  }
  return data;
}
