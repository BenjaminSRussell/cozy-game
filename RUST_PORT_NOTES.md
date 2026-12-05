
## infra (agent: infra) - WASM crate, parity harness, web shell, e2e, CI

### Commands (all run on Windows 11 / Node 22 / cargo 1.100 / wasm-pack 0.13.1)
- `CARGO_TARGET_DIR=C:/Users/Ben/Github/_wt/_target_cozy_infra cargo clippy -p cozy-wasm --all-targets -- -D warnings && cargo test -p cozy-wasm`
- `npm run wasm:build` (= `node scripts/wasm-build.mjs`): `wasm-pack build crates/cozy-wasm --target web --release --out-dir ../../web-pkg/cozy-wasm --out-name cozy_wasm`, then copies glue + `.wasm` into `public/wasm/` (gitignored). Release wasm ~87 KB at stub stage.
- `npm run parity:gen`: vitest with `parity/vitest.config.mts`, runs `parity/gens/*.test.ts`; `PARITY_BASE` (dir of ORIGINAL TS checkout) defaults to this checkout; gens import original TS via `@base/src/...` and write `parity/golden/<name>.json` (override dir with `PARITY_OUT`).
- `npm run parity:ci`: `scripts/parity-base.mjs` makes a detached `git worktree` of `merge-base(HEAD, origin/main)` at `parity/.base` (node_modules junction), regenerates all goldens from it, then `git diff --exit-code parity/golden` + fails on untracked goldens. Verified locally: "parity goldens match regeneration from base".
- `npm test` (vitest, default config `vitest.config.mts` excludes `parity/**`, `tests/e2e/**`): 53 files / 280 tests passed at commit time.
- `npm run build:web` (= `expo export --platform web`) -> `dist/`; `node scripts/serve-dist.mjs dist 4391` static server (SPA fallback, `application/wasm` MIME); `npm run test:e2e` = Playwright (config starts that server; `E2E_URL=<url>` targets any running server, e.g. `expo start --web --port 8099`).

### Web / shell design
- Runtime target is web only. Hermes/native RN has no WebAssembly: `wasmSupported()` is false there and `WasmGate` shows a message. (Decision for lead: native needs either a JS fallback of the old TS or an explicit "web only" scope.)
- Expo (SDK 54, Metro, react-native-web) serves `public/` verbatim on `expo start --web` and copies it into `dist/` on export, so `public/wasm/{cozy_wasm.js,cozy_wasm_bg.wasm}` are plain static assets at `<base>/wasm/`. Metro cannot parse the glue's `import.meta`, so `src/wasm/loader.ts` loads it with a bundler-hidden native `import()` and instantiates via `init({module_or_path: url})`. Verified end-to-end: temporarily wired `index.ts` to `bootWasm()` and `call('sys','echo')`, exported, ran in Chromium -> `{hi:1}` came back (index.ts reverted). Node/vitest path: `initWasm({importModule: u => import(u)})` reads `web-pkg/cozy-wasm` (test in `src/wasm/loader.test.ts`, skipped if not built).
- New files (not wired into App; lead decides): `src/wasm/loader.ts` (init, `createGame`, `callGame`, `callPure`, envelope unwrap), `src/wasm/index.ts` (shared game: `bootWasm(seed)`, `resetGame`, `call<T>(module, fn, args)`), `src/wasm/WasmGate.tsx` (wrap `<App/>`; children render only after init => store wrappers can call Rust synchronously). Wrapper pattern for zustand: keep `create<GameStore>()` API; each action becomes `set({ world: call('store','dispatch',{type:'plantCrop',...}) ... })` reading back `call('store','world')`; engine timing (rAF, Date.now) stays in TS and feeds `store.set_now`.
- cozy-wasm API: `new Game(seed)`, `game.call(module, fn, argsJson) -> '{"ok":..}' | '{"err":".."}'`, free fn `call(...)` for stateless. Modules wired so far: `sys` (version/echo/seed/calls) and `store` (`dispatch` Action JSON, `query` Query JSON, `snapshot`, `world`, `patch_world`, `patch_player`, `take_log`, `set_now`, `reseed`). Add further modules as one `match` arm each in `dispatch()` (crates/cozy-wasm/src/lib.rs).

### Pre-existing baseline problems found (original TS, unrelated to port)
1. Web bundle crashed on load: zustand 5.0.9's ESM `middleware.mjs` (devtools) contains `import.meta.env`, Metro emits a classic script => "Cannot use 'import.meta' outside a module", blank page. Fixed by `metro.config.js` pinning `zustand` imports to the CJS builds (babel-preset-expo `unstable_transformImportMeta` did not take effect for node_modules).
2. Console error on every load: `Failed to initialize systems: Error: Invalid GLB file` (static export, `.glb` models absent) / `Failed to download asset ...: Not Found` (expo start; metro assetExts lacks glb). Allow-listed in the smoke test. Terrain renders as magenta placeholder.
3. Another service was already listening on port 4173 on this PC (served a "DIAGNOSTIC PANEL" page), so our default e2e/static port is 4391.

### Playwright smoke baseline (tests/e2e/smoke.spec.ts, Chromium)
Against the ORIGINAL TS build: `npx playwright test` -> 2 passed (smoke ~47 s, wasm-asset 0.6 s), both on static `dist/` (4391) and on `expo start --web --port 8099` (smoke only, 1.2 m). Flow: New Game -> HUD 6:00 AM / 3,000g -> hold D moves player (position read from the game's own Save Game -> localStorage `cozy_save_*`) -> Plant + canvas scan finds a plot ("Planted") -> `page.clock` runFor 40 s moves HUD clock off 6:00 AM -> Water, fastForward 4 days (crop growth uses wall-clock `Date.now()`), save shows crop stage >= 4 -> Harvest -> coin chip > 3000. Zero page errors / console errors apart from the allow-list above.
Local run: static `http://localhost:4391/` (HTTP 200, wasm 200 `application/wasm`); dev server `npm run start:web` equivalent (`npx expo start --web --port 8099`) bundled OK (505 modules) and passed the smoke.

### CI (.github/workflows/ci.yml)
Jobs: `rust` (ubuntu+macos: fmt --check, clippy -D warnings, test --workspace, wasm-pack build), `web` (ubuntu+macos: npm ci, tsc [non-blocking: parity gens from other agents currently have TS errors], vitest, parity:ci, wasm:build, expo export, playwright, report artifact), `audit` (cargo audit + npm audit --omit=dev, both non-blocking). NOT VERIFIED on GitHub (no push); `Cargo.lock` is still untracked in the repo - lead should commit it. macOS legs unverified (no Mac).
- infra update: cozy-wasm `store` module wired (dispatch/query/snapshot/world/patch/take_log/set_now/reseed); `cargo test -p cozy-wasm` 1 passed, `cargo fmt --check` ok, wasm-pack release build ok, `src/wasm` vitest ok. `cargo clippy -p cozy-wasm --all-targets -D warnings` currently FAILS only because cozy-core has 9 clippy errors (e.g. needless_range_loop-style at core_systems_manager ~line 676) - owned by the module agents; CI clippy step will be red until fixed.

## rewire (agent: rewire) - app now runs on the Rust core

### Commands (CARGO_TARGET_DIR=C:/Users/Ben/Github/_wt/_target_cozy_r; Windows 11 / Node 22)
- `npm run wasm:build` (must run before `npm test` and `build:web`: vitest boots web-pkg/cozy-wasm via `src/wasm/test-setup.ts`).
- `npm run check-types` -> clean. (tsconfig now excludes `parity/gens`: they type-check only against the BASE checkout via `@base/*`, whose TS is deleted here; the building_engine gen's `.map` typing was fixed.)
- `npm test` -> 33 files / 190 tests passed. `npm run build:web` -> Exported: dist. `npx playwright test` -> 2 passed (smoke 40 s) against the rewired `dist/` (bundle contains the wasm dispatcher calls; the game loads, moves, plants, grows, harvests).
- `npm run parity:ci` (base TS -> goldens, 23 gens passed) then `cargo test --workspace` -> all green (219 core unit tests + 22 parity tests + wasm 3).
- `cargo test -p cozy-wasm` 3 passed. NOTE `cargo clippy -p cozy-wasm` was red at one point only because of in-flight cozy-core lints from another agent (neg_multiply), not wasm code.

### What changed
- `src/store/gameStore.ts`: ~3400 lines -> thin zustand wrapper. State lives in the WASM `Game`; every action is `store.batch [setNow(Date.now()), action]` then the zustand state is replaced from `store.snapshot` (new `world` object per action, as in the original, because the renderer dirty flag keys off identity). Same hook/selector API and action names; getters are `store.query`. `createTool`/`CRAFTING_RECIPES` come from Rust (`store.createTool`, `store.recipes`; the array is filled in place by `initGameStore()`). `useGameStore.setState({world|settings|nextVehicleId})` is intercepted and pushed into the core (`setWorld` etc.), so App's load-slot path and tests work. New `batchActions(fn)`: the game loop runs all fixed steps of a frame in Rust and refreshes React state once.
- Persist: same key `cozy-haven-storage`, `skipHydration` + explicit `initGameStore()` (after WASM init), `merge` pushes the stored world/settings into the core. `unlocks` Set <-> array via `src/wasm/wire.ts` (legacy `{}` saves load as empty).
- Gate: `index.ts` root = `<WasmGate onReady={initGameStore}><App/></WasmGate>`. `WasmGate` got an `onReady` prop.
- cozy-wasm: new dispatcher modules `economy` (singleton EconomySystem on the shared rng), `persist` (PersistenceManager over a `RecordingStore`: host sends `load_store` mirror of `cozy_*` localStorage keys, runs op, replays `take_writes`), `crafting` (stateless inputs helpers), plus `store.batch/recipes/createTool`.
- `src/systems/PersistenceManager.ts`, `EconomySystem.ts`, `src/store/craftingInputs.ts`: thin wrappers (localStorage + `fetch` stay in TS). Cloud sync state machine is Rust; the POST/GET is TS.
- Deleted (nothing imports them): engine/BuildingSystem, engine/CropSystem, systems/{CoreSystemsManager,EconomyManager,InventoryManager,ResourceManager,RoadSystem} and every src/store/*.test.ts, PersistenceManager/EconomyManager/EconomySystem/ResourceManager/RoadSystem/CropSystem tests. New TS tests: src/store/gameStore.test.ts, src/systems/PersistenceManager.test.ts (shell/bridge only). Edited MarketplaceScreen.test (economy now seeded in Rust, no Math.random mock) and GameEngine.test (a world with no player position can no longer exist).
- CI (`.github/workflows/ci.yml`): new `parity` job (fetch-depth 0, `npm run parity:ci` = merge-base TS worktree -> `PARITY_BASE` -> goldens; repo var `PARITY_BASE_REF` can pin a commit once main loses the TS) uploads `parity-golden`; `rust` job `needs: parity`, downloads it into parity/golden, then fmt/clippy/`cargo test --workspace`. `web` job: check-types now blocking, `wasm:build` before `npm test`. No committed-golden diff anymore. NOT VERIFIED on GitHub.
- BUG FIXED in scripts/parity-base.mjs: `git worktree remove --force parity/.base` followed the node_modules junction on Windows and emptied the real node_modules (recovered with `npm ci`). The junction is now unlinked first.

### Still TS / behaves differently (for lead)
- Left untouched because src/rendering (sys2) or tests there import them: engine/{TileMap,LightingSystem}, systems/{WindSystem,SeasonalAudioSystem,TimeSystem}, utils/math.ts (+ their tests). engine/GameEngine.ts keeps the rAF loop/rendering glue (its fixed-step math was not moved to the Rust `game_engine` core); components/{craftingRecipeFilter,shippingSummary,notificationTimer} still TS.
- Native Hermes has no WebAssembly: app is web-only now.
- Math.random in game logic is the seeded mulberry32 (seed = Date.now() at boot) rather than Math.random; new-game ids/loot differ from run to run as before but are not Math.random-driven.
- Worlds missing required fields (old/corrupt saves, a null player position) are rejected by the typed core instead of being tolerated.
- Persistence calls copy all `cozy_*` entries into the core per call (fine for 3 slots; large saves cost more than before).

## sys2 (agent: sys2) - rendering-system logic ports, missing goldens, wasm wiring

### Ported (crates/cozy-core/src) and what stays in TS (drawing/DOM/WebGL only)
All stateful modules expose `call(func, args, rng)` (func = TS method name; args = JSON object keyed by TS parameter names, except render_mining / render_particle / engine_particle which take a JSON array of positional args) and are reachable through cozy-wasm `call(module, func, args)` after `<module>.init` (`crates/cozy-wasm/src/render_systems.rs`; modules `renderCrop`, `renderBuilding`, `renderMining`, `renderTerrain`, `renderLayer`, `renderDecoration`, `renderParticle`, `engineParticle`). `Date.now` -> explicit `nowMs`; `Math.random` -> the shared seeded rng.
- `src/rendering/CropSystem.ts` -> `render_crop.rs`. Nothing remains in TS: the class is pure logic. Tests from `CropSystem.test.ts` ported as Rust tests.
- `src/rendering/BuildingSystem.ts` -> `render_building.rs`. Nothing remains in TS (pure logic).
- `src/rendering/MiningSystem.ts` -> `render_mining.rs`. Nothing remains in TS (pure logic; colour helpers included).
- `src/rendering/TerrainSystem.ts` -> `render_terrain.rs`. Nothing remains in TS (pure logic).
- `src/rendering/DecorationSystem.ts` -> `render_decoration.rs`. Nothing remains in TS (pure logic).
- `src/rendering/LayerSystem.ts` -> `render_layer.rs` (Layer/LayerSystem state, culling, stats, render plan). Stays in TS (canvas only): `LayerSystem.render`, `renderLayer`, `applyLayerEffects`, `applyBuiltinEffect`, `renderBatched`, `renderIndividual`, `renderTextureBatch`, `renderObject`, and the `LayerEffect.apply` / `updateCallback` closures. `LayerSystem.test.ts` ported.
- `src/rendering/ParticleSystem.ts` (WebGL) -> `render_particle.rs` (config tables, `update` buffer math, spawn RNG order; buffers are `Vec<f32>`). Stays in TS: constructor GL setup, `initShaders`, `compileShader`, `initBuffers`, `render`, and the `bufferSubData` upload.
- `src/engine/ParticleSystem.ts` -> `engine_particle.rs` (spawn/update/seasonal spawning). Stays in TS: the constructor's `getContext`, `render`, `drawStar`.
- Earlier modules already in core cover `src/engine/{CropSystem,BuildingSystem}.ts` (`crop_system.rs`, `building_system.rs`); the two `src/rendering/` variants are different classes and are separate modules.

### Parity goldens added (parity/gens, run against PARITY_BASE; parity/golden is gitignored)
`render_crop`, `render_building`, `terrain`, `layer`, `decoration`, `mining`, `render_particle`, `engine_particle`, plus the previously missing `game_engine` (real GameEngine loop with stubbed rAF/performance.now/Date.now, no world), `persistence_manager` (real class on a Map-backed localStorage; every op compares result and the full store dump), `road_system`, `seasonal_audio_system` (pure helpers + real class driven through a fake AudioContext; every generated buffer compared). Run gens with `PARITY_BASE=<abs dir of original TS>` (e.g. `parity/.base`): the working tree no longer has `src/systems/RoadSystem.ts`, `PersistenceManager.test.ts`, etc.
Bugs found and fixed by these goldens: `LocalSaveSlot.gold/playTimeMinutes` serialised as `150.0` (JS `150`); `get_crop_sprite_for_stage(NaN)` returned `_seed` (TS returns the bare crop type); added Rust `render_rain/render_wind/render_crickets` for the previously TS-only noise beds. Known representation difference kept: default player `unlocks` is `new Set()` in TS (JSON `{}`) and `[]` in Rust (test normalises).
Notes for the lead: commit 7086427 (sub-agent, terrain/layer/decoration) accidentally swept in another agent's staged deletions of TS files (`src/engine/{BuildingSystem,CropSystem}.ts`, `src/store/*.test.ts`, `src/systems/{CoreSystemsManager,EconomyManager,InventoryManager,ResourceManager,RoadSystem}*.ts`, ...). I did not revert them; restore from `git show 7086427^:<path>` if they were not meant to go yet. `cargo fmt --all` also touched files outside my paths (formatting only).

## finish (agent: finish) - last duplicated TS logic moved behind wasm

### Verification (CARGO_TARGET_DIR=C:/Users/Ben/Github/_wt/_target_cozy_f; Windows 11 / Node 22)
- `cargo fmt --all --check` ok; `cargo clippy --workspace --all-targets -- -D warnings` clean.
- `PARITY_BASE=parity/.base npm run parity:gen` -> 27 files / 27 tests passed; then `cargo test --workspace` -> 269 passed, 0 failed.
- `npm run wasm:build` ok (wasm-opt can crawl when other node jobs hog the CPU; rerun if it stalls).
- `npm run check-types` clean; `npm test` (vitest) 19 files / 79 tests passed; `npm run build:web` -> Exported: dist.
- `npx playwright test` -> 2 passed (smoke 47.9 s, same as the 47 s baseline; game loads, moves, plants, grows, harvests, no new console errors).
- NOT VERIFIED: GitHub CI; native Hermes (web only); audio output by ear (buffers are synthesized by Rust, played by Web Audio).

### What moved
- cozy-wasm: `engine_systems.rs` (modules `engine`, `wind`, `ui`; direct exports `math_lerp/clamp/smoothstep`, `iso_grid_to_screen/screen_to_grid`, `Game.wind_at/wind_update/synth`) and `screen_systems.rs` (module `screen`, by the sub-agent: movement physics/collision, stamina/clock/hotbar views, footstep surface, dialogue script). Hot paths (math, projection, wind sample, audio buffers) are direct typed calls, per-frame JSON is limited to one small beginFrame/fixedUpdates/endFrame set, a slim lights list and the ambient tint.
- New Rust: `wind_system::render_ambient_wind`, `screen_logic`, `dialogue_script`.
- TS wrappers: `src/wasm/{math,iso,ui,screen}.ts`. GameEngine.ts, WindSystem.ts, SeasonalAudioSystem.ts, IsometricRenderer.ts, IsometricGameScreen.tsx, CraftingMenu/ShippingSummaryModal now call them.
- Deleted TS logic and tests: engine/{TileMap,LightingSystem,ParticleSystem,TileRenderer}, systems/TimeSystem, utils/math, rendering/{Crop,Building,Mining,Terrain,Decoration,Camera,Layer,Particle}System, shippingSummary, craftingRecipeFilter, and the unreferenced dead stack that depended on them (GameRenderer, RenderPipeline, rendering/index, Renderer3D, ShellManager, SpriteRenderer, GameScreen, TileGameScreen, DemoAssetDisplay, MarketplaceScreen, src/game/GameLauncher.ts). Tests covering only that logic were removed; GameEngine.test keeps the rAF/listener/player shell tests.
- Left as TS on purpose: GameEngine render queueing still uses Math.random for cosmetic sprite jitter (drawing only, headless canvas in the app); `GameLauncher.js` (plain JS, unreferenced, not part of the TS count); notificationTimer (setTimeout plumbing); joystick/key mapping.

### Remaining .ts/.tsx under src and why they stay TS
- assets/DemoAssets.ts, assets/GeneratedCrops.ts: static sprite/asset data tables.
- components/CozyIconButton.tsx, CraftingMenu.tsx, DialogueBox.tsx, DrawingScreen.tsx, IsometricGameScreen.tsx, LoadingScreen.tsx, ShippingSummaryModal.tsx, SimpleGameScreen.tsx: React Native/DOM drawing, JSX, styles, input glue (logic called into wasm).
- components/dialogueScript.ts: string tables and thin wasm calls for the typewriter; components/notificationTimer.ts: setTimeout plumbing; components/prefersReducedMotion.ts: DOM media query; components/react-dom-server.d.ts: type shim.
- engine/GameEngine.ts: rAF scheduling, canvas listeners, renderer queueing, debug overlay (clock/steps/terrain/sprites in Rust); engine/Renderer2D5.ts: canvas sprite renderer.
- rendering/AssetLoader.ts, TextureManager.ts: image/texture loaders; IsometricRenderer.ts: canvas drawing; PerformanceMonitor.ts: browser perf counters; SimpleRenderer.ts: canvas drawing.
- store/gameStore.ts, craftingInputs.ts: zustand/React bindings over the wasm store; styles/theme.ts: colour constants.
- systems/AudioManager.ts: HTMLAudio/Web Audio playback; SeasonalAudioSystem.ts, WindSystem.ts: Web Audio graph and mute DOM (synthesis/classification in Rust); EconomySystem.ts, PersistenceManager.ts: localStorage/fetch bridges; AssetManager.ts, VisualAssetManager.ts, AIAssetGenerator.ts: asset loading/network; tools/AssetFinder.ts, FreeAssetDownloader.ts, utils/AssetGenerator.ts, CozyAssetGenerator.ts: build-time/asset generation tooling and canvas art.
- types/game.ts: type declarations only.
- wasm/{index,loader,test-setup,wire}.ts, WasmGate.tsx, screen.ts, iso.ts, math.ts, ui.ts: the wasm bridge itself.
- Root App.tsx / index.ts: app shell (save-slot UI, screens, boot).
