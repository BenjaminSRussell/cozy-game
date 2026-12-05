import { it } from 'vitest';
import { mulberry32, writeGolden } from '../helper';

// Pins the RNG algorithm itself: Rust Rng(seed) must reproduce these streams bit-for-bit.
it('rng golden', () => {
  const cases = [0, 1, 42, 123456789, 4294967295].map((seed) => {
    const r = mulberry32(seed);
    return { input: { seed, n: 16 }, output: Array.from({ length: 16 }, () => r()) };
  });
  writeGolden('rng', cases);
});
