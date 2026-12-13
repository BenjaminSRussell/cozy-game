// FALLBACK shim of the merge-base src/systems/AudioManager.ts: only the pure footstep-surface logic
// (playback stays in the live AudioManager). `AudioManager` is a no-op stand-in for SeasonalAudioSystem's mute.
export class AudioManager {
  private static instance: AudioManager;
  static getInstance(): AudioManager {
    if (!this.instance) this.instance = new AudioManager();
    return this.instance;
  }
  muteAll(): void {}
  unmuteAll(): void {}
}

export const FOOTSTEP_SURFACES = ['grass', 'dirt', 'stone_path', 'wood_floor', 'water_puddle'] as const;
export type FootstepSurface = (typeof FOOTSTEP_SURFACES)[number];

export interface FootstepQuery {
  x: number;
  y: number;
  weather?: string | null;
  roads?: readonly { position: { x: number; y: number }; grade?: string | null; type?: string | null }[] | null;
  plots?: readonly { position: { x: number; y: number }; tilled?: boolean | null }[] | null;
  buildings?: readonly {
    position: { x: number; y: number };
    dimensions?: { x: number; y: number } | null;
    size?: { x: number; y: number } | null;
  }[] | null;
}

function isFootstepSurface(surface: string): surface is FootstepSurface {
  return (FOOTSTEP_SURFACES as readonly string[]).includes(surface);
}

function sameTile(x: number, y: number, position: { x: number; y: number }): boolean {
  return Math.floor(position.x) === Math.floor(x) && Math.floor(position.y) === Math.floor(y);
}

function coversFootprint(
  x: number,
  y: number,
  origin: { x: number; y: number },
  width: number,
  height: number,
): boolean {
  const tx = Math.floor(x);
  const ty = Math.floor(y);
  const ox = Math.floor(origin.x);
  const oy = Math.floor(origin.y);
  const w = Math.max(1, Math.floor(width));
  const h = Math.max(1, Math.floor(height));
  return tx >= ox && tx < ox + w && ty >= oy && ty < oy + h;
}

/** Ground the player is walking on. Rain on open grass is a puddle; floors and paths win. */
export function footstepSurfaceAt(query: FootstepQuery): FootstepSurface {
  const buildings = query.buildings ?? [];
  for (const building of buildings) {
    const width = building.dimensions?.x ?? building.size?.x ?? 1;
    const height = building.dimensions?.y ?? building.size?.y ?? 1;
    if (coversFootprint(query.x, query.y, building.position, width, height)) return 'wood_floor';
  }

  const roads = query.roads ?? [];
  for (const road of roads) {
    if (!sameTile(query.x, query.y, road.position)) continue;
    const grade = (road.grade ?? '').toLowerCase();
    const type = (road.type ?? '').toLowerCase();
    if (grade === 'paved' || type === 'paved' || grade === 'stone' || type === 'stone') return 'stone_path';
    return 'dirt';
  }

  const plots = query.plots ?? [];
  for (const plot of plots) {
    if (plot.tilled && sameTile(query.x, query.y, plot.position)) return 'dirt';
  }

  const weather = (query.weather ?? '').trim().toLowerCase();
  if (weather === 'rain' || weather === 'rainy' || weather === 'storm' || weather === 'flood') return 'water_puddle';
  return 'grass';
}
