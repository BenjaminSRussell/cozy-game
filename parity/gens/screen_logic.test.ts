import { it, vi } from 'vitest';

vi.hoisted(() => {
  const memory = new Map<string, string>();
  Object.defineProperty(globalThis, 'localStorage', {
    value: {
      getItem: (k: string) => memory.get(k) ?? null,
      setItem: (k: string, v: string) => void memory.set(k, String(v)),
      removeItem: (k: string) => void memory.delete(k),
      clear: () => memory.clear(),
      key: (i: number) => Array.from(memory.keys())[i] ?? null,
      get length() { return memory.size; },
    },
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
  Animated: { View: () => null, Value: class { constructor(public value: number) {} }, spring: () => ({ start() {} }) },
}));

import { mulberry32, plain, writeGolden } from '../helper';
import * as S from '@base/src/components/IsometricGameScreen';
import { footstepSurfaceAt } from '@base/src/systems/AudioManager';
import { theme } from '@base/src/styles/theme';

const colors = theme.colors as Record<string, string>;
const keyOfColor = (c: string) => Object.keys(colors).find((k) => colors[k] === c) ?? c;
const MAP = { minX: 0, minY: 0, maxX: 40, maxY: 40 };
const KEYS = ['KeyW', 'KeyA', 'KeyS', 'KeyD', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'] as const;

function staminaView(cur: number, max: number) {
  const v = S.staminaGaugeView(cur, max);
  return { fillPercent: v.fillPercent, fillHeight: v.fillHeight, colorKey: keyOfColor(v.color), pulse: v.pulse, label: v.label };
}

function hotbarSlots(items: any[], selected: number) {
  return S.hotbarLayout(items, selected).slots.map((s) => ({
    index: s.index, keyLabel: s.keyLabel, empty: s.empty, selected: s.selected, icon: s.icon,
    quantityLabel: s.quantityLabel,
    meter: s.meter && { kind: s.meter.kind, percent: s.meter.percent, width: s.meter.width, colorKey: keyOfColor(s.meter.color) },
    accessibilityLabel: s.accessibilityLabel,
  }));
}

/** The component's per-frame walk, recomposed from the original helpers. */
function walk(input: any) {
  const blocks = S.movementBlocks(input.world);
  const motion: any = { vx: 0, vy: 0 };
  let pos = { ...input.start };
  const out: any[] = [];
  for (const f of input.frames) {
    const keys = S.emptyMovementKeys();
    for (const k of f.keys) keys[k as keyof typeof keys] = true;
    if (f.dt <= 0) { out.push({ vx: motion.vx, vy: motion.vy, ...pos, moved: false, traveled: 0 }); continue; }
    const dt = Math.min(f.dt, 0.1);
    const kv = S.movementInputVector(keys);
    const { inputX, inputY } = S.locomotionInput(kv.inputX, kv.inputY, f.stick);
    motion.exhausted = f.exhausted;
    S.stepPlayerVelocity(motion, inputX, inputY);
    S.settleStoppedVelocity(motion, inputX !== 0 || inputY !== 0);
    let moved = false; let traveled = 0;
    if (motion.vx !== 0 || motion.vy !== 0) {
      const next = S.nextPlayerPosition(pos, motion, dt, blocks, MAP);
      if (next.x !== pos.x || next.y !== pos.y) {
        traveled = Math.hypot(next.x - pos.x, next.y - pos.y);
        pos = next; moved = true;
      }
    }
    out.push({ vx: motion.vx, vy: motion.vy, x: pos.x, y: pos.y, z: pos.z, moved, traveled });
  }
  return out;
}

const ITEMS = [
  { id: 'hay', name: 'Hay', quantity: 50, spriteId: 'hay' },
  { id: 'hoe', name: 'Wood Hoe', quantity: 1, spriteId: 'tool_hoe_wood', toolType: 'hoe', durability: 25, maxDurability: 50 },
  { id: 'can', name: 'Watering Can', quantity: 1, toolType: 'watering_can', durability: 40, maxDurability: 80 },
  { id: 'seeds', name: 'Wet Seeds', quantity: 3, spriteId: '🌱', waterLevel: 50 },
  { id: 'pick', name: 'Pick', quantity: 1, toolType: 'pickaxe', durability: 100, maxDurability: 100 },
  { id: 'axe', name: 'Axe', toolType: 'axe', durability: 0, maxDurability: 40, quantity: 2 },
  { id: 'mystery', name: 'Mystery', quantity: 4, spriteId: 'zzz' },
  { id: 'carrot_seed_pack', name: '  ', quantity: -2.7, spriteId: 'item/path.png' },
  { id: 'x', name: 'Iron Ore', quantity: 0 },
  { id: 'Corn-Cob', name: 'Sweet Corn', quantity: 12.9, durability: 5, maxDurability: 0 },
  { id: 'q', name: 'Strange', spriteId: '🎁', quantity: 1, waterLevel: 120, maxWater: 60 },
];

it('screen_logic golden', () => {
  const cases: { input: any; output: any }[] = [];
  const add = (input: any, output: any) => cases.push({ input, output });

  // movement: multi-frame walks with blocks, stick, exhaustion, release
  const world = {
    buildings: [{ position: { x: 11, y: 10 }, dimensions: { x: 2, y: 1 } }, { position: { x: 30, y: 5 }, size: { x: 3, y: 3 } }],
    homeBuildings: [{ position: { x: 4, y: 4 } }],
    damBuildings: [{ position: { x: 20, y: 20 }, size: { x: 2, y: 2 } }],
  };
  for (const seed of [1, 2, 3, 4]) {
    const rnd = mulberry32(seed);
    const frames: any[] = [];
    let held: string[] = [];
    for (let i = 0; i < 400; i++) {
      if (i % 25 === 0) held = KEYS.filter(() => rnd() < 0.2);
      const stickOn = i % 90 > 60;
      frames.push({
        keys: held,
        stick: stickOn ? { dx: Math.round((rnd() * 2 - 1) * 100) / 100, dy: Math.round((rnd() * 2 - 1) * 100) / 100 } : { dx: 0, dy: 0 },
        dt: i % 37 === 0 ? 0 : i % 41 === 0 ? 0.5 : 1 / 60,
        exhausted: i % 120 > 100,
      });
    }
    const input = { world, start: { x: 9.5 + seed, y: 9.5, z: 1 }, frames };
    add({ fn: 'walk', ...input }, walk(input));
  }

  for (const [c, m] of [[100, 100], [50.001, 100], [50, 100], [10, 50], [19.6, 100], [0, 80], [10.6, 40], [Number.NaN, 0], [5, Number.NaN], [-5, 10], [250, 100], [12.5, 33.3], [0.4, 3]]) {
    add({ fn: 'stamina', current: c, max: m }, staminaView(c as number, m as number));
  }

  for (const season of ['spring', 'summer', 'autumn', 'winter']) {
    for (const [dayTime, day, coins] of [[360, 14, 2450], [839, 0, 12], [840, 7, 0], [0, -1, 1234567], [1439, 6, 1.5], [1500, 13.7, 99.25], [725, -9, -300], [0, Number.NaN, Number.NaN], [-45, 3, 1000], [2900, 100, 12345.678]]) {
      const v = S.clockHudView({ season: season as any, dayTime, day, coins });
      add({ fn: 'clock', season, dayTime, day, coins }, v);
    }
  }

  for (let i = 0; i <= 11; i++) {
    const sel = [0, 1, 4, 9, -3, 20, 2.9, Number.NaN][i % 8];
    const items: any[] = ITEMS.slice(0, i).map((it, n) => (n % 5 === 4 ? null : it));
    add({ fn: 'hotbarLayout', items, selected: sel }, hotbarSlots(items, sel));
  }

  const players: any[] = [
    { inventory: Array.from({ length: 12 }, (_, i) => ({ id: `item-${i}`, name: 'Wood', quantity: i + 1, spriteId: 'wood' })), tools: { hoe: ITEMS[1] } },
    { inventory: [ITEMS[0]], tools: { axe: ITEMS[5], watering_can: ITEMS[2], hoe: ITEMS[1] } },
    { inventory: [], tools: { scythe: { id: 's', name: 'Scythe', toolType: 'scythe', durability: 3, maxDurability: 9, quantity: 1 }, pickaxe: ITEMS[4] } },
    { inventory: [null, ITEMS[0], null], tools: { hoe: ITEMS[1], axe: undefined } },
    { tools: null },
    {},
  ];
  for (const p of players) add({ fn: 'hotbarItems', player: p }, plain(S.hotbarItemsFromPlayer(p)));

  const codes = ['Digit1', 'Digit5', 'Digit9', 'Digit0', 'Numpad3', 'Numpad0', 'KeyW', 'ArrowUp', 'KeyE', '', 'Digit10', 'NumpadAdd'];
  const keyChars: (string | undefined)[] = [undefined, '1', '0', '9', 'a', '10', ''];
  for (const code of codes) for (const key of keyChars) add({ fn: 'slotFromKey', code, key }, S.hotbarSlotFromKey(code, key));
  for (const d of [0, 120, -40, Number.NaN, Number.POSITIVE_INFINITY, 0.001]) add({ fn: 'wheelDelta', deltaY: d }, S.hotbarWheelDelta(d));
  for (const cur of [0, 5, 9, -2, 14, Number.NaN, 3.7]) for (const d of [1, -1, 0, 120, -5, Number.NaN]) add({ fn: 'cycle', current: cur, delta: d }, S.cycleHotbarSlot(cur, d));
  for (const i of [0, 4, 9, 10, -1, 5.9, Number.NaN, Number.POSITIVE_INFINITY]) add({ fn: 'select', index: i }, S.selectHotbarSlot(i));

  const roads = [{ position: { x: 2, y: 2 }, grade: 'paved' }, { position: { x: 3, y: 2 }, grade: 'gravel', type: 'dirt' }, { position: { x: 4, y: 2 }, type: 'Stone' }];
  const plots = [{ position: { x: 7, y: 7 }, tilled: true }, { position: { x: 8, y: 7 }, tilled: false }];
  const buildings = [{ position: { x: 12, y: 12 }, dimensions: { x: 2, y: 2 } }, { position: { x: 16, y: 12 }, size: { x: 1, y: 3 } }, { position: { x: 20, y: 20 } }];
  const queries: any[] = [];
  for (const weather of [undefined, null, 'normal', 'rain', ' Storm ', 'flood', 'drought']) {
    for (const [x, y] of [[0.5, 0.5], [2.2, 2.9], [3.5, 2.5], [4.5, 2.5], [7.5, 7.5], [8.5, 7.5], [13.9, 13.1], [14.1, 13], [16.5, 14.9], [20.2, 20.2], [21, 20], [-1, -1]]) {
      queries.push({ x, y, weather, roads, plots, buildings });
    }
  }
  queries.push({ x: 1, y: 1 }, { x: 2, y: 2, roads: null, plots: null, buildings: null, weather: 'rain' });
  for (const q of queries) add({ fn: 'footstep', query: q }, footstepSurfaceAt(q));

  writeGolden('screen_logic', cases);
});
