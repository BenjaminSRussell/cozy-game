import { expect, test, type Page } from '@playwright/test';

/**
 * End-to-end smoke test of the web build (Expo web export served from dist/, or E2E_URL).
 * Runs unchanged against the original TypeScript build and the Rust/WASM build: it only uses the
 * visible UI, the in-game HUD (aria-labels) and the game's own save (localStorage `cozy_save_*`).
 */

// Pre-existing baseline console errors (present on the original TS build, unrelated to the port).
const KNOWN_CONSOLE_ERRORS: RegExp[] = [
  /Failed to initialize systems: Error: (Invalid GLB file|Failed to download asset)/, // AssetLoader cannot load the .glb models (missing in static export; 404 under expo start)
  /Failed to load resource: the server responded with a status of 404/, // missing optional assets
];

interface SavedWorld {
  dayTime: number;
  totalDaysPlayed: number;
  player: { coins: number; position: { x: number; y: number } };
  farmPlots: Array<{ id: string; crop?: { type: string; stage: number } | null }>;
}

async function saveAndRead(page: Page): Promise<SavedWorld> {
  await page.getByText('Save Game', { exact: false }).click();
  await expect
    .poll(() => page.evaluate(() => Object.keys(localStorage).some((k) => k.startsWith('cozy_save_'))))
    .toBe(true);
  return page.evaluate(() => {
    const key = Object.keys(localStorage).filter((k) => k.startsWith('cozy_save_')).sort().pop()!;
    return JSON.parse(localStorage.getItem(key)!);
  });
}

const clockText = (page: Page) => page.getByLabel('In-game clock').innerText();
const coinChip = async (page: Page) => Number((await page.getByText(/^💰 \d+$/).first().innerText()).replace(/\D/g, ''));

test('game loads, moves, plants, grows and harvests', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
  page.on('console', (m) => {
    if (m.type() === 'error' && !KNOWN_CONSOLE_ERRORS.some((re) => re.test(m.text()))) errors.push(`console.error: ${m.text()}`);
  });
  page.on('requestfailed', (r) => errors.push(`requestfailed: ${r.url()}`));
  // Fake clock that still flows in real time; lets us jump days ahead for crop growth.
  await page.clock.install();

  // --- load & start ---
  await page.goto('/');
  await expect(page.getByText('Cozy Haven').first()).toBeVisible();
  await page.getByText('New Game').first().click();
  const clock = page.getByLabel('In-game clock');
  await expect(clock).toContainText('6:00 AM');
  await expect(clock).toContainText('3,000g');
  const canvas = page.locator('canvas');
  await expect(canvas).toBeVisible();
  const startCoins = await coinChip(page);
  expect(startCoins).toBe(3000);

  // --- move the player (WASD / arrows) ---
  const before = (await saveAndRead(page)).player.position;
  await page.keyboard.down('KeyD');
  await page.clock.runFor(1500);
  await page.keyboard.up('KeyD');
  await page.clock.runFor(300);
  const after = (await saveAndRead(page)).player.position;
  expect(Math.hypot(after.x - before.x, after.y - before.y)).toBeGreaterThan(0.1);

  // --- plant: select Plant, then click the canvas until a farm plot accepts the seed ---
  await page.getByText('Plant', { exact: true }).click();
  const box = (await canvas.boundingBox())!;
  let plotPoint: { x: number; y: number } | null = null;
  for (let y = 20; y < box.height && !plotPoint; y += 20) {
    for (let x = 20; x < box.width; x += 20) {
      await page.mouse.click(box.x + x, box.y + y);
      if (await page.getByText(/Planted/).first().isVisible()) {
        plotPoint = { x, y };
        break;
      }
    }
  }
  expect(plotPoint, 'a farm plot was found on the canvas').not.toBeNull();
  const planted = await saveAndRead(page);
  expect(planted.farmPlots.filter((p) => p.crop).length).toBe(1);

  // --- advance time: the HUD clock moves forward ---
  await page.clock.runFor(40_000);
  await expect.poll(() => clockText(page)).not.toContain('6:00 AM');

  // --- grow: jump four days ahead so the crop becomes harvestable (stage 4) ---
  await page.getByText('Water', { exact: true }).click();
  await page.mouse.click(box.x + plotPoint!.x, box.y + plotPoint!.y);
  await page.clock.fastForward(4 * 24 * 3600 * 1000);
  await page.clock.runFor(2000);
  await expect
    .poll(async () => (await saveAndRead(page)).farmPlots.some((p) => p.crop && p.crop.stage >= 4))
    .toBe(true);

  // --- harvest: coins go up ---
  await page.getByText('Harvest', { exact: true }).click();
  await page.mouse.click(box.x + plotPoint!.x, box.y + plotPoint!.y);
  await expect(page.getByText(/Harvested/).first()).toBeVisible();
  await expect.poll(() => coinChip(page)).toBeGreaterThan(startCoins);

  expect(errors, errors.join('\n')).toEqual([]);
});
