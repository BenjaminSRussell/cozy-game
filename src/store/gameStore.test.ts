import { beforeAll, describe, expect, it } from 'vitest';

import { wasmReady } from '../wasm';
import { batchActions, checkCanCraft, CRAFTING_RECIPES, createTool, initGameStore, useGameStore } from './gameStore';

// Game rules are tested in Rust (crates/cozy-core store tests + parity). These cover the zustand shell
// over the WASM core: state mirrors the core, setState reaches it, batching and persistence round-trip.
describe('gameStore (zustand shell over the Rust core)', () => {
  beforeAll(() => {
    expect(wasmReady()).toBe(true);
  });

  it('createNewGame fills the store from the core and actions replace the world', () => {
    const s = useGameStore.getState();
    s.createNewGame('Tester');
    const w = useGameStore.getState().world!;
    expect(w.player.name).toBe('Tester');
    expect(w.player.unlocks).toBeInstanceOf(Set);

    s.addCoins(25);
    const after = useGameStore.getState().world!;
    expect(after.player.coins).toBe(w.player.coins + 25);
    expect(after).not.toBe(w);
  });

  it('returns action results and answers queries from the core', () => {
    const s = useGameStore.getState();
    s.createNewGame('Q');
    expect(s.removeItem('nope')).toBe(false);
    expect(typeof s.getCurrentHour()).toBe('number');
    expect(s.getInventoryItem('nope')).toBeUndefined();
    expect(checkCanCraft('upgrade_hoe_stone')).toBe(false);
    expect(createTool('hoe', 'iron')).toMatchObject({ id: 'tool_hoe_iron', durability: 250 });
    expect(CRAFTING_RECIPES.length).toBeGreaterThan(0);
  });

  it('setState({ world }) pushes the world into the core', () => {
    const s = useGameStore.getState();
    s.createNewGame('A');
    const world = structuredClone(useGameStore.getState().world!);
    world.player.coins = 12345;
    world.player.unlocks = new Set(['x']);
    useGameStore.setState({ world });
    expect(useGameStore.getState().world!.player.coins).toBe(12345);
    s.addCoins(1); // the core, not just zustand, holds 12345 now
    expect(useGameStore.getState().world!.player.coins).toBe(12346);
    expect(Array.from(useGameStore.getState().world!.player.unlocks)).toEqual(['x']);
  });

  it('batchActions runs every action but refreshes the state once', () => {
    const s = useGameStore.getState();
    s.createNewGame('B');
    const seen: number[] = [];
    const unsubscribe = useGameStore.subscribe((st) => seen.push(st.world!.player.coins));
    const start = useGameStore.getState().world!.player.coins;
    batchActions(() => {
      s.addCoins(1);
      s.addCoins(2);
      s.addCoins(3);
    });
    unsubscribe();
    expect(seen).toEqual([start + 6]);
  });

  it('persists to cozy-haven-storage and restores into the core', () => {
    const s = useGameStore.getState();
    s.createNewGame('Persist');
    s.addCoins(77);
    const coins = useGameStore.getState().world!.player.coins;
    const saved = localStorage.getItem('cozy-haven-storage');
    expect(saved).toBeTruthy();
    expect(JSON.parse(saved!).state.world.player.unlocks).toEqual([]);

    s.createNewGame('Other'); // overwrite state, then rehydrate the stored copy
    localStorage.setItem('cozy-haven-storage', saved!);
    initGameStore();
    expect(useGameStore.getState().world!.player.name).toBe('Persist');
    expect(useGameStore.getState().world!.player.coins).toBe(coins);
  });
});
