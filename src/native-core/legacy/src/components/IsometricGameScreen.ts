// FALLBACK (native Hermes, no WebAssembly): original TypeScript logic extracted from IsometricGameScreen.tsx
// at the merge-base (movement physics, stamina/clock/hotbar views). The React component itself is not part
// of the fallback; the live component calls these through the `screen` dispatcher module.
import { Season, ToolType } from '../types/game';
import { lerp } from '../utils/math';
import { theme } from '../styles/theme';

export {
  EXHAUSTED_MESSAGE,
  playerIsExhausted,
} from '../rendering/IsometricRenderer';

const SCREEN_WIDTH = 800;

export const MOVEMENT_KEY_CODES = [
  'KeyW',
  'KeyA',
  'KeyS',
  'KeyD',
  'ArrowUp',
  'ArrowDown',
  'ArrowLeft',
  'ArrowRight',
] as const;

export type MovementKeyCode = (typeof MOVEMENT_KEY_CODES)[number];
export type MovementKeyState = Record<MovementKeyCode, boolean>;

/** Steady walk. Empty stamina uses half. The 0.2 step is the existing smoothing, not a new lerp. */
export const WALK_SPEED = 4.5;
export const EXHAUSTED_SPEED_MULTIPLIER = 0.5;
export const EXHAUSTED_SPEED = WALK_SPEED * EXHAUSTED_SPEED_MULTIPLIER;
const VELOCITY_LERP = 0.2;
/** Cap a late frame so a backgrounded tab cannot fling the player across the map. */
const MOVE_DT_CAP_SECONDS = 0.1;
/** Below this, a released key has stopped. The 0.2 lerp never reaches exact zero. */
const VELOCITY_STOP_EPSILON = 0.01;

export interface PlayerVelocity {
  vx: number;
  vy: number;
  exhausted?: boolean;
}

export interface MovementBlock {
  x: number;
  y: number;
  width?: number;
  height?: number;
}

export interface MovementBounds {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

interface StructureFootprint {
  position: { x: number; y: number };
  dimensions?: { x: number; y: number };
  size?: { x: number; y: number };
}

export function emptyMovementKeys(): MovementKeyState {
  return {
    KeyW: false,
    KeyA: false,
    KeyS: false,
    KeyD: false,
    ArrowUp: false,
    ArrowDown: false,
    ArrowLeft: false,
    ArrowRight: false,
  };
}

export function isMovementKey(code: string): code is MovementKeyCode {
  return (MOVEMENT_KEY_CODES as readonly string[]).includes(code);
}

/** Record a keydown or keyup. Returns false for every code this handler does not own. */
export function applyMovementKey(keys: MovementKeyState, code: string, down: boolean): boolean {
  if (!isMovementKey(code)) return false;
  keys[code] = down;
  return true;
}

/**
 * Raw cardinal vector. Right/D is +X, left/A is -X, up/W is +Y, down/S is -Y.
 * Opposing keys cancel. WASD and arrows share an axis instead of stacking.
 */
export function movementInputVector(keys: MovementKeyState): { inputX: number; inputY: number } {
  const inputX = (keys.KeyD || keys.ArrowRight ? 1 : 0) - (keys.KeyA || keys.ArrowLeft ? 1 : 0);
  const inputY = (keys.KeyW || keys.ArrowUp ? 1 : 0) - (keys.KeyS || keys.ArrowDown ? 1 : 0);
  return { inputX, inputY };
}

/**
 * One smoothing step toward the isometric target.
 * targetVx = (inputX - inputY) * speed
 * targetVy = (inputX + inputY) * (speed * 0.5)
 */
export function stepPlayerVelocity(
  player: PlayerVelocity,
  inputX: number,
  inputY: number,
): PlayerVelocity {
  const speed = player.exhausted ? EXHAUSTED_SPEED : WALK_SPEED;
  const targetVx = (inputX - inputY) * speed;
  const targetVy = (inputX + inputY) * (speed * 0.5);
  player.vx = lerp(player.vx, targetVx, VELOCITY_LERP);
  player.vy = lerp(player.vy, targetVy, VELOCITY_LERP);
  return player;
}

/** Snap a released stick to rest so the player does not creep after the lerp falls below the epsilon. */
export function settleStoppedVelocity(velocity: PlayerVelocity, hasInput: boolean): void {
  if (hasInput) return;
  if (Math.hypot(velocity.vx, velocity.vy) >= VELOCITY_STOP_EPSILON) return;
  velocity.vx = 0;
  velocity.vy = 0;
}

export function movementBlocks(world: {
  buildings?: readonly StructureFootprint[];
  homeBuildings?: readonly StructureFootprint[];
  damBuildings?: readonly StructureFootprint[];
}): MovementBlock[] {
  const lists = [world.buildings, world.homeBuildings, world.damBuildings];
  const blocks: MovementBlock[] = [];
  for (const list of lists) {
    if (!list) continue;
    for (const structure of list) {
      blocks.push({
        x: structure.position.x,
        y: structure.position.y,
        width: structure.dimensions?.x ?? structure.size?.x,
        height: structure.dimensions?.y ?? structure.size?.y,
      });
    }
  }
  return blocks;
}

/** True when the point is inside the map and its tile is not occupied by a structure. */
export function canOccupy(
  x: number,
  y: number,
  blocks: readonly MovementBlock[],
  bounds: MovementBounds,
): boolean {
  if (x < bounds.minX || y < bounds.minY || x >= bounds.maxX || y >= bounds.maxY) return false;
  const tx = Math.floor(x);
  const ty = Math.floor(y);
  return !blocks.some((block) => {
    const width = Math.max(1, Math.floor(block.width ?? 1));
    const height = Math.max(1, Math.floor(block.height ?? 1));
    const ox = Math.floor(block.x);
    const oy = Math.floor(block.y);
    return tx >= ox && tx < ox + width && ty >= oy && ty < oy + height;
  });
}

/**
 * Integrate velocity in world units per second, per axis.
 * A blocked axis stays put so a wall stops that component without cancelling the free one.
 */
export function nextPlayerPosition(
  position: { x: number; y: number; z: number },
  velocity: { vx: number; vy: number },
  dt: number,
  blocks: readonly MovementBlock[],
  bounds: MovementBounds,
): { x: number; y: number; z: number } {
  let x = position.x;
  let y = position.y;
  const tryX = position.x + velocity.vx * dt;
  if (canOccupy(tryX, position.y, blocks, bounds)) x = tryX;
  const tryY = position.y + velocity.vy * dt;
  if (canOccupy(x, tryY, blocks, bounds)) y = tryY;
  return { x, y, z: position.z };
}

/** Outer ring and inner nub. The ring is the full-deflection radius. */
export const JOYSTICK_OUTER_RADIUS = 60;
export const JOYSTICK_INNER_RADIUS = 25;
/** Resting ring sits this far from the bottom-left corner of the screen. */
export const JOYSTICK_EDGE_MARGIN = 16;
/** A shorter drag is still a tap, so the canvas click underneath can plant or harvest. */
export const JOYSTICK_TAP_SLOP = 10;

export interface TouchLike {
  clientX?: number;
  clientY?: number;
  pageX?: number;
  pageY?: number;
  identifier?: number;
}

export interface PointerSample {
  x: number;
  y: number;
  identifier: number;
}

export interface JoystickTouchEvent {
  touches?: ArrayLike<TouchLike> | null;
  changedTouches?: ArrayLike<TouchLike> | null;
  target?: EventTarget | null;
  cancelable?: boolean;
  preventDefault?: () => void;
  nativeEvent?: TouchLike & {
    touches?: ArrayLike<TouchLike> | null;
    changedTouches?: ArrayLike<TouchLike> | null;
  };
}

export interface JoystickAxes {
  dx: number;
  dy: number;
}

export interface JoystickReading extends JoystickAxes {
  magnitude: number;
  angle: number;
  /** Nub-center offset from the ring center. Screen Y grows downward. */
  nubX: number;
  nubY: number;
}

export interface JoystickGesture extends JoystickReading {
  activeId: number | null;
  originX: number;
  originY: number;
  dragged: boolean;
}

export function idleJoystickGesture(): JoystickGesture {
  return {
    activeId: null,
    originX: 0,
    originY: 0,
    dx: 0,
    dy: 0,
    magnitude: 0,
    angle: 0,
    nubX: 0,
    nubY: 0,
    dragged: false,
  };
}

/** Left half of the viewport, using client coordinates. The midline belongs to the right half. */
export function touchStartsOnLeftHalf(touchX: number, screenWidth: number): boolean {
  return screenWidth > 0 && touchX >= 0 && touchX < screenWidth * 0.5;
}

export function findTouch(
  touches: ArrayLike<TouchLike> | null | undefined,
  identifier?: number,
): PointerSample | null {
  if (!touches) return null;
  for (let i = 0; i < touches.length; i += 1) {
    const touch = touches[i];
    if (identifier !== undefined && touch.identifier !== identifier) continue;
    const x = touch.clientX ?? touch.pageX;
    const y = touch.clientY ?? touch.pageY;
    if (typeof x !== 'number' || typeof y !== 'number') continue;
    return { x, y, identifier: touch.identifier ?? 0 };
  }
  return null;
}

export function joystickPointFromEvent(
  event: JoystickTouchEvent,
  field: 'touches' | 'changedTouches',
  identifier?: number,
): PointerSample | null {
  const direct = findTouch(event[field], identifier);
  if (direct) return direct;
  const fromNative = findTouch(event.nativeEvent?.[field], identifier);
  if (fromNative) return fromNative;
  if (field === 'touches' && identifier === undefined && event.nativeEvent) {
    return findTouch([event.nativeEvent]);
  }
  return null;
}

/**
 * Normalized stick. Angle is atan2 of an up-positive Y, magnitude is clamped to 1,
 * and (dx, dy) = (cos(angle), sin(angle)) * magnitude so it matches keyboard inputX/inputY.
 * Screen Y grows downward, so the raw vertical delta is flipped before the angle.
 */
export function readJoystick(
  originX: number,
  originY: number,
  touchX: number,
  touchY: number,
  radius: number = JOYSTICK_OUTER_RADIUS,
): JoystickReading {
  const rawX = touchX - originX;
  const rawY = touchY - originY;
  const distance = Math.hypot(rawX, rawY);
  if (distance === 0 || radius <= 0) {
    return { dx: 0, dy: 0, magnitude: 0, angle: 0, nubX: 0, nubY: 0 };
  }
  const magnitude = Math.min(1, distance / radius);
  const angle = Math.atan2(-rawY, rawX);
  const travel = magnitude * radius;
  return {
    dx: Math.cos(angle) * magnitude,
    dy: Math.sin(angle) * magnitude,
    magnitude,
    angle,
    nubX: Math.cos(angle) * travel,
    nubY: -Math.sin(angle) * travel,
  };
}

export function joystickTouchStart(
  gesture: JoystickGesture,
  touch: PointerSample,
  screenWidth: number,
): JoystickGesture {
  if (gesture.activeId !== null) return gesture;
  if (!touchStartsOnLeftHalf(touch.x, screenWidth)) return gesture;
  return {
    ...idleJoystickGesture(),
    activeId: touch.identifier,
    originX: touch.x,
    originY: touch.y,
  };
}

export function joystickTouchMove(gesture: JoystickGesture, touch: PointerSample): JoystickGesture {
  if (gesture.activeId === null || touch.identifier !== gesture.activeId) return gesture;
  const reading = readJoystick(gesture.originX, gesture.originY, touch.x, touch.y);
  const distance = Math.hypot(touch.x - gesture.originX, touch.y - gesture.originY);
  return {
    ...gesture,
    ...reading,
    dragged: gesture.dragged || distance > JOYSTICK_TAP_SLOP,
  };
}

export function joystickTouchEnd(gesture: JoystickGesture, identifier: number): JoystickGesture {
  if (gesture.activeId !== identifier) return gesture;
  return idleJoystickGesture();
}

/** A centered or released stick leaves the keyboard vector untouched. A deflected stick replaces it. */
export function locomotionInput(
  keyX: number,
  keyY: number,
  stick: JoystickAxes,
): { inputX: number; inputY: number } {
  if (stick.dx === 0 && stick.dy === 0) return { inputX: keyX, inputY: keyY };
  return { inputX: stick.dx, inputY: stick.dy };
}

export function joystickRestPosition(): { left: number; bottom: number } {
  return { left: JOYSTICK_EDGE_MARGIN, bottom: JOYSTICK_EDGE_MARGIN };
}

export function joystickFloatPosition(originX: number, originY: number): { left: number; top: number } {
  return {
    left: originX - JOYSTICK_OUTER_RADIUS,
    top: originY - JOYSTICK_OUTER_RADIUS,
  };
}

export function applyJoystickPlacement(
  ring: { style: { left: string; top: string; bottom: string } },
  nub: { style: { transform: string } },
  gesture: JoystickGesture,
): void {
  if (gesture.activeId === null) {
    const rest = joystickRestPosition();
    ring.style.left = `${rest.left}px`;
    ring.style.top = 'auto';
    ring.style.bottom = `${rest.bottom}px`;
  } else {
    const floated = joystickFloatPosition(gesture.originX, gesture.originY);
    ring.style.left = `${floated.left}px`;
    ring.style.top = `${floated.top}px`;
    ring.style.bottom = 'auto';
  }
  nub.style.transform = `translate(${gesture.nubX}px, ${gesture.nubY}px)`;
}

/** Vertical stamina gauge on the isometric screen. Fill only — no regen. */
export const STAMINA_GAUGE_WIDTH = 24;
export const STAMINA_GAUGE_HEIGHT = 180;
export const STAMINA_GAUGE_RADIUS = 12;
export const STAMINA_PULSE_CLASS = 'stamina-gauge-pulse';
export const STAMINA_PULSE_ANIMATION = 'stamina-gauge-pulse 0.85s ease-in-out infinite';
export const STAMINA_PULSE_CSS = `@keyframes stamina-gauge-pulse{0%,100%{opacity:1}50%{opacity:.45}}.${STAMINA_PULSE_CLASS}{animation:${STAMINA_PULSE_ANIMATION}}`;

export interface StaminaGaugeView {
  width: number;
  height: number;
  borderRadius: number;
  /** (currentStamina / maxStamina) * 100, clamped to 0–100. */
  fillPercent: number;
  fillHeight: string;
  color: string;
  pulse: boolean;
  pulseClass: string;
  pulseStyle: { animation: string } | Record<string, never>;
  label: string;
}

/** Above 50% emerald, 20% through 50% amber, below 20% crimson and pulsing. */
export function staminaGaugeView(currentStamina: number, maxStamina: number): StaminaGaugeView {
  const current = Number.isFinite(currentStamina) ? currentStamina : 0;
  const max = Number.isFinite(maxStamina) && maxStamina > 0 ? maxStamina : 0;
  const fillPercent = max > 0 ? Math.min(100, Math.max(0, (current / max) * 100)) : 0;
  const pulse = fillPercent < 20;
  const color = fillPercent > 50
    ? theme.colors.staminaHigh
    : fillPercent >= 20
      ? theme.colors.staminaMid
      : theme.colors.staminaLow;
  return {
    width: STAMINA_GAUGE_WIDTH,
    height: STAMINA_GAUGE_HEIGHT,
    borderRadius: STAMINA_GAUGE_RADIUS,
    fillPercent,
    fillHeight: `${fillPercent}%`,
    color,
    pulse,
    pulseClass: pulse ? STAMINA_PULSE_CLASS : '',
    pulseStyle: pulse ? { animation: STAMINA_PULSE_ANIMATION } : {},
    label: `${Math.round(currentStamina)} / ${maxStamina}`,
  };
}

/** Monday is day 0 of the existing day counter. The number shown is that counter. */
const WEEKDAY_LABELS = ['Mon.', 'Tue.', 'Wed.', 'Thu.', 'Fri.', 'Sat.', 'Sun.'] as const;

/** world.season stays autumn; the badge says Fall. */
const SEASON_BADGES: Record<Season, string> = {
  spring: '🌸 Spring',
  summer: '☀️ Summer',
  autumn: '🍂 Fall',
  winter: '❄️ Winter',
};

export interface ClockHudInput {
  season: Season;
  /** Minutes since midnight. Same value GameEngine advances. */
  dayTime: number;
  /** Existing day counter (world.totalDaysPlayed). */
  day: number;
  coins: number;
}

export interface ClockHudView {
  weekdayDate: string;
  seasonBadge: string;
  clock: string;
  gold: string;
}

export function weekdayDateLabel(day: number): string {
  const dayNumber = Number.isFinite(day) ? Math.trunc(day) : 0;
  const index = ((dayNumber % 7) + 7) % 7;
  return `${WEEKDAY_LABELS[index]} ${dayNumber}`;
}

/**
 * Same wrap as TimeSystem.getTimeString (#112).
 * Reads minutes since midnight and does not advance them.
 */
export function formatDayTime(dayTime: number): string {
  const totalMins = dayTime % 1440;
  const hour = Math.floor(totalMins / 60) % 24;
  const minute = Math.floor(totalMins % 60);
  const period = hour >= 12 ? 'PM' : 'AM';
  const displayHour = hour % 12 || 12;
  return `${displayHour}:${String(minute).padStart(2, '0')} ${period}`;
}

export function formatGold(coins: number): string {
  const amount = Number.isFinite(coins) ? coins : 0;
  return `💰 ${amount.toLocaleString('en-US')}g`;
}

export function clockHudView(input: ClockHudInput): ClockHudView {
  return {
    weekdayDate: weekdayDateLabel(input.day),
    seasonBadge: SEASON_BADGES[input.season],
    clock: formatDayTime(input.dayTime),
    gold: formatGold(input.coins),
  };
}

/** Ten inventory slots. Keys 1–9 then 0 select indexes 0–9. */
export const HOTBAR_SLOT_COUNT = 10;
export const HOTBAR_SLOT_SIZE = 48;
export const HOTBAR_SLOT_GAP = 8;
export const HOTBAR_SELECTED_BORDER = theme.colors.hotbarSelected;
export const HOTBAR_KEY_CODES = [
  'Digit1',
  'Digit2',
  'Digit3',
  'Digit4',
  'Digit5',
  'Digit6',
  'Digit7',
  'Digit8',
  'Digit9',
  'Digit0',
] as const;

const HOTBAR_KEY_LABELS = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'] as const;
const HOTBAR_TOOL_ORDER = [
  ToolType.HOE,
  ToolType.WATERING_CAN,
  ToolType.AXE,
  ToolType.PICKAXE,
  ToolType.SCYTHE,
] as const;
const HOTBAR_CODE_TO_SLOT = new Map<string, number>([
  ['Digit1', 0],
  ['Digit2', 1],
  ['Digit3', 2],
  ['Digit4', 3],
  ['Digit5', 4],
  ['Digit6', 5],
  ['Digit7', 6],
  ['Digit8', 7],
  ['Digit9', 8],
  ['Digit0', 9],
  ['Numpad1', 0],
  ['Numpad2', 1],
  ['Numpad3', 2],
  ['Numpad4', 3],
  ['Numpad5', 4],
  ['Numpad6', 5],
  ['Numpad7', 6],
  ['Numpad8', 7],
  ['Numpad9', 8],
  ['Numpad0', 9],
]);
const HOTBAR_TOOL_ICON_KEYS = ['watering_can', 'pickaxe', 'scythe', 'hoe', 'axe'] as const;
const HOTBAR_ICONS: Record<string, string> = {
  watering_can: '💧',
  pickaxe: '⛏️',
  scythe: '🌾',
  hoe: '🪴',
  axe: '🪓',
  hay: '🌾',
  wheat: '🌾',
  carrot: '🥕',
  tomato: '🍅',
  corn: '🌽',
  potato: '🥔',
  apple: '🍎',
  lettuce: '🥬',
  onion: '🧅',
  garlic: '🧄',
  pumpkin: '🎃',
  strawberry: '🍓',
  blueberries: '🫐',
  wood: '🪵',
  stone: '🪨',
  iron: '⚙️',
  gold: '✨',
  seed: '🌱',
  egg: '🥚',
  milk: '🥛',
  wool: '🧶',
  fertilizer: '🧪',
};

export interface HotbarSlotItem {
  id?: string;
  name?: string;
  quantity?: number;
  spriteId?: string;
  type?: string;
  toolType?: string;
  durability?: number;
  maxDurability?: number;
  waterLevel?: number;
  maxWater?: number;
}

export interface HotbarMeterView {
  kind: 'durability' | 'water';
  percent: number;
  width: string;
  color: string;
}

export interface HotbarSlotView {
  index: number;
  keyLabel: string;
  size: number;
  empty: boolean;
  selected: boolean;
  borderColor: string;
  icon: string | null;
  quantityLabel: string | null;
  quantityCorner: 'bottom-right';
  meter: HotbarMeterView | null;
  accessibilityLabel: string;
}

export interface HotbarLayout {
  slotCount: number;
  slotSize: number;
  gap: number;
  anchor: 'bottom';
  selectedBorder: string;
  slots: HotbarSlotView[];
}

function finiteNumber(value: unknown): value is number {
  return typeof value === 'number' && Number.isFinite(value);
}

function clampPercent(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.min(100, Math.max(0, value));
}

function ratioPercent(current: number, max: number | undefined, fallbackMax: number): number {
  const cap = finiteNumber(max) && max > 0 ? max : fallbackMax;
  return clampPercent((current / cap) * 100);
}

/** Top-row 1–0 and numpad 1–0. Movement codes stay with the walk handler. */
export function hotbarSlotFromKey(code: string, key?: string): number | null {
  const fromCode = HOTBAR_CODE_TO_SLOT.get(code);
  if (fromCode !== undefined) return fromCode;
  if (key === '0') return 9;
  if (key !== undefined && key.length === 1 && key >= '1' && key <= '9') {
    return key.charCodeAt(0) - 49;
  }
  return null;
}

export function selectHotbarSlot(index: number): number {
  if (!Number.isFinite(index)) return 0;
  const slot = Math.trunc(index);
  if (slot < 0) return 0;
  if (slot >= HOTBAR_SLOT_COUNT) return HOTBAR_SLOT_COUNT - 1;
  return slot;
}

/** Positive deltaY (wheel down) is the next slot. Magnitude still moves one slot. */
export function hotbarWheelDelta(deltaY: number): number {
  if (!Number.isFinite(deltaY) || deltaY === 0) return 0;
  return deltaY > 0 ? 1 : -1;
}

export function cycleHotbarSlot(current: number, delta: number): number {
  if (!Number.isFinite(delta) || delta === 0) return selectHotbarSlot(current);
  const step = delta > 0 ? 1 : -1;
  return (selectHotbarSlot(current) + step + HOTBAR_SLOT_COUNT) % HOTBAR_SLOT_COUNT;
}

function isDirectIcon(value: string): boolean {
  const trimmed = value.trim();
  if (!trimmed || trimmed.includes('/') || trimmed.includes('.')) return false;
  return !/[a-z0-9]/i.test(trimmed);
}

export function hotbarItemIcon(item: HotbarSlotItem): string {
  const sprite = item.spriteId?.trim() ?? '';
  if (sprite && isDirectIcon(sprite)) return sprite;
  const fields = [item.toolType, item.spriteId, item.id, item.name];
  for (const field of fields) {
    if (!field) continue;
    const normalized = field.toLowerCase();
    for (const iconKey of HOTBAR_TOOL_ICON_KEYS) {
      if (normalized.includes(iconKey)) return HOTBAR_ICONS[iconKey];
    }
  }
  for (const field of fields) {
    if (!field) continue;
    const normalized = field.toLowerCase();
    if (HOTBAR_ICONS[normalized]) return HOTBAR_ICONS[normalized];
    const parts = normalized.split(/[^a-z0-9]+/).filter((part) => part.length > 0);
    for (const part of parts) {
      if (HOTBAR_ICONS[part]) return HOTBAR_ICONS[part];
    }
    for (const iconKey of Object.keys(HOTBAR_ICONS)) {
      if (iconKey.includes('_')) continue;
      if (normalized.includes(iconKey)) return HOTBAR_ICONS[iconKey];
    }
  }
  return '📦';
}

function isWaterContainer(item: HotbarSlotItem): boolean {
  if (item.toolType === ToolType.WATERING_CAN) return true;
  const blob = `${item.toolType ?? ''} ${item.spriteId ?? ''} ${item.name ?? ''} ${item.id ?? ''}`.toLowerCase();
  return blob.includes('watering');
}

/** Durability for tools. Watering cans and explicit waterLevel use the water bar. */
export function hotbarMeter(item: HotbarSlotItem): HotbarMeterView | null {
  if (finiteNumber(item.waterLevel)) {
    const percent = ratioPercent(item.waterLevel, item.maxWater, 100);
    return { kind: 'water', percent, width: `${percent}%`, color: theme.colors.sky };
  }
  if (!finiteNumber(item.durability)) return null;
  const percent = ratioPercent(item.durability, item.maxDurability, 100);
  if (isWaterContainer(item)) {
    return { kind: 'water', percent, width: `${percent}%`, color: theme.colors.sky };
  }
  return { kind: 'durability', percent, width: `${percent}%`, color: theme.colors.sage };
}

export function hotbarLayout(
  items: readonly (HotbarSlotItem | null | undefined)[],
  selectedIndex: number,
): HotbarLayout {
  const selected = selectHotbarSlot(selectedIndex);
  const slots = HOTBAR_KEY_LABELS.map((keyLabel, index): HotbarSlotView => {
    const item = items[index] ?? null;
    const selectedSlot = index === selected;
    const meter = item ? hotbarMeter(item) : null;
    const quantityLabel = item && finiteNumber(item.quantity)
      ? String(Math.max(0, Math.trunc(item.quantity)))
      : null;
    const name = item?.name?.trim() || (item ? 'item' : '');
    const detail = item
      ? `${name}${quantityLabel ? `, stack ${quantityLabel}` : ''}${meter ? `, ${meter.kind} ${Math.round(meter.percent)}%` : ''}`
      : 'empty';
    return {
      index,
      keyLabel,
      size: HOTBAR_SLOT_SIZE,
      empty: item == null,
      selected: selectedSlot,
      borderColor: selectedSlot ? HOTBAR_SELECTED_BORDER : theme.colors.glassBorder,
      icon: item ? hotbarItemIcon(item) : null,
      quantityLabel,
      quantityCorner: 'bottom-right',
      meter,
      accessibilityLabel: `Hotbar slot ${keyLabel}, ${detail}${selectedSlot ? ', selected' : ''}`,
    };
  });
  return {
    slotCount: HOTBAR_SLOT_COUNT,
    slotSize: HOTBAR_SLOT_SIZE,
    gap: HOTBAR_SLOT_GAP,
    anchor: 'bottom',
    selectedBorder: HOTBAR_SELECTED_BORDER,
    slots,
  };
}

/**
 * Inventory keeps its own indexes. Equipped tools fill leftover slots so a
 * durability or water bar is visible without a second inventory list.
 */
export function hotbarItemsFromPlayer(player: {
  inventory?: readonly HotbarSlotItem[] | null;
  tools?: Partial<Record<ToolType, HotbarSlotItem | undefined>> | null;
}): (HotbarSlotItem | null)[] {
  const inventory = player.inventory ?? [];
  const slots: (HotbarSlotItem | null)[] = Array.from({ length: HOTBAR_SLOT_COUNT }, (_, index) => {
    return inventory[index] ?? null;
  });
  const tools = HOTBAR_TOOL_ORDER
    .map((toolType) => player.tools?.[toolType])
    .filter((tool): tool is HotbarSlotItem => tool != null);
  let toolCursor = 0;
  for (let index = 0; index < HOTBAR_SLOT_COUNT && toolCursor < tools.length; index += 1) {
    if (slots[index] == null) {
      slots[index] = tools[toolCursor];
      toolCursor += 1;
    }
  }
  return slots;
}

/** Buttons keep their own presses. A touch on the canvas or empty left half still drives the stick. */
