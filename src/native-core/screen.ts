/**
 * FALLBACK for wasm dispatcher module `screen`: movement physics, stamina / clock / hotbar views, footstep
 * surface and the dialogue typewriter, from the ORIGINAL IsometricGameScreen / AudioManager / dialogueScript
 * helpers. The per-frame calls read the world that lives in the store, like the Rust core does.
 */
import * as S from './legacy/src/components/IsometricGameScreen';
import * as D from './legacy/src/components/dialogueScript';
import { footstepSurfaceAt } from './legacy/src/systems/AudioManager';
import { theme } from './legacy/src/styles/theme';

type Args = any;

const colors = theme.colors as Record<string, string>;
const keyOfColor = (c: string): string => Object.keys(colors).find((k) => colors[k] === c) ?? c;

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

/** `Date.now`-free, world-reading entry point. `world` is the live legacy world (or null). */
export function screenCall(world: any, func: string, args: Args): unknown {
  switch (func) {
    case 'moveTick': {
      if (!world) throw new Error('no game world');
      const velocity = { vx: args.velocity.vx, vy: args.velocity.vy, exhausted: args.velocity.exhausted === true };
      const pos = { x: args.position.x, y: args.position.y, z: args.position.z };
      const idle = { vx: velocity.vx, vy: velocity.vy, x: pos.x, y: pos.y, z: pos.z, moved: false, traveled: 0 };
      if (!(args.dt > 0)) return idle;
      const dt = Math.min(args.dt, 0.1);
      const kv = S.movementInputVector(args.keys);
      const { inputX, inputY } = S.locomotionInput(kv.inputX, kv.inputY, args.stick);
      S.stepPlayerVelocity(velocity, inputX, inputY);
      S.settleStoppedVelocity(velocity, inputX !== 0 || inputY !== 0);
      const out = { ...idle, vx: velocity.vx, vy: velocity.vy };
      if (velocity.vx !== 0 || velocity.vy !== 0) {
        const bounds = { minX: 0, minY: 0, maxX: world.mapSize.x, maxY: world.mapSize.y };
        const next = S.nextPlayerPosition(pos, velocity, dt, S.movementBlocks(world), bounds);
        if (next.x !== pos.x || next.y !== pos.y) {
          out.x = next.x;
          out.y = next.y;
          out.moved = true;
          out.traveled = Math.hypot(next.x - pos.x, next.y - pos.y);
        }
      }
      return out;
    }
    case 'footstepSurface': {
      if (!world) throw new Error('no game world');
      return footstepSurfaceAt({
        x: num(args, 'x'),
        y: num(args, 'y'),
        weather: world.currentWeather,
        roads: world.roads,
        plots: world.farmPlots,
        buildings: [...(world.buildings ?? []), ...(world.homeBuildings ?? [])],
      });
    }
    case 'hud': {
      if (!world) throw new Error('no game world');
      const player = world.player;
      const stamina = S.staminaGaugeView(player.stamina, player.maxStamina);
      const clock = S.clockHudView({
        season: world.season,
        dayTime: world.dayTime,
        day: world.totalDaysPlayed,
        coins: player.coins,
      });
      const layout = S.hotbarLayout(S.hotbarItemsFromPlayer(player), typeof args?.selected === 'number' ? args.selected : 0);
      return {
        stamina: {
          fillPercent: stamina.fillPercent,
          fillHeight: stamina.fillHeight,
          colorKey: keyOfColor(stamina.color),
          pulse: stamina.pulse,
          label: stamina.label,
        },
        clock: { ...clock, seasonBadge: clock.seasonBadge ?? null },
        hotbar: layout.slots.map((s) => ({
          index: s.index,
          keyLabel: s.keyLabel,
          empty: s.empty,
          selected: s.selected,
          icon: s.icon,
          quantityLabel: s.quantityLabel,
          meter: s.meter && { kind: s.meter.kind, percent: s.meter.percent, width: s.meter.width, colorKey: keyOfColor(s.meter.color) },
          accessibilityLabel: s.accessibilityLabel,
        })),
      };
    }
    case 'hotbarSlotFromKey':
      return S.hotbarSlotFromKey(text(args, 'code'), typeof args?.key === 'string' ? args.key : undefined);
    case 'selectHotbarSlot':
      return S.selectHotbarSlot(num(args, 'index'));
    case 'hotbarWheelDelta':
      return S.hotbarWheelDelta(num(args, 'deltaY'));
    case 'cycleHotbarSlot':
      return S.cycleHotbarSlot(num(args, 'current'), num(args, 'delta'));
    case 'dialogueExpression':
      return D.dialogueExpression(typeof args?.value === 'string' ? (args.value as D.DialogueExpression) : undefined);
    case 'dialogueCharsForElapsed':
      return D.dialogueCharsForElapsed(num(args, 'elapsedMs'));
    case 'revealedDialogueText':
      return D.revealedDialogueText(text(args, 'line'), num(args, 'typed'), args?.reducedMotion === true);
    case 'dialogueOptionLabel':
      return D.dialogueOptionLabel(num(args, 'index'), text(args, 'label'));
    case 'dialoguePressResult':
      return D.dialoguePressResult(num(args, 'revealed'), num(args, 'lineLength'), args?.hasOptions === true);
    case 'nextTypedCount':
      return D.nextTypedCount(num(args, 'current'), num(args, 'elapsedCount'), num(args, 'lineLength'));
    default:
      throw new Error(`unknown function screen.${func}`);
  }
}
