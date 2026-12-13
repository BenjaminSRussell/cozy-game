import { expect, test } from '@playwright/test';

// The wasm package is served as a static asset (public/wasm -> /wasm/) with the right MIME type and loads in the browser.
test('cozy-wasm static asset loads and dispatches', async ({ page, request }) => {
  const res = await request.get('/wasm/cozy_wasm_bg.wasm');
  expect(res.status()).toBe(200);
  expect(res.headers()['content-type']).toContain('application/wasm');
  await page.goto('/');
  const out = await page.evaluate(async () => {
    const m = await import(/* @vite-ignore */ new URL('wasm/cozy_wasm.js', document.baseURI).href);
    await m.default({ module_or_path: new URL('wasm/cozy_wasm_bg.wasm', document.baseURI).href });
    const g = new m.Game(3);
    return { echo: JSON.parse(g.call('sys', 'echo', '{"a":1}')), bad: JSON.parse(g.call('x', 'y', '')) };
  });
  expect(out.echo).toEqual({ ok: { a: 1 } });
  expect(out.bad.err).toMatch(/unknown module/);
});
