// Build crates/cozy-wasm with wasm-pack (--target web) into web-pkg/cozy-wasm, then copy the
// glue + .wasm into public/wasm/ so Expo web (Metro) serves them as plain static assets at /wasm/.
import { execSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
const profile = process.argv.includes('--dev') ? '--dev' : '--release';
execSync(`wasm-pack build crates/cozy-wasm --target web ${profile} --out-dir ../../web-pkg/cozy-wasm --out-name cozy_wasm`, { cwd: root, stdio: 'inherit' });
const out = resolve(root, 'public/wasm');
mkdirSync(out, { recursive: true });
for (const f of ['cozy_wasm.js', 'cozy_wasm_bg.wasm', 'cozy_wasm.d.ts']) copyFileSync(resolve(root, 'web-pkg/cozy-wasm', f), resolve(out, f));
console.log(`copied wasm package to ${out}`);
