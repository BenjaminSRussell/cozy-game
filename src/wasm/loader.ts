/**
 * WASM loader for the Rust game core (crates/cozy-wasm, built by `npm run wasm:build`).
 *
 * Web (Expo web / Metro): the wasm-bindgen glue and .wasm are copied to public/wasm/ and served as
 * static files at <base>/wasm/. Metro must not bundle them (it cannot parse `import.meta`), so the
 * glue is loaded with a native dynamic import hidden from the bundler.
 * Node (vitest): the files are read from web-pkg/cozy-wasm and instantiated synchronously.
 * Native iOS/Android (Hermes) has no WebAssembly: `initWasm` then loads the TypeScript fallback core
 * (src/native-core, the original game logic behind the same dispatcher interface) through the
 * platform-split `./nativeFallback`, which only exists in native bundles.
 */
import { loadNativeFallback } from './nativeFallback';

/** Minimal shape of the wasm-bindgen `Game` class (kept local so a fresh checkout type-checks without a build). */
export interface CozyGame {
  call(module: string, func: string, argsJson: string): string;
  /** Wind vector [x, y, strength] (direct export, no JSON). */
  wind_at(x: number, y: number): Float64Array;
  wind_update(dt: number): void;
  /** Mono audio bed samples: bgm | rain | wind | crickets | thunder | ambientWind. */
  synth(kind: string, seconds: number, sampleRate: number, season: string): Float32Array;
  free(): void;
}

export interface CozyWasmModule {
  default(input?: unknown): Promise<unknown>;
  initSync(input: { module: BufferSource | WebAssembly.Module }): unknown;
  Game: new (seed: number) => CozyGame;
  call(module: string, func: string, argsJson: string): string;
  math_lerp(a: number, b: number, t: number): number;
  math_clamp(value: number, min: number, max: number): number;
  math_smoothstep(t: number): number;
  iso_grid_to_screen(gridX: number, gridY: number, tileWidth: number, tileHeight: number): Float64Array;
  iso_screen_to_grid(screenX: number, screenY: number, tileWidth: number, tileHeight: number): Float64Array;
}

export type Envelope<T> = { ok: T } | { err: string };

// Hidden from Metro/Vite: a literal `import(url)` would be rewritten by the bundler. Built lazily so merely
// importing this file (native bundles included) never evaluates `new Function`.
const nativeImport = (url: string): Promise<unknown> =>
  (new Function('u', 'return import(u)') as (u: string) => Promise<unknown>)(url);

let wasmModule: CozyWasmModule | null = null;
let initPromise: Promise<void> | null = null;
let usingFallback = false;

export function wasmSupported(): boolean {
  return typeof WebAssembly !== 'undefined';
}

export function wasmReady(): boolean {
  return wasmModule !== null;
}

/** True when the core in use is the TypeScript fallback (no WebAssembly, or forced for tests). */
export function usingNativeFallback(): boolean {
  return usingFallback;
}

/** Forget the loaded core so the next `initWasm` starts over (tests that switch between wasm and fallback). */
export function resetWasmForTests(): void {
  wasmModule = null;
  initPromise = null;
  usingFallback = false;
}

/** Initialise once; later calls share the same promise. Resolves when `createGame` may be used. */
export interface InitOptions {
  /** Directory/URL holding cozy_wasm.js + cozy_wasm_bg.wasm (default: <document base>/wasm/ in a browser, web-pkg/cozy-wasm in Node). */
  baseUrl?: string;
  /** Override the dynamic import (vitest cannot run the hidden native import). */
  importModule?: (url: string) => Promise<unknown>;
  /** Use the TypeScript fallback core even when WebAssembly exists (tests). Needs `fallbackCore` outside native bundles. */
  forceFallback?: boolean;
  /** The fallback core module (`import('../native-core')`); defaults to the native bundle's own. */
  fallbackCore?: unknown;
}

export function initWasm(options: InitOptions = {}): Promise<void> {
  if (!initPromise) {
    initPromise = load(options).catch((error) => {
      initPromise = null;
      throw error;
    });
  }
  return initPromise;
}

async function load({ baseUrl, importModule = nativeImport, forceFallback, fallbackCore }: InitOptions): Promise<void> {
  if (!wasmSupported() || forceFallback) {
    const core = (fallbackCore as CozyWasmModule | undefined) ?? loadNativeFallback();
    if (!core) throw new Error('WebAssembly is not available and this build has no native fallback core');
    wasmModule = core;
    usingFallback = true;
    return;
  }
  if (typeof document !== 'undefined') {
    const base = baseUrl ?? new URL('wasm/', document.baseURI).href;
    const mod = (await importModule(`${base}cozy_wasm.js`)) as CozyWasmModule;
    await mod.default({ module_or_path: `${base}cozy_wasm_bg.wasm` });
    wasmModule = mod;
    return;
  }
  // Node / vitest: read the package from disk (process.getBuiltinModule avoids bundler-visible imports).
  const nodeProcess = process as unknown as { getBuiltinModule(id: string): any; cwd(): string };
  const fs = nodeProcess.getBuiltinModule('node:fs');
  const path = nodeProcess.getBuiltinModule('node:path');
  const url = nodeProcess.getBuiltinModule('node:url');
  const dir = baseUrl ?? path.resolve(nodeProcess.cwd(), 'web-pkg/cozy-wasm');
  const mod = (await importModule(url.pathToFileURL(path.resolve(dir, 'cozy_wasm.js')).href)) as CozyWasmModule;
  mod.initSync({ module: fs.readFileSync(path.resolve(dir, 'cozy_wasm_bg.wasm')) });
  wasmModule = mod;
}

/** The initialised wasm-bindgen module (direct typed exports: math, iso projection). */
export function wasmExports(): CozyWasmModule {
  return requireModule();
}

function requireModule(): CozyWasmModule {
  if (!wasmModule) throw new Error('initWasm() has not completed');
  return wasmModule;
}

export function createGame(seed: number): CozyGame {
  return new (requireModule().Game)(seed >>> 0);
}

/** Unwrap the {"ok"}/{"err"} envelope; throws Error(err) on failure. */
export function unwrap<T>(json: string): T {
  const env = JSON.parse(json) as Envelope<T>;
  if ('err' in env) throw new Error(env.err);
  return env.ok;
}

/** Typed call on a game handle: callGame<number>(game, 'time', 'tick', { dt: 16 }). */
export function callGame<T = unknown>(game: CozyGame, module: string, func: string, args?: unknown): T {
  return unwrap<T>(game.call(module, func, args === undefined ? '' : JSON.stringify(args)));
}

/** Stateless call (fresh state each time) for pure helpers. */
export function callPure<T = unknown>(module: string, func: string, args?: unknown): T {
  return unwrap<T>(requireModule().call(module, func, args === undefined ? '' : JSON.stringify(args)));
}
