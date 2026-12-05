/**
 * Shapes crossing the TS <-> Rust boundary. The Rust core stores `player.unlocks` as a JSON array;
 * the TypeScript `PlayerState.unlocks` type is a `Set<string>`. Older saves serialized the Set as `{}`.
 */
import type { GameWorld } from '../types/game';

type WireWorld = Omit<GameWorld, 'player'> & { player?: Record<string, unknown> };

function unlocksToArray(value: unknown): string[] {
  if (value instanceof Set) return Array.from(value as Set<string>);
  return Array.isArray(value) ? (value as string[]) : [];
}

/** World as the Rust core wants it (unlocks as an array). Accepts a Set, an array, or a legacy `{}`. */
export function worldToWire(world: GameWorld | Record<string, unknown> | null): unknown {
  if (!world) return null;
  const w = world as unknown as WireWorld;
  if (!w.player) return w;
  return { ...w, player: { ...w.player, unlocks: unlocksToArray(w.player.unlocks) } };
}

/** World as the UI expects it (unlocks as a Set). */
export function worldFromWire(world: unknown): GameWorld | null {
  if (!world) return null;
  const w = world as WireWorld;
  if (!w.player) return w as unknown as GameWorld;
  return { ...w, player: { ...w.player, unlocks: new Set(unlocksToArray(w.player.unlocks)) } } as unknown as GameWorld;
}

/** JSON.stringify replacer that writes a Set as an array (used for localStorage persistence). */
export function setReplacer(_key: string, value: unknown): unknown {
  return value instanceof Set ? Array.from(value) : value;
}
