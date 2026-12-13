import { describe, expect, it } from 'vitest';

import type { GameWorld } from '../types/game';
import { EconomySystem } from './EconomySystem';
import { PersistenceManager, localSlotCardContent } from './PersistenceManager';

// Slot/serialization rules are tested in Rust (persistence_manager); this covers the localStorage bridge.
describe('PersistenceManager (localStorage bridge to the Rust core)', () => {
  const world = {
    id: 'w_bridge',
    createdAt: 1,
    lastPlayedAt: 2,
    player: { name: 'Bridge', level: 3, coins: 40, unlocks: new Set(['a']) },
    farmPlots: [],
    buildings: [],
  } as unknown as GameWorld;

  it('writes cozy_* keys on save and reads them back through a numbered slot', async () => {
    const pm = new PersistenceManager();
    await pm.initialize();
    expect(localStorage.getItem('cozy_device_id')).toMatch(/^device_/);

    const slot = await pm.saveLocalSlot(2, world);
    expect(slot?.worldId).toBe('w_bridge');
    expect(localStorage.getItem('cozy_save_w_bridge')).toContain('"Bridge"');
    expect(localStorage.getItem('cozy_slot_2')).toBeTruthy();

    const loaded = await pm.loadLocalSlot(2);
    expect(loaded?.id).toBe('w_bridge');
    expect((loaded as unknown as { player: { unlocks: string[] } }).player.unlocks).toEqual(['a']);
    expect(pm.listLocalSlots()[1]?.slotId).toBe(2);
    expect(localSlotCardContent(pm.listLocalSlots()[1]).occupied).toBe(true);
    expect(localSlotCardContent(null).occupied).toBe(false);
  });

  it('deletes a slot and its world, and round-trips economy state', async () => {
    const pm = new PersistenceManager();
    await pm.saveLocalSlot(3, { ...world, id: 'w_gone' } as GameWorld);
    await pm.deleteLocalSlot(3);
    expect(localStorage.getItem('cozy_slot_3')).toBeNull();
    expect(localStorage.getItem('cozy_save_w_gone')).toBeNull();

    await pm.saveEconomyState(EconomySystem.getInstance().getSaveData());
    expect((await pm.loadEconomyState()).prices.wheat).toBe(EconomySystem.getInstance().getPrice('wheat'));
  });
});
