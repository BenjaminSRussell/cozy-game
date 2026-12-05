import { configDefaults, defineConfig } from 'vitest/config';

// Unit tests only. Parity generators (parity/gens) run via `npm run parity:gen` against the
// ORIGINAL TS checkout; Playwright specs (tests/e2e) via `npm run test:e2e`.
export default defineConfig({
  test: {
    setupFiles: ['src/wasm/test-setup.ts'],
    exclude: [...configDefaults.exclude, 'parity/**', 'tests/e2e/**', 'web-pkg/**', 'dist/**'],
  },
});
