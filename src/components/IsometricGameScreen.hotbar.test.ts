import { describe, expect, it, vi } from 'vitest';

vi.hoisted(() => {
  const memory = new Map<string, string>();
  const storage: Storage = {
    getItem: (key) => memory.get(key) ?? null,
    setItem: (key, value) => {
      memory.set(key, String(value));
    },
    removeItem: (key) => {
      memory.delete(key);
    },
    clear: () => {
      memory.clear();
    },
    key: (index) => Array.from(memory.keys())[index] ?? null,
    get length() {
      return memory.size;
    },
  };
  Object.defineProperty(globalThis, 'localStorage', {
    value: storage,
    configurable: true,
  });
});

vi.mock('react-native', () => ({
  View: () => null,
  Text: () => null,
  TouchableOpacity: () => null,
  Pressable: () => null,
  ScrollView: () => null,
  Image: () => null,
  StyleSheet: { create: (styles: unknown) => styles },
  Dimensions: { get: () => ({ width: 800, height: 600 }) },
  Alert: { alert: () => undefined },
  Platform: { OS: 'web' },
  Animated: {
    View: () => null,
    Value: class AnimatedValue {
      constructor(public value: number) {}
    },
    spring: () => ({ start() {} }),
  },
}));

import { theme } from '../styles/theme';
import {
  HOTBAR_KEY_CODES,
  HOTBAR_SELECTED_BORDER,
  HOTBAR_SLOT_COUNT,
  HOTBAR_SLOT_GAP,
  HOTBAR_SLOT_SIZE,
  JOYSTICK_OUTER_RADIUS,
  MOVEMENT_KEY_CODES,
  STAMINA_GAUGE_HEIGHT,
  STAMINA_GAUGE_WIDTH,
  hotbarLayoutFromLogic,
} from './IsometricGameScreen';
import type { HotbarSlotLogic } from '../wasm/screen';

// Slot selection, icons, labels and meters are Rust (screen_logic.rs); this covers the theme mapping.
describe('bottom hotbar view', () => {
  it('keeps the walk keys, joystick and gauge sizes', () => {
    expect(MOVEMENT_KEY_CODES).toHaveLength(8);
    expect(JOYSTICK_OUTER_RADIUS).toBe(60);
    expect(STAMINA_GAUGE_WIDTH).toBe(24);
    expect(STAMINA_GAUGE_HEIGHT).toBe(180);
    expect(HOTBAR_KEY_CODES).toHaveLength(HOTBAR_SLOT_COUNT);
  });

  it('anchors 10 slots of 48px with an 8px gap and a #F59E0B selected border', () => {
    expect(HOTBAR_SLOT_COUNT).toBe(10);
    expect(HOTBAR_SLOT_SIZE).toBe(48);
    expect(HOTBAR_SLOT_GAP).toBe(8);
    expect(theme.colors.hotbarSelected).toBe('#F59E0B');
    expect(HOTBAR_SELECTED_BORDER).toBe('#F59E0B');

    const logic: HotbarSlotLogic[] = Array.from({ length: 10 }, (_, index) => ({
      index,
      keyLabel: String((index + 1) % 10),
      empty: index !== 1,
      selected: index === 1,
      icon: index === 1 ? '🪴' : null,
      quantityLabel: index === 1 ? '1' : null,
      meter: index === 1 ? { kind: 'durability', percent: 50, width: '50%', colorKey: 'sage' } : null,
      accessibilityLabel: `slot ${index}`,
    }));
    const layout = hotbarLayoutFromLogic(logic);
    expect(layout.anchor).toBe('bottom');
    expect([layout.slotCount, layout.slotSize, layout.gap]).toEqual([10, 48, 8]);
    expect(layout.selectedBorder).toBe('#F59E0B');
    expect(layout.slots.every((slot) => slot.size === 48 && slot.quantityCorner === 'bottom-right')).toBe(true);
    expect(layout.slots[1].borderColor).toBe('#F59E0B');
    expect(layout.slots[0].borderColor).toBe(theme.colors.glassBorder);
    expect(layout.slots[1].meter).toEqual({ kind: 'durability', percent: 50, width: '50%', color: theme.colors.sage });
    expect(layout.slots[0].meter).toBeNull();
  });
});
