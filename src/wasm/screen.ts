/**
 * Typed wrappers over the Rust `screen` dispatcher module (crates/cozy-core/src/screen_logic.rs and
 * dialogue_script.rs): walking physics and collision, stamina / clock / hotbar HUD views, footstep
 * surface and the dialogue typewriter. The per-frame calls (`moveTick`, `hud`) read the world that
 * already lives in the core, so only a few numbers are sent.
 */
import { call } from './index';

const screen = <T>(fn: string, args?: unknown): T => call<T>('screen', fn, args);

// ---- movement (per frame)

export interface MovementKeyState {
  KeyW: boolean;
  KeyA: boolean;
  KeyS: boolean;
  KeyD: boolean;
  ArrowUp: boolean;
  ArrowDown: boolean;
  ArrowLeft: boolean;
  ArrowRight: boolean;
}

export interface PlayerVelocity {
  vx: number;
  vy: number;
  exhausted?: boolean;
}

export interface MoveTickInput {
  velocity: PlayerVelocity;
  keys: MovementKeyState;
  /** Floating-stick axes; 0, 0 when centered. */
  stick: { dx: number; dy: number };
  position: { x: number; y: number; z: number };
  /** Raw frame seconds; Rust caps it. */
  dt: number;
}

export interface MoveTickResult {
  vx: number;
  vy: number;
  x: number;
  y: number;
  z: number;
  /** Position changed: commit it with `movePlayer`. */
  moved: boolean;
  traveled: number;
}

export function moveTick(input: MoveTickInput): MoveTickResult {
  return screen<MoveTickResult>('moveTick', input);
}

export type FootstepSurface = 'grass' | 'dirt' | 'stone_path' | 'wood_floor' | 'water_puddle';

/** Ground at a point of the live world (buildings, roads, tilled plots, weather). */
export function footstepSurface(x: number, y: number): FootstepSurface {
  return screen<FootstepSurface>('footstepSurface', { x, y });
}

// ---- HUD views (per render)

export interface StaminaGaugeLogic {
  fillPercent: number;
  fillHeight: string;
  colorKey: 'staminaHigh' | 'staminaMid' | 'staminaLow';
  pulse: boolean;
  label: string;
}

export interface ClockHudView {
  weekdayDate: string;
  seasonBadge: string | null;
  clock: string;
  gold: string;
}

export interface HotbarMeterLogic {
  kind: 'durability' | 'water';
  percent: number;
  width: string;
  colorKey: 'sage' | 'sky';
}

export interface HotbarSlotLogic {
  index: number;
  keyLabel: string;
  empty: boolean;
  selected: boolean;
  icon: string | null;
  quantityLabel: string | null;
  meter: HotbarMeterLogic | null;
  accessibilityLabel: string;
}

export interface HudLogic {
  stamina: StaminaGaugeLogic;
  clock: ClockHudView;
  hotbar: HotbarSlotLogic[];
}

export function hud(selected: number): HudLogic {
  return screen<HudLogic>('hud', { selected });
}

// ---- hotbar input

export function hotbarSlotFromKey(code: string, key?: string): number | null {
  return screen<number | null>('hotbarSlotFromKey', { code, key });
}

export function hotbarWheelDelta(deltaY: number): number {
  return screen<number>('hotbarWheelDelta', { deltaY });
}

export function cycleHotbarSlot(current: number, delta: number): number {
  return screen<number>('cycleHotbarSlot', { current, delta });
}

export function selectHotbarSlot(index: number): number {
  return screen<number>('selectHotbarSlot', { index });
}

// ---- dialogue typewriter

export type DialogueExpressionName = 'neutral' | 'happy' | 'surprised' | 'sad';

export function dialogueExpression(value: string | undefined): DialogueExpressionName {
  return screen<DialogueExpressionName>('dialogueExpression', { value });
}

export function dialogueCharsForElapsed(elapsedMs: number): number {
  return screen<number>('dialogueCharsForElapsed', { elapsedMs });
}

export function revealedDialogueText(line: string, typed: number, reducedMotion: boolean): string {
  return screen<string>('revealedDialogueText', { line, typed, reducedMotion });
}

export function dialogueOptionLabel(index: number, label: string): string {
  return screen<string>('dialogueOptionLabel', { index, label });
}

export function dialoguePressResult(
  revealed: number,
  lineLength: number,
  hasOptions: boolean,
): { typed: number; continue: boolean } {
  return screen('dialoguePressResult', { revealed, lineLength, hasOptions });
}

export function nextTypedCount(current: number, elapsedCount: number, lineLength: number): number {
  return screen<number>('nextTypedCount', { current, elapsedCount, lineLength });
}
