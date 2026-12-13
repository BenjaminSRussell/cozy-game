/** Thin wrappers over the Rust math exports (crates/cozy-core/src/math.rs). Direct wasm calls, no JSON. */
import { wasmExports } from './loader';

export function lerp(a: number, b: number, t: number): number {
  return wasmExports().math_lerp(a, b, t);
}

export function clamp(value: number, min: number, max: number): number {
  return wasmExports().math_clamp(value, min, max);
}

export function smoothstep(t: number): number {
  return wasmExports().math_smoothstep(t);
}
