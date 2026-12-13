import { defineConfig, devices } from '@playwright/test';

const port = Number(process.env.E2E_PORT ?? 4391);
// E2E_URL points at an already-running server (e.g. `expo start --web`); otherwise the static export in dist/ is served.
const external = process.env.E2E_URL;

export default defineConfig({
  testDir: 'tests/e2e',
  timeout: 90_000,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['github'], ['html', { open: 'never' }]] : 'list',
  use: { baseURL: external ?? `http://localhost:${port}`, trace: 'retain-on-failure', viewport: { width: 1280, height: 900 } },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: { width: 1280, height: 900 } } }],
  webServer: external ? undefined : { command: `node scripts/serve-dist.mjs dist ${port}`, url: `http://localhost:${port}`, reuseExistingServer: !process.env.CI, timeout: 30_000 },
});
