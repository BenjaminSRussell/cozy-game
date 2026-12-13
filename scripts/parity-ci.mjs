// CI parity step: goldens are gitignored build artifacts. Check out the ORIGINAL TS (merge-base with
// origin/main, or PARITY_BASE_REF), run the generators against it (the `parity:gen` vitest config with PARITY_BASE),
// and leave parity/golden/*.json for `cargo test --workspace` (crates/cozy-core/tests/parity_*.rs).
// There is no committed golden to diff against.
import { execSync } from 'node:child_process';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
const base = execSync('node scripts/parity-base.mjs', { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] }).trim();
process.env.PARITY_BASE = base; // set in place (a spread copy of env breaks PATH casing on Windows)
execSync('npx vitest run -c parity/vitest.config.mts', { cwd: root, stdio: 'inherit' });
console.log(`parity goldens generated from ${base}`);
