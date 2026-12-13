/**
 * Vitest setup: boot the Rust core (web-pkg/cozy-wasm, built by `npm run wasm:build`) before each test
 * file so the store/persistence/economy wrappers work in Node. Without the build, tests that touch the
 * core fail with "bootWasm() has not completed".
 */
import { bootWasm } from './index';

// Node's experimental localStorage has no methods unless --localstorage-file is set; the game store and
// PersistenceManager persist through it, so install a memory-backed one before anything loads.
if (typeof (globalThis as { localStorage?: { getItem?: unknown } }).localStorage?.getItem !== 'function') {
  const memory = new Map<string, string>();
  Object.defineProperty(globalThis, 'localStorage', {
    value: {
      getItem: (k: string) => memory.get(k) ?? null,
      setItem: (k: string, v: string) => void memory.set(k, String(v)),
      removeItem: (k: string) => void memory.delete(k),
      clear: () => memory.clear(),
      key: (i: number) => Array.from(memory.keys())[i] ?? null,
      get length() {
        return memory.size;
      },
    },
    configurable: true,
  });
}

try {
  await bootWasm(1, { importModule: (url) => import(/* @vite-ignore */ url) });
} catch (error) {
  console.warn(`[wasm test setup] Rust core unavailable (run \`npm run wasm:build\`): ${String(error)}`);
}
try {
  // Test files that mock the store module have no initGameStore; that is fine.
  const store = (await import('../store/gameStore')) as { initGameStore?: () => void };
  store.initGameStore?.();
} catch {
  /* store unavailable (mocked or core not built) */
}
