/**
 * Seeded mulberry32, bit-identical to crates/cozy-core/src/rng.rs (and parity/helper.ts).
 * Every `Math.random()` of the legacy logic is routed to one of these while a dispatcher call runs.
 */
export class Rng {
  private a: number;

  constructor(seed: number) {
    this.a = seed >>> 0;
  }

  /** Next value in [0, 1). */
  next(): number {
    this.a = (this.a + 0x6d2b79f5) | 0;
    let t = Math.imul(this.a ^ (this.a >>> 15), 1 | this.a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  }
}

/** Run `fn` with `Math.random` bound to `rng` and `Date.now` to `now()`; both always restored. */
export function withClock<T>(rng: Rng | null, now: (() => number) | null, fn: () => T): T {
  const realRandom = Math.random;
  const realNow = Date.now;
  if (rng) Math.random = () => rng.next();
  if (now) Date.now = now;
  try {
    return fn();
  } finally {
    Math.random = realRandom;
    Date.now = realNow;
  }
}
