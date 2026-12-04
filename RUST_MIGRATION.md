# Rust migration plan

## Current stack

cozy-game (the README calls it Cozy Haven) is a farming game built with
React Native, Expo 54 and TypeScript. The repo has about 124 TypeScript/TSX files,
about 257 SVG assets, several standalone HTML prototypes (`index.html`,
`svg-farm.html`, `visual-farm.html`, and others), a few Node scripts
(`server.js`, `simple-server.js`, `generate-*.js`), and a Python Blender script.
State lives in Zustand (`src/store/gameStore.ts`), persistence uses `expo-sqlite`,
and tests run on Vitest.

## What converts to Rust, and why

Rust fits the deterministic game logic: crop growth, economy, time and weather
systems, and the inventory and store rules. These are pure functions of their
inputs, so they are easy to test in isolation and fast to run. Those pieces can
also be shared by other clients through a library.

Phase 1 (this branch) ports the crop logic from `src/engine/CropSystem.ts`
(`AdvancedCropSystem`) into a standalone crate at `rust/`:

- growth-stage lookup, including the seed-duration rule
- personality traits for wheat, carrot, tomato and corn
- per-frame sway, bounce, rotation, scale, alpha and glow
- seasonal growth modifiers

Particle generation is not ported yet. It draws from `Math.random`, so it needs an
injectable RNG before it can be tested deterministically.

## What stays, and why

- **React Native / Expo UI** (`App.tsx`, `src/components/*.tsx`, `src/rendering/*`).
  Rust does not replace the UI layer here. Expo and react-native-web are the
  delivery mechanism for iOS, Android and web.
- **Static assets** (`assets/**/*.svg`, PNGs). Plain data, no code.
- **Standalone HTML prototypes and the Blender script.** Experiments and tooling
  that do not need a rewrite.
- **Persistence and Zustand store wiring** until the Rust core has a stable API.
  Moving them early would add FFI churn without a clear gain.

## Crate choices

Phase 1 uses no external crates. The crop logic needs only `f64` math and static
tables, so the crate has zero dependencies and builds quickly. Later phases add
crates only where they earn their place:

- `serde` for serializing game state across the FFI boundary
- `uniffi` or `wasm-bindgen` to expose the core to React Native and the web
- `thiserror` for typed errors when save and load logic moves over
- `rand` with a seedable RNG for particles and weather

## Phased plan

- **Phase 1 (this branch):** `rust/` crate `cozy-core` with the crop system ported,
  13 unit tests mirroring `src/engine/CropSystem.test.ts`, and zero dependencies.
- **Phase 2:** Port `src/systems/EconomySystem.ts`, `TimeSystem.ts` and
  `WindSystem.ts`. These are pure state machines with existing Vitest coverage,
  so the Rust tests can reuse the same cases.
- **Phase 3:** Port the inventory and store rules from `src/store/*.ts`. Each
  `*.test.ts` file already describes the expected behavior.
- **Phase 4:** Expose the core to the app through `uniffi` (native) or
  `wasm-bindgen` (web). Replace the TypeScript implementations behind a single
  adapter. Keep the TypeScript tests running against the adapter as a
  compatibility check.
- **Phase 5:** Port particles and rendering math, with an injected RNG, and
  decide whether to keep the rendering layer in TypeScript.

## Build and test

```sh
cd rust
cargo build
cargo test
cargo clippy --all-targets
```

The `target/` directory is ignored by `.gitignore`. The existing Node and Expo
workflow is unchanged: `npm test` still runs Vitest on the TypeScript code.

## Risks

- **Behavior drift.** The Rust port must match the TypeScript numbers exactly.
  The Phase 1 tests check the same values the Vitest tests do. Where JavaScript
  and Rust differ on edge cases (for example, `Math.max(0.4, NaN)` returns `NaN` in
  JavaScript but `0.4` in Rust), the port should be aligned or the difference
  documented before FFI exposure.
- **Two sources of truth.** Until Phase 4, the crop tables exist in both
  TypeScript and Rust. Any balance change must be made in both places.
- **FFI cost.** Crossing the boundary on every animation frame would cost more
  than the math saves. The Phase 4 API should batch calls per frame or per tick.
- **Mobile build integration.** Shipping a Rust library in an Expo app needs a
  native module or a WASM bundle. Neither is set up yet, so this is a real
  cost and should be scoped in Phase 4.
