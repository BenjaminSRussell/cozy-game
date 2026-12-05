/** FALLBACK for wasm dispatcher module `ui`: the original lighting / seasonal-audio / shipping / crafting-filter helpers. */
import { LightingSystem, PLACED_LIGHT_RADIUS, placedLightSources } from './legacy/src/engine/LightingSystem';
import { canonicalSeason, isCricketHour, isPlayerIndoors, isRainyWeather } from './legacy/src/systems/SeasonalAudioSystem';
import * as ship from './legacy/src/components/shippingSummary';
import { filterCraftingRecipesByLevel, recipesAvailableLabel } from './legacy/src/components/craftingRecipeFilter';

type Args = any;

function num(args: Args, key: string): number {
  const v = args?.[key];
  if (v === null) return NaN;
  if (typeof v !== 'number') throw new Error(v === undefined ? `missing number argument ${key}` : `argument ${key} is not a number`);
  return v;
}

function text(args: Args, key: string): string {
  const v = args?.[key];
  if (typeof v !== 'string') throw new Error(`missing string argument ${key}`);
  return v;
}

export function uiCall(func: string, args: Args): unknown {
  switch (func) {
    case 'ambientColor':
      return LightingSystem.getAmbientColor(num(args, 'minutes'));
    case 'placedLightSources':
      return placedLightSources(args?.world ?? null);
    case 'placedLightRadius': {
      const radius = PLACED_LIGHT_RADIUS[args?.kind as keyof typeof PLACED_LIGHT_RADIUS];
      if (radius === undefined) throw new Error('bad kind: unknown variant');
      return radius;
    }
    case 'canonicalSeason':
      return canonicalSeason(text(args, 'season'));
    case 'isCricketHour':
      return isCricketHour(num(args, 'hour'));
    case 'isRainyWeather':
      return isRainyWeather(text(args, 'weather'));
    case 'isPlayerIndoors':
      return isPlayerIndoors(args?.position, args?.buildings ?? null);
    case 'normalizeDayTime':
      return ship.normalizeDayTime(num(args, 'dayTime'));
    case 'isEndOfDay':
      return ship.isEndOfDay(num(args, 'dayTime'));
    case 'minutesUntilNextSunrise':
      return ship.minutesUntilNextSunrise(num(args, 'dayTime'));
    case 'shipmentGoldTotal':
      return ship.shipmentGoldTotal(args?.rows ?? []);
    case 'formatShipmentGold':
      return ship.formatShipmentGold(num(args, 'gold'));
    case 'shippingSummaryView':
      return ship.shippingSummaryView(args?.rows ?? []);
    case 'shippingTotalLabel':
      return ship.shippingTotalLabel(args?.rows ?? []);
    case 'nextRollingTotal':
      return ship.nextRollingTotal(num(args, 'current'), num(args, 'target'), args?.reducedMotion === true);
    case 'filterCraftingRecipesByLevel':
      return filterCraftingRecipesByLevel(args?.recipes ?? [], typeof args?.playerLevel === 'number' ? args.playerLevel : null);
    case 'recipesAvailableLabel':
      return recipesAvailableLabel(num(args, 'count'));
    default:
      throw new Error(`unknown function ui.${func}`);
  }
}
