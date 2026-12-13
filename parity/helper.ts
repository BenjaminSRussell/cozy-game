/**
 * Parity harness helpers. The ORIGINAL TypeScript (checked out at PARITY_BASE, import it via the
 * `@base/...` alias) is driven with Math.random replaced by a seeded mulberry32 stream, and the
 * resulting {input, output} cases are written to parity/golden/<module>.json. Rust tests load the
 * same file and must reproduce every `output` from every `input` (same RNG call order!).
 */
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));

/** Directory of the original TS checkout. Defaults to this repo (so gens run against current TS). */
export const PARITY_BASE = resolve(process.env.PARITY_BASE ?? resolve(here, '..'));
/** Where goldens are written (CI may redirect with PARITY_OUT). */
export const GOLDEN_DIR = resolve(process.env.PARITY_OUT ?? resolve(here, 'golden'));

/** mulberry32: identical algorithm must be used by the Rust `Rng`. Returns a [0,1) generator. */
export function mulberry32(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Replace Math.random (and optionally Date.now) for the duration of fn; always restored. */
export function withSeed<T>(seed: number, fn: () => T, opts: { now?: number } = {}): T {
  const realRandom = Math.random;
  const realNow = Date.now;
  Math.random = mulberry32(seed);
  if (opts.now !== undefined) Date.now = () => opts.now as number;
  try {
    return fn();
  } finally {
    Math.random = realRandom;
    Date.now = realNow;
  }
}

/** JSON-roundtrip so the golden holds exactly what Rust's serde sees (drops undefined, NaN -> null). */
export function plain<T>(v: T): T {
  return JSON.parse(JSON.stringify(v ?? null));
}

export interface GoldenCase {
  input: unknown;
  output: unknown;
}

/** Write parity/golden/<name>.json = [{input, output}, ...] (pretty, stable, trailing newline). */
export function writeGolden(name: string, cases: GoldenCase[]): string {
  mkdirSync(GOLDEN_DIR, { recursive: true });
  const file = resolve(GOLDEN_DIR, `${name}.json`);
  writeFileSync(file, JSON.stringify(cases.map((c) => ({ input: plain(c.input), output: plain(c.output) })), null, 1) + '\n');
  return file;
}
