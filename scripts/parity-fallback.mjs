// Native-fallback parity: re-run the parity generators against the TS FALLBACK logic (src/native-core/legacy,
// the original game logic recovered from the merge-base) and require byte-identical goldens versus the ones
// generated from the real merge-base checkout (`npm run parity:ci`, or any dir given as PARITY_GOLDEN).
// Generators whose original module is not part of the fallback (pure rendering classes the app never reaches
// through the dispatcher) are skipped and listed.
import { execSync } from 'node:child_process';
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
const legacy = resolve(root, 'src/native-core/legacy');
const reference = resolve(root, process.env.PARITY_GOLDEN ?? 'parity/golden');
if (!existsSync(reference)) {
  console.error(`no reference goldens at ${reference}: run \`npm run parity:ci\` first`);
  process.exit(1);
}

const gens = readdirSync(join(root, 'parity/gens')).filter((f) => f.endsWith('.test.ts'));
const runnable = [];
const skipped = [];
for (const gen of gens) {
  const text = readFileSync(join(root, 'parity/gens', gen), 'utf8');
  const imports = [...text.matchAll(/@base\/(src\/[A-Za-z0-9_/.-]+)/g)].map((m) => m[1]);
  const present = imports.every((p) => ['.ts', '.tsx'].some((ext) => existsSync(join(legacy, p + ext))));
  (present ? runnable : skipped).push(gen);
}

const out = mkdtempSync(join(tmpdir(), 'cozy-fallback-golden-'));
process.env.PARITY_BASE = legacy;
process.env.PARITY_OUT = out;
try {
  execSync(`npx vitest run -c parity/vitest.config.mts ${runnable.join(' ')}`, { cwd: root, stdio: 'inherit' });
  const bad = [];
  for (const gen of runnable) {
    const name = readFileSync(join(root, 'parity/gens', gen), 'utf8').match(/writeGolden\(\s*'([a-z_]+)'/)?.[1];
    if (!name) continue;
    const a = join(out, `${name}.json`);
    const b = join(reference, `${name}.json`);
    if (!existsSync(a) || !existsSync(b) || readFileSync(a, 'utf8') !== readFileSync(b, 'utf8')) bad.push(name);
  }
  if (bad.length) {
    console.error(`fallback goldens differ from the merge-base goldens: ${bad.join(', ')}`);
    process.exit(1);
  }
  console.log(`fallback matches the merge-base goldens for ${runnable.length} generators; skipped (rendering-only): ${skipped.join(', ')}`);
} finally {
  rmSync(out, { recursive: true, force: true });
}
