// Inspect an `expo export --no-bytecode` output directory and prove what a bundle contains.
//   node scripts/check-native-bundle.mjs <dir> native   (android/ios export)
//   node scripts/check-native-bundle.mjs <dir> web      (web export)
// native: the TypeScript fallback core is bundled (marker string), no wasm glue/binary is referenced, and every
//         mention of `WebAssembly` is a `typeof WebAssembly` feature test (nothing touches it at import time).
//         It then EVALUATES the bundle's fallback entry in Node with WebAssembly removed (see check-native-run).
// web:    the fallback core is NOT in the bundle (the platform-split loader keeps web slim).
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';

const [dir, mode = 'native'] = process.argv.slice(2);
if (!dir) {
  console.error('usage: check-native-bundle.mjs <export dir> [native|web]');
  process.exit(2);
}

function walk(d) {
  return readdirSync(d).flatMap((n) => {
    const p = join(d, n);
    return statSync(p).isDirectory() ? walk(p) : [p];
  });
}

// Only the JS bundles (public/ assets such as the web wasm glue are copied next to them but never shipped in an app).
const files = walk(resolve(dir)).filter((f) => f.endsWith(".js") && f.replaceAll("\\", "/").includes("/_expo/static/js/"));
if (files.length === 0) {
  console.error(`no .js bundles under ${dir}`);
  process.exit(1);
}
const text = files.map((f) => readFileSync(f, 'utf8')).join('\n');
const MARKER = '0.1.0-native-fallback';
let failed = false;
const check = (ok, message) => {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${message}`);
  if (!ok) failed = true;
};

const hasFallback = text.includes(MARKER);
if (mode === 'web') {
  check(!hasFallback, 'web bundle does not contain the TypeScript fallback core');
} else {
  check(hasFallback, 'native bundle contains the TypeScript fallback core');
  // (The web branch of the loader still names the wasm URL as a runtime string; the glue itself must not be bundled.)
  check(!/__wbindgen_|instantiateStreaming/.test(text), 'native bundle does not include the wasm-bindgen glue');
  const uses = [...text.matchAll(/.{0,24}\bWebAssembly\b.{0,16}/g)].map((m) => m[0]);
  const unguarded = uses.filter((u) => !/typeof\s+WebAssembly/.test(u) && !/WebAssembly is not availabl/.test(u)); // 2nd: the loader's error text
  console.log(`     WebAssembly mentions: ${uses.length} (feature tests: ${uses.length - unguarded.length})`);
  for (const u of unguarded) console.log(`     unguarded: ${u.replace(/\s+/g, ' ')}`);
  check(unguarded.length === 0, 'every WebAssembly mention is a typeof feature test (no import-time use)');
}
process.exit(failed ? 1 : 0);
