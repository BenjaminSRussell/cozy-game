// Native runtime proof without a device: Metro-bundle scripts/native/smoke-entry.ts for platform=android
// (platform-split modules resolve to *.native.ts, so the TypeScript fallback core is included), then run the
// bundle in Node with `WebAssembly` deleted. Hermes itself is not available off-device; this proves the
// bundled, Babel-transformed fallback core boots and drives the store without any WebAssembly.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
const out = mkdtempSync(join(tmpdir(), 'cozy-native-smoke-'));
const bundle = join(out, 'smoke.bundle.js');
try {
  execFileSync(
    process.execPath,
    [
      resolve(root, 'node_modules/expo/bin/cli'),
      'export:embed',
      '--platform', 'android',
      '--entry-file', 'scripts/native/smoke-entry.ts',
      '--bundle-output', bundle,
      '--dev', 'false',
      '--minify', 'false',
      '--reset-cache',
      '--assets-dest', join(out, 'assets'),
    ],
    { cwd: root, stdio: 'inherit' },
  );
  const stdout = execFileSync(process.execPath, ['--eval', `delete globalThis.WebAssembly; require(${JSON.stringify(bundle)});`], {
    cwd: out,
    encoding: 'utf8',
  });
  console.log(stdout.trim());
  const result = JSON.parse(stdout.trim().split('\n').pop());
  if (!result.fallback || result.player !== 'Hermes' || result.crop !== 'wheat') throw new Error(`unexpected result ${stdout}`);
  console.log('native smoke ok: fallback core ran with WebAssembly removed');
} finally {
  rmSync(out, { recursive: true, force: true });
}
