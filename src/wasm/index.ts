/**
 * Shell entry for the Rust core. The one shared game instance lives here so the zustand store and
 * engine wrappers all talk to the same state:
 *
 *   await bootWasm(seed)      // before first render (see WasmGate)
 *   call<T>('module', 'fn', args)
 */
import { callGame, createGame, initWasm, resetWasmForTests, type CozyGame, type InitOptions } from './loader';

export { initWasm, wasmSupported, wasmReady, usingNativeFallback, callPure, createGame, callGame, unwrap } from './loader';
export type { CozyGame } from './loader';

let shared: CozyGame | null = null;

export async function bootWasm(seed: number = (Date.now() & 0xffffffff) >>> 0, options?: InitOptions): Promise<CozyGame> {
  await initWasm(options);
  shared ??= createGame(seed);
  return shared;
}

/** Replace the shared game (e.g. new game / load slot) with a fresh one using `seed`. */
export function resetGame(seed: number): CozyGame {
  shared?.free();
  shared = createGame(seed);
  return shared;
}

export function game(): CozyGame {
  if (!shared) throw new Error('bootWasm() has not completed');
  return shared;
}

/** Typed call on the shared game. */
export function call<T = unknown>(module: string, func: string, args?: unknown): T {
  return callGame<T>(game(), module, func, args);
}

/** Drop the shared game and the loaded core (tests that switch between the wasm core and the fallback). */
export function shutdownCoreForTests(): void {
  shared?.free();
  shared = null;
  resetWasmForTests();
}
