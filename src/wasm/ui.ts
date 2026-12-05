/**
 * Typed wrappers over the Rust `ui` dispatcher module: lighting tint, placed lights, indoor test,
 * season/weather classification, shipping summary and crafting recipe filter.
 */
import type { CraftingRecipe, ShippedTodayEntry } from '../types/game';
import { call } from './index';

// ---- lighting (crates/cozy-core/src/lighting_system.rs)

export interface AmbientColor {
  r: number;
  g: number;
  b: number;
  a: number;
  css: string;
}

export type PlacedLightKind = 'lantern' | 'torch' | 'lamp';

export interface PlacedLightSource {
  kind: PlacedLightKind;
  radius: number;
  gridX: number;
  gridY: number;
  gridZ: number;
}

interface LightPlacement {
  type?: string;
  spriteId?: string;
  position?: { x: number; y: number; z?: number };
}

export interface LightPlacementWorld {
  buildings?: readonly LightPlacement[];
  homeBuildings?: readonly LightPlacement[];
}

/** Four-stage day/night canvas tint for in-game minutes since midnight. */
export function getAmbientColor(inGameMinutes: number): AmbientColor {
  return call<AmbientColor>('ui', 'ambientColor', { minutes: inGameMinutes });
}

export function placedLightRadius(kind: PlacedLightKind): number {
  return call<number>('ui', 'placedLightRadius', { kind });
}

/** Lanterns, torches, and lamps already placed on the farm. Only the fields the core reads are sent. */
export function placedLightSources(world: LightPlacementWorld | null | undefined): PlacedLightSource[] {
  if (!world) return [];
  const slim = (list?: readonly LightPlacement[]) =>
    list?.map((p) => ({ type: p.type, spriteId: p.spriteId, position: p.position }));
  return call<PlacedLightSource[]>('ui', 'placedLightSources', {
    world: { buildings: slim(world.buildings), homeBuildings: slim(world.homeBuildings) },
  });
}

// ---- seasonal audio classification (crates/cozy-core/src/seasonal_audio_system.rs)

export type BgmSeason = 'spring' | 'summer' | 'autumn' | 'winter';

export function canonicalSeason(season: string): BgmSeason {
  return call<BgmSeason>('ui', 'canonicalSeason', { season });
}

export function isCricketHour(hour: number): boolean {
  return call<boolean>('ui', 'isCricketHour', { hour: Number.isFinite(hour) ? hour : null });
}

export function isRainyWeather(weather: string): boolean {
  return call<boolean>('ui', 'isRainyWeather', { weather });
}

interface StructureFootprint {
  position: { x: number; y: number };
  dimensions?: { x: number; y: number } | null;
  size?: { x: number; y: number } | null;
}

export function isPlayerIndoors(
  position: { x: number; y: number },
  buildings: readonly StructureFootprint[] | null | undefined,
): boolean {
  if (!buildings) return false;
  return call<boolean>('ui', 'isPlayerIndoors', {
    position: { x: position.x, y: position.y },
    buildings: buildings.map((b) => ({ position: b.position, dimensions: b.dimensions, size: b.size })),
  });
}

// ---- shipping summary (crates/cozy-core/src/shipping_summary.rs)

export const SUNRISE_MINUTE = 360;
export const DAY_MINUTES = 1440;
export const END_OF_DAY_MINUTE = 23 * 60;
export const EMPTY_SHIPMENT_TALLY = 'Nothing shipped today.';

export interface ShippingSummaryLine {
  name: string;
  quantity: number;
  gold: number;
  label: string;
}

export interface ShippingSummaryView {
  lines: ShippingSummaryLine[];
  total: number;
  empty: boolean;
}

type Rows = readonly ShippedTodayEntry[] | null | undefined;

// JSON has no NaN: non-finite numbers cross the boundary as null and the core treats them as 0/non-finite.
const finiteOrNull = (n: number): number | null => (Number.isFinite(n) ? n : null);

export function normalizeDayTime(dayTime: number): number {
  return call<number>('ui', 'normalizeDayTime', { dayTime: finiteOrNull(dayTime) });
}

export function isEndOfDay(dayTime: number): boolean {
  return call<boolean>('ui', 'isEndOfDay', { dayTime: finiteOrNull(dayTime) });
}

export function minutesUntilNextSunrise(dayTime: number): number {
  return call<number>('ui', 'minutesUntilNextSunrise', { dayTime: finiteOrNull(dayTime) });
}

export function continueEndOfDay(dayTime: number, advanceTime: (minutes: number) => void): void {
  advanceTime(minutesUntilNextSunrise(dayTime));
}

export function shipmentGoldTotal(rows: Rows): number {
  return call<number>('ui', 'shipmentGoldTotal', { rows: rows ?? [] });
}

export function formatShipmentGold(gold: number): string {
  return call<string>('ui', 'formatShipmentGold', { gold: finiteOrNull(gold) });
}

export function shippingSummaryView(rows: Rows): ShippingSummaryView {
  return call<ShippingSummaryView>('ui', 'shippingSummaryView', { rows: rows ?? [] });
}

export function shippingTotalLabel(rows: Rows): string {
  return call<string>('ui', 'shippingTotalLabel', { rows: rows ?? [] });
}

/** One step of the rolling total. Reduced motion jumps straight to the final number. */
export function nextRollingTotal(current: number, target: number, reducedMotion: boolean): number {
  if (!Number.isFinite(target)) return target;
  return call<number>('ui', 'nextRollingTotal', {
    current: finiteOrNull(current),
    target,
    reducedMotion,
  });
}

// ---- crafting menu (crates/cozy-core/src/crafting_recipe_filter.rs)

export function filterCraftingRecipesByLevel(
  recipes: readonly CraftingRecipe[],
  playerLevel: number | null | undefined,
): CraftingRecipe[] {
  return call<CraftingRecipe[]>('ui', 'filterCraftingRecipesByLevel', { recipes, playerLevel: playerLevel ?? null });
}

export function recipesAvailableLabel(count: number): string {
  return call<string>('ui', 'recipesAvailableLabel', { count });
}
