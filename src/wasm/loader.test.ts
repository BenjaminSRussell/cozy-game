import { existsSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { callGame, callPure, createGame, initWasm } from './loader';

// Needs `npm run wasm:build` first; skipped (not failed) when the package is absent.
describe.skipIf(!existsSync('web-pkg/cozy-wasm/cozy_wasm_bg.wasm'))('wasm loader (node)', () => {
  it('initialises and round-trips a call', async () => {
    await initWasm({ importModule: (u) => import(/* @vite-ignore */ u) });
    const g = createGame(7);
    expect(callGame(g, 'sys', 'echo', { a: [1, 2] })).toEqual({ a: [1, 2] });
    expect(callGame<number>(g, 'sys', 'seed')).toBe(7);
    expect(callPure('sys', 'echo', 5)).toBe(5);
    expect(() => callGame(g, 'nope', 'x')).toThrow(/unknown module/);
    g.free();
  });
});
