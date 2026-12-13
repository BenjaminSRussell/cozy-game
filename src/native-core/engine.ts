/**
 * FALLBACK for wasm module `engine` (crates/cozy-core/src/game_engine.rs): the frame-loop accounting,
 * camera follow, terrain layout and sprite tables of the ORIGINAL src/engine/GameEngine.ts, with the
 * clocks passed in explicitly. Behaviour mirrors the Rust core exactly (parity tests compare them).
 */
import { Rng } from './rng';

export const FIXED_STEP = 1 / 60;
const MINUTES_PER_SECOND = 0.1;
const MAX_FRAME_TIME = 0.25;

export interface GameEngineConfig {
  targetFPS: number;
  timeScale: number;
  enableDebug: boolean;
  enablePhysics: boolean;
}

export interface EngineStats {
  fps: number;
  deltaTime: number;
  totalElapsedTime: number;
  renderedObjects: number;
  memoryUsage: number;
}

export function distanceSq(a: { x: number; y: number }, b: { x: number; y: number }): number {
  const dx = a.x - b.x;
  const dy = a.y - b.y;
  return dx * dx + dy * dy;
}

export class GameEngineCore {
  config: GameEngineConfig;
  stats: EngineStats = { fps: 0, deltaTime: 0, totalElapsedTime: 0, renderedObjects: 0, memoryUsage: 0 };
  isRunning = false;
  lastTimestamp = 0;
  frameCount = 0;
  fpsUpdateTime = 0;
  accumulator = 0;
  interpolationAlpha = 0;
  terrainSeed: number;
  gameTime = 0;
  realTimeAtStart = 0;
  pausedTime = 0;
  cameraTarget: { x: number; y: number; z: number } | null = null;
  cameraLerpSpeed = 0.1;

  constructor(config: Partial<GameEngineConfig> | undefined, terrainSeed: number) {
    this.config = { targetFPS: 60, timeScale: 1, enableDebug: false, enablePhysics: true, ...config };
    this.terrainSeed = terrainSeed;
  }

  start(perfNow: number, dateNow: number): boolean {
    if (this.isRunning) return false;
    this.isRunning = true;
    this.lastTimestamp = perfNow;
    this.realTimeAtStart = dateNow;
    this.fpsUpdateTime = perfNow;
    this.accumulator = 0;
    return true;
  }

  stop(): void {
    this.isRunning = false;
  }

  pause(dateNow: number): void {
    this.pausedTime = dateNow;
  }

  resume(dateNow: number): void {
    this.realTimeAtStart += dateNow - this.pausedTime;
    this.pausedTime = 0;
  }

  beginFrame(timestamp: number): { steps: number; alpha: number } | null {
    if (!this.isRunning) return null;
    // Cap a late frame so a backgrounded tab cannot dump seconds of game time.
    const frameTime = Math.min((timestamp - this.lastTimestamp) / 1000, MAX_FRAME_TIME);
    this.lastTimestamp = timestamp;
    this.accumulator += frameTime;
    this.stats.deltaTime = frameTime;
    let steps = 0;
    while (this.accumulator >= FIXED_STEP) {
      steps += 1;
      this.accumulator -= FIXED_STEP;
    }
    const alpha = this.accumulator / FIXED_STEP;
    this.interpolationAlpha = alpha;
    return { steps, alpha };
  }

  fixedUpdate(step: number, hasWorld: boolean) {
    this.gameTime += step * this.config.timeScale;
    this.stats.totalElapsedTime = this.gameTime;
    if (!hasWorld) return null;
    return {
      step,
      gameMinutes: step * MINUTES_PER_SECOND * this.config.timeScale,
      updateCamera: this.cameraTarget !== null,
      updatePhysics: this.config.enablePhysics,
    };
  }

  endFrame(timestamp: number): { autosaveDue: boolean; fpsUpdated: boolean } {
    const autosaveDue = this.frameCount % 3600 === 0;
    this.frameCount++;
    let fpsUpdated = false;
    if (timestamp - this.fpsUpdateTime >= 1000) {
      this.stats.fps = this.frameCount;
      this.frameCount = 0;
      this.fpsUpdateTime = timestamp;
      fpsUpdated = true;
    }
    return { autosaveDue, fpsUpdated };
  }

  setCameraTarget(target: { x: number; y: number; z: number }, lerpSpeed: number): void {
    this.cameraTarget = target;
    this.cameraLerpSpeed = lerpSpeed;
  }

  updateCamera(x: number, y: number): [number, number] | null {
    const t = this.cameraTarget;
    if (!t) return null;
    const s = this.cameraLerpSpeed;
    return [x + (t.x - x) * s, y + (t.y - y) * s];
  }

  getGameTime(): number {
    return this.gameTime;
  }

  getStats(): EngineStats {
    return { ...this.stats };
  }
}

/** Mulberry32 of the original `GameEngine.seededRandom` (period 2^32), seeded with `seed >>> 0`. */
export function seededRandom(seed: number): () => number {
  let s = seed >>> 0;
  return (): number => {
    s += 0x6d2b79f5;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t ^= t + Math.imul(t ^ (t >>> 7), 61 | t);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const STAGE_SUFFIXES: Record<number, string> = {
  0: '_seed',
  1: '_sprout',
  2: '_growing',
  3: '_mature',
  4: '_harvest',
  5: '_dead',
};

export function getCropSpriteForStage(cropType: string, stage: number): string {
  const safeStage = Math.max(0, Math.min(5, Math.floor(stage)));
  const suffix = STAGE_SUFFIXES[safeStage];
  if (suffix === undefined) return cropType;
  return `${cropType}${suffix}`;
}

export interface TerrainTile {
  id: string;
  spriteId: string;
  x: number;
  y: number;
  scale: number;
  rotation: number;
  opacity: number;
}

/** Grass tile variation (32 px grid), x-major, same draw order as the original `queueTerrain`. */
export function terrainTiles(seed: number, mapW: number, mapH: number): TerrainTile[] {
  const random = seededRandom(seed);
  const out: TerrainTile[] = [];
  for (let x = 0; x < mapW; x += 32) {
    for (let y = 0; y < mapH; y += 32) {
      const variation = Math.floor(random() * 3);
      const spriteId = variation === 0 ? 'grass' : variation === 1 ? 'grass_variant1' : 'grass_variant2';
      const rotation = random() > 0.8 ? (Math.PI / 2) * Math.floor(random() * 4) : 0;
      const scale = 0.95 + random() * 0.1;
      const opacity = 0.9 + random() * 0.1;
      out.push({ id: `tile_${x}_${y}`, spriteId, x, y, scale, rotation, opacity });
    }
  }
  return out;
}

export function weatherOverlay(kind: string): { spriteId: string; opacity: number; tint: string } | null {
  switch (kind) {
    case 'drought':
      return { spriteId: 'heat_wave', opacity: 0.2, tint: '#FFA500' };
    case 'flood':
      return { spriteId: 'water_overlay', opacity: 0.4, tint: '#4169E1' };
    case 'rain':
      return { spriteId: 'rain_effect', opacity: 0.3, tint: '#87CEEB' };
    case 'storm':
      return { spriteId: 'storm_cloud', opacity: 0.5, tint: '#696969' };
    default:
      return null;
  }
}

export function damSprite(type: string): string {
  return type === 'small_dam' ? 'small_dam_sprite' : type === 'medium_dam' ? 'medium_dam_sprite' : 'large_dam_sprite';
}

export interface EngineHost {
  engine: GameEngineCore | null;
  rng: Rng;
}
