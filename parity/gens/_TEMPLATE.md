Each module agent adds parity/gens/<module>.test.ts:

    import { it } from 'vitest';
    import { withSeed, writeGolden } from '../helper';
    import { TimeSystem } from '@base/src/systems/TimeSystem';   // ORIGINAL TS via PARITY_BASE

    it('time golden', () => {
      const cases = [...].map(input => ({ input, output: withSeed(input.seed, () => run(input)) }));
      writeGolden('time', cases);
    });

Run: npm run parity:gen   (PARITY_BASE defaults to this checkout; CI uses a base-commit worktree).
