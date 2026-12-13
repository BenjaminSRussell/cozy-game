/**
 * Native (Hermes) fallback core: same surface as the wasm-bindgen package (`Game`, `call`, direct math / iso
 * exports), implemented by the ORIGINAL TypeScript logic. See ./game.ts for the design notes.
 */
import { NativeGame } from './game';
import { clamp, lerp, smoothstep } from './legacy/src/utils/math';
import { gridToScreen, screenToGrid } from './legacy/src/engine/TileMap';

export class Game extends NativeGame {
  wind_at(x: number, y: number): Float64Array {
    return this.windAt(x, y);
  }

  wind_update(dt: number): void {
    this.windUpdate(dt);
  }

  free(): void {
    // Garbage collected; nothing to release.
  }
}

/** Stateless one-shot call (fresh state each time); handy for pure helpers. */
export function call(module: string, func: string, args: string): string {
  return new Game(0).call(module, func, args);
}

export const math_lerp = lerp;
export const math_clamp = clamp;
export const math_smoothstep = smoothstep;

export function iso_grid_to_screen(gridX: number, gridY: number, tileWidth: number, tileHeight: number): Float64Array {
  const p = gridToScreen(gridX, gridY, tileWidth, tileHeight);
  return Float64Array.of(p.x, p.y);
}

export function iso_screen_to_grid(screenX: number, screenY: number, tileWidth: number, tileHeight: number): Float64Array {
  const p = screenToGrid(screenX, screenY, tileWidth, tileHeight);
  return Float64Array.of(p.gridX, p.gridY);
}

/** Nothing to instantiate: the logic is plain JavaScript. */
export default async function init(): Promise<void> {}
export function initSync(): void {}
