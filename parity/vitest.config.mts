import { defineConfig } from 'vitest/config';
import { PARITY_BASE } from './helper.ts';

// Run with: PARITY_BASE=<dir of original TS checkout> vitest run -c parity/vitest.config.ts
export default defineConfig({
  root: import.meta.dirname,
  resolve: { alias: { '@base': PARITY_BASE } },
  server: { fs: { strict: false } },
  test: { include: ['gens/**/*.test.ts'], environment: 'node', fileParallelism: false },
});
