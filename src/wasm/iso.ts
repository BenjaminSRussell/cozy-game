/** Isometric projection (crates/cozy-core/src/tile_map.rs). Direct wasm calls, no JSON. */
import { wasmExports } from './loader';

/** Isometric grid point. x grows down-right and y grows down-left. */
export function gridToScreen(
  gridX: number,
  gridY: number,
  tileWidth: number,
  tileHeight: number,
): { x: number; y: number } {
  const p = wasmExports().iso_grid_to_screen(gridX, gridY, tileWidth, tileHeight);
  return { x: p[0], y: p[1] };
}

/** Inverse of gridToScreen; floors so a sample in [n, n + 1) lands on cell n. */
export function screenToGrid(
  screenX: number,
  screenY: number,
  tileWidth: number,
  tileHeight: number,
): { gridX: number; gridY: number } {
  const p = wasmExports().iso_screen_to_grid(screenX, screenY, tileWidth, tileHeight);
  return { gridX: p[0], gridY: p[1] };
}
