import * as core from '../native-core';
import type { CozyWasmModule } from './loader';

/** Native (Hermes) resolution of `./nativeFallback`: the TypeScript core behind the same interface as the WASM one. */
export function loadNativeFallback(): CozyWasmModule | null {
  return core as unknown as CozyWasmModule;
}
