# FINISH: cozy-game Rust port status

Written 2026-12-14 from origin/main 2ef998a. The Rust port is complete for everything that is game logic. RUST_PORT_NOTES.md has the evidence and the per-file reasons. PYTHON_LEFT.md's count of "about 118 files that could go to Rust" counts files that stay TypeScript on purpose. This file sorts them.

## Ported (Rust: `crates/cozy-core`, served to the app by `crates/cozy-wasm`)
The store, economy, persistence, crafting, crops, buildings, tile map, lighting, time, wind and audio synthesis, every rendering system's logic, engine particles, screen and UI logic, and dialogue. Proof (RUST_PORT_NOTES.md, "finish" and "native"):
- 27 parity generators against the original TS;
- `cargo test --workspace` (269 passed);
- vitest, the Playwright smoke, and the native-fallback parity tests.

## Stays TypeScript, by design (not porting candidates)
| What | Files | Why |
|---|---|---|
| Native fallback core | `src/native-core/**` (34 files) | Hermes has no WebAssembly. The owner required native to keep working, so the original TS is the fallback behind the same interface. Its parity with the Rust is tested (`src/native-core/parity.test.ts`, `npm run parity:fallback`) |
| Parity generators | `parity/gens/*.test.ts` (27) | They must run the ORIGINAL TS to produce the goldens the Rust is checked against |
| Platform shell | components (JSX), canvas renderers, Web Audio playback, image loaders, zustand bindings, the wasm bridge, App.tsx and index.ts | React Native, DOM, canvas and Web Audio. The logic inside them already calls into wasm |
| Build and test tooling | `scripts/*.mjs`, `scripts/native/smoke-entry.ts` | npm, Expo, Metro, git-worktree and Playwright plumbing. A Rust rewrite adds no value and would couple to CI (#209 is open on the parity CI) |

## Open items
| # | Item | State |
|---|------|-------|
| 1 | GitHub CI | Billing-blocked. Local proof only |
| 2 | #209: generate the store golden in CI, fail rather than skip | Held for the owner (it edits CI) |
| 3 | Native build on a real device or Android SDK (`./gradlew assembleDebug`) | CI-only. No Android SDK on the PC |
| 4 | **Unused modules: delete?** Nothing in the app imports them (checked with `git grep` across src, App.tsx, index.ts and scripts): `src/tools/AssetFinder.ts` (1073 lines), `src/tools/FreeAssetDownloader.ts` (664), `src/systems/AIAssetGenerator.ts` (454), `src/rendering/PerformanceMonitor.ts` (466, only mentioned in a README), `src/utils/CozyAssetGenerator.ts` (680), and `src/systems/VisualAssetManager.ts` (636; only CozyAssetGenerator imports it). About 3,970 lines | Owner decision. Not ported, because porting dead code adds nothing |
| 5 | Root-level prototype pages (`advanced-farm.html`, `better-game.html`, `expanded-game.html`, `marketplace-test.html`, `simple-game.html`, `svg-farm.html`, `test-game.html`, `tile-game.html`, `visual-farm.html`) and `generate-*-phases.js` | Owner decision: keep as history or delete |
