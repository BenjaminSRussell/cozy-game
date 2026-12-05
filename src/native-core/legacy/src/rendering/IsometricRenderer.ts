// FALLBACK shim of the merge-base src/rendering/IsometricRenderer.ts: only the pure exhaustion helpers the
// original store needs (the canvas renderer is not part of the fallback).
export const EXHAUSTED_MESSAGE = 'You are exhausted!';

/** Isometric renderers currently constructed. The fallback store has none (the live store marks them dirty). */
export function liveIsometricRenderers(): Iterable<{ markDirty(): void }> {
  return [];
}


/** Empty stamina, or the flag sleep clears. A missing flag is not exhaustion. */
export function playerIsExhausted(player: object): boolean {
  if ('isExhausted' in player && (player as { isExhausted?: unknown }).isExhausted === true) return true;
  if ('stamina' in player) {
    const stamina = (player as { stamina?: unknown }).stamina;
    if (typeof stamina === 'number' && stamina <= 0) return true;
  }
  if ('exhausted' in player && (player as { exhausted?: unknown }).exhausted === true) return true;
  return false;
}

