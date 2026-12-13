// Entry bundled by Metro for platform=android (scripts/native-smoke.mjs) and executed in Node with
// WebAssembly deleted: proves a native bundle boots the TypeScript fallback core and the app-level store works.
import { bootWasm, usingNativeFallback } from '../../src/wasm';
import { initGameStore, useGameStore } from '../../src/store/gameStore';
import { getAmbientColor } from '../../src/wasm/ui';
import { hud } from '../../src/wasm/screen';
import { EconomySystem } from '../../src/systems/EconomySystem';

declare const globalThis: { WebAssembly?: unknown; __smoke?: unknown };

async function main(): Promise<void> {
  if (typeof globalThis.WebAssembly !== 'undefined') throw new Error('WebAssembly should be absent in this run');
  await bootWasm(3);
  if (!usingNativeFallback()) throw new Error('expected the TypeScript fallback core');
  initGameStore();
  const s = () => useGameStore.getState();
  s().createNewGame('Hermes');
  s().createFarmPlot({ x: 2, y: 2 });
  s().plantCrop(s().world!.farmPlots[0].id, 'wheat');
  s().advanceTime(90);
  s().addCoins(10);
  const economy = EconomySystem.getInstance();
  economy.advanceDay('spring');
  console.log(
    JSON.stringify({
      fallback: usingNativeFallback(),
      player: s().world!.player.name,
      coins: s().world!.player.coins,
      plots: s().world!.farmPlots.length,
      crop: s().world!.farmPlots[0].crop?.type,
      clock: hud(0).clock.clock,
      tint: getAmbientColor(1300).css,
      wheat: economy.getPrice('wheat'),
    }),
  );
}

main().catch((error) => {
  console.error('SMOKE FAILED', error);
  process.exit(1);
});
