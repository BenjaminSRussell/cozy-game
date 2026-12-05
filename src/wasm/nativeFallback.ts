import type { CozyWasmModule } from './loader';

/**
 * Web / default resolution: no fallback core is bundled (the WASM core is used). Native bundles resolve
 * `./nativeFallback.native.ts` instead, which pulls in src/native-core.
 */
export function loadNativeFallback(): CozyWasmModule | null {
  return null;
}
