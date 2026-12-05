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

import {
  STAMINA_GAUGE_HEIGHT,
  STAMINA_GAUGE_RADIUS,
  STAMINA_GAUGE_WIDTH,
  STAMINA_PULSE_ANIMATION,
  STAMINA_PULSE_CLASS,
  STAMINA_PULSE_CSS,
  staminaGaugeFromLogic,
  sweatCue,
  SWEAT_EMOJI,
  SWEAT_INTERVAL_MS,
  SWEAT_RISE_PX,
  sweatScreenY,
} from './IsometricGameScreen';

describe('stamina gauge view', () => {
  it('adds size, pulse class and theme colour to the Rust gauge logic', () => {
    expect(STAMINA_PULSE_CSS).toContain(`.${STAMINA_PULSE_CLASS}`);
    expect(STAMINA_PULSE_CSS).toContain('@keyframes stamina-gauge-pulse');

    const full = staminaGaugeFromLogic({
      fillPercent: 100, fillHeight: '100%', colorKey: 'staminaHigh', pulse: false, label: '100 / 100',
    });
    expect([full.width, full.height, full.borderRadius]).toEqual([24, 180, 12]);
    expect(STAMINA_GAUGE_WIDTH).toBe(24);
    expect(STAMINA_GAUGE_HEIGHT).toBe(180);
    expect(STAMINA_GAUGE_RADIUS).toBe(12);
    expect(full.color).toBe('#10B981');
    expect(full.pulseClass).toBe('');
    expect(full.pulseStyle).toEqual({});

    const low = staminaGaugeFromLogic({
      fillPercent: 19.6, fillHeight: '19.6%', colorKey: 'staminaLow', pulse: true, label: '20 / 100',
    });
    expect(low.color).toBe('#EF4444');
    expect(low.pulseClass).toBe(STAMINA_PULSE_CLASS);
    expect(low.pulseStyle).toEqual({ animation: STAMINA_PULSE_ANIMATION });
    expect(low.label).toBe('20 / 100');
  });
});

describe('exhaustion sweat cue', () => {
  it('hides the bubble until stamina is empty, then floats a new one every 3 seconds', () => {
    expect(SWEAT_EMOJI).toBe('💦');
    expect(SWEAT_INTERVAL_MS).toBe(3000);
    expect(sweatCue(0, false)).toEqual({ emoji: '💦', visible: false, rise: 0 });
    expect(sweatCue(Number.NaN, true).visible).toBe(false);
    expect(sweatScreenY(80, 0, false)).toBeNull();

    const spawned = sweatCue(0, true);
    expect(spawned).toEqual({ emoji: '💦', visible: true, rise: 0 });
    expect(sweatScreenY(80, 0, true)).toBe(70);

    const mid = sweatCue(1500, true);
    expect(mid.visible).toBe(true);
    expect(mid.rise).toBeCloseTo(0.5);
    expect(sweatScreenY(80, 1500, true)).toBeCloseTo(70 - SWEAT_RISE_PX * 0.5);

    const next = sweatCue(SWEAT_INTERVAL_MS, true);
    expect(next.rise).toBe(0);
    expect(sweatCue(SWEAT_INTERVAL_MS + 750, true).rise).toBeCloseTo(0.25);
  });
});
