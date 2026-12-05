/**
 * 2.5D Isometric Game Screen with Voxel Rendering
 * 
 * Beautiful isometric 3D view for your cozy farming game
 */

import React, { useEffect, useRef, useState } from 'react';
import { View, Text, StyleSheet, TouchableOpacity, Dimensions, Alert } from 'react-native';
import { useGameStore } from '../store/gameStore';
import { CropStage, ToolType } from '../types/game';
import {
  EXHAUSTED_MESSAGE,
  IsometricRenderer,
  playerIsExhausted,
} from '../rendering/IsometricRenderer';
import { TextureManager } from '../rendering/TextureManager';
import { AssetManager } from '../systems/AssetManager';
import { CraftingMenu } from './CraftingMenu';
import { theme } from '../styles/theme';
import { CozyIconButton } from './CozyIconButton';
import { ShippingSummaryModal, useEndOfDayShipping } from './ShippingSummaryModal';
import { DialogueBox, type DialogueRequest } from './DialogueBox';
import { clearNotificationTimer, scheduleNotificationHide, type NotificationTimerId } from './notificationTimer';
import { AudioManager } from '../systems/AudioManager';
import {
  cycleHotbarSlot,
  footstepSurface,
  hotbarSlotFromKey,
  hotbarWheelDelta,
  hud as screenHud,
  moveTick,
  selectHotbarSlot,
  type HotbarSlotLogic,
  type MovementKeyState,
  type PlayerVelocity,
  type StaminaGaugeLogic,
} from '../wasm/screen';
import { isPlayerIndoors, SeasonalAudioSystem } from '../systems/SeasonalAudioSystem';

export {
  EXHAUSTED_MESSAGE,
  playerIsExhausted,
  sweatCue,
  SWEAT_EMOJI,
  SWEAT_INTERVAL_MS,
  SWEAT_RISE_PX,
  sweatScreenY,
} from '../rendering/IsometricRenderer';

const SCREEN_WIDTH = Dimensions.get('window').width;

/** KeyboardEvent.code values for walk input. Arrows move the player; on-screen buttons still pan the camera. */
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
export type { MovementKeyState, PlayerVelocity };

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

/** Rust decides fill, colour band, pulse and label (`screen_logic::stamina_gauge_view`); this adds size and theme. */
export function staminaGaugeFromLogic(logic: StaminaGaugeLogic): StaminaGaugeView {
  return {
    width: STAMINA_GAUGE_WIDTH,
    height: STAMINA_GAUGE_HEIGHT,
    borderRadius: STAMINA_GAUGE_RADIUS,
    fillPercent: logic.fillPercent,
    fillHeight: logic.fillHeight,
    color: theme.colors[logic.colorKey],
    pulse: logic.pulse,
    pulseClass: logic.pulse ? STAMINA_PULSE_CLASS : '',
    pulseStyle: logic.pulse ? { animation: STAMINA_PULSE_ANIMATION } : {},
    label: logic.label,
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

/** Rust decides icons, labels, meters and selection (`screen_logic::hotbar_layout`); this adds size and theme. */
export function hotbarLayoutFromLogic(slots: readonly HotbarSlotLogic[]): HotbarLayout {
  return {
    slotCount: HOTBAR_SLOT_COUNT,
    slotSize: HOTBAR_SLOT_SIZE,
    gap: HOTBAR_SLOT_GAP,
    anchor: 'bottom',
    selectedBorder: HOTBAR_SELECTED_BORDER,
    slots: slots.map((slot): HotbarSlotView => ({
      index: slot.index,
      keyLabel: slot.keyLabel,
      size: HOTBAR_SLOT_SIZE,
      empty: slot.empty,
      selected: slot.selected,
      borderColor: slot.selected ? HOTBAR_SELECTED_BORDER : theme.colors.glassBorder,
      icon: slot.icon,
      quantityLabel: slot.quantityLabel,
      quantityCorner: 'bottom-right',
      meter: slot.meter
        ? { kind: slot.meter.kind, percent: slot.meter.percent, width: slot.meter.width, color: theme.colors[slot.meter.colorKey] }
        : null,
      accessibilityLabel: slot.accessibilityLabel,
    })),
  };
}

/** Buttons keep their own presses. A touch on the canvas or empty left half still drives the stick. */
export function isJoystickIgnoredTarget(target: EventTarget | null): boolean {
  if (typeof Element === 'undefined') return false;
  const element = target instanceof Element
    ? target
    : typeof Node !== 'undefined' && target instanceof Node
      ? target.parentElement
      : null;
  if (!element) return false;
  return Boolean(element.closest('button, a, input, textarea, select, [role="button"]'));
}

type JoystickTouchHandlers = {
  onTouchStart?: (event: JoystickTouchEvent) => void;
  onTouchMove?: (event: JoystickTouchEvent) => void;
  onTouchEnd?: (event: JoystickTouchEvent) => void;
  onTouchCancel?: (event: JoystickTouchEvent) => void;
};

const JoystickTouchRoot = View as React.ComponentType<
  Omit<React.ComponentProps<typeof View>, 'onTouchStart' | 'onTouchMove' | 'onTouchEnd' | 'onTouchCancel'>
  & JoystickTouchHandlers
>;

function isTypingTarget(target: EventTarget | null): boolean {
  if (typeof HTMLElement === 'undefined' || !(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || target.isContentEditable;
}

interface IsometricGameScreenProps {
  onSave: () => void;
  /** Active line. Nothing is drawn when this is omitted. */
  dialogue?: DialogueRequest | null;
}

export const IsometricGameScreen: React.FC<IsometricGameScreenProps> = ({ onSave, dialogue = null }) => {
  const {
    world, plantCrop, harvestCrop, waterCrop, createFarmPlot, addCoins, addExperience,
    placeBuilding, createOreDeposit, mineOre, harvestWood,
    buildRoad, upgradeRoad, spawnVehicle, mountVehicle, dismountVehicle, movePlayer, applyFertilizer,
    advanceTime,
  } = useGameStore();
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const rendererRef = useRef<IsometricRenderer | null>(null);
  const joystickRef = useRef<JoystickAxes>({ dx: 0, dy: 0 });
  const joystickGestureRef = useRef<JoystickGesture>(idleJoystickGesture());
  const joystickRingRef = useRef<HTMLDivElement>(null);
  const joystickNubRef = useRef<HTMLDivElement>(null);
  /** Ghost click after a drag is ignored until this time. A missing click must not swallow the next tap. */
  const suppressClickUntilRef = useRef(0);
  const [selectedAction, setSelectedAction] = useState<'plant' | 'water' | 'harvest' | 'build' | 'mine' | 'build_road' | 'spawn_vehicle' | 'fertilize' | null>(null);
  const [selectedCropType, setSelectedCropType] = useState<'wheat' | 'carrot' | 'tomato' | 'apple'>('wheat');
  const [selectedFertilizerType, setSelectedFertilizerType] = useState<'speed' | 'quality' | 'water'>('speed');
  const [selectedBuildingType, setSelectedBuildingType] = useState<'barn' | 'shed' | 'house'>('barn');
  const [selectedRoadType, setSelectedRoadType] = useState<'gravel' | 'paved'>('gravel');
  const [selectedVehicleType, setSelectedVehicleType] = useState<'tractor' | 'truck'>('tractor');
  const [notification, setNotification] = useState('');
  const notificationTimerRef = useRef<NotificationTimerId>(null);
  const [cameraOffset, setCameraOffset] = useState({ x: 0, y: 0 });
  const [showCrafting, setShowCrafting] = useState(false);
  const showCraftingRef = useRef(false);
  showCraftingRef.current = showCrafting;
  const [soundMuted, setSoundMuted] = useState(false);
  const seasonalRef = useRef<SeasonalAudioSystem | null>(null);
  const waterStopRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const [selectedHotbarSlot, setSelectedHotbarSlot] = useState(0);

  const seasonalAudio = () => {
    if (!seasonalRef.current) seasonalRef.current = new SeasonalAudioSystem();
    return seasonalRef.current;
  };

  const toggleMute = () => {
    const seasonal = seasonalAudio();
    const audio = AudioManager.getInstance();
    const next = !soundMuted;
    if (next) {
      seasonal.mute();
      audio.muteAll();
    } else {
      seasonal.unmute();
      audio.unmuteAll();
    }
    setSoundMuted(next);
  };

  const startWaterSplash = () => {
    const audio = AudioManager.getInstance();
    audio.startWaterLoop();
    if (waterStopRef.current) clearTimeout(waterStopRef.current);
    waterStopRef.current = setTimeout(() => {
      audio.stopWaterLoop();
      waterStopRef.current = null;
    }, 700);
  };

  const toggleAction = (
    action: 'plant' | 'water' | 'harvest' | 'build' | 'mine' | 'build_road' | 'spawn_vehicle' | 'fertilize',
  ) => {
    AudioManager.getInstance().playMenuClick();
    setSelectedAction((current) => (current === action ? null : action));
  };

  const showNotification = (msg: string, durationMs = 2000) => {
    setNotification(msg);
    notificationTimerRef.current = scheduleNotificationHide(
      notificationTimerRef.current,
      () => setNotification(''),
      durationMs,
    );
  };

  const refuseExhausted = (): boolean => {
    const player = useGameStore.getState().world?.player;
    if (!player || !playerIsExhausted(player)) return false;
    showNotification(EXHAUSTED_MESSAGE);
    useGameStore.getState().syncExhaustion();
    return true;
  };

  useEffect(() => {
    return () => {
      clearNotificationTimer(notificationTimerRef.current);
    };
  }, []);

  // Held WASD / arrow keys, plus the floating stick. Velocity lerps each frame; collision is checked before movePlayer.
  useEffect(() => {
    if (typeof window === 'undefined') return;

    const keys = emptyMovementKeys();
    const motion: PlayerVelocity = { vx: 0, vy: 0 };
    let frameId = 0;
    let lastTimestamp = 0;
    const seasonal = seasonalAudio();
    let stepCarry = 0;
    const resumeAudio = () => {
      seasonal.resume();
      AudioManager.getInstance().resumePlayback();
    };

    const blockScrollWhileDragging = (event: TouchEvent) => {
      if (!joystickGestureRef.current.dragged) return;
      if (event.cancelable) event.preventDefault();
    };

    const onKeyDown = (event: KeyboardEvent) => {
      if (isTypingTarget(event.target)) return;
      if (!applyMovementKey(keys, event.code, true)) return;
      event.preventDefault();
    };
    const onKeyUp = (event: KeyboardEvent) => {
      if (!applyMovementKey(keys, event.code, false)) return;
      event.preventDefault();
    };
    const onBlur = () => {
      for (const code of MOVEMENT_KEY_CODES) keys[code] = false;
      joystickRef.current = { dx: 0, dy: 0 };
      joystickGestureRef.current = idleJoystickGesture();
      if (joystickRingRef.current && joystickNubRef.current) {
        applyJoystickPlacement(
          joystickRingRef.current,
          joystickNubRef.current,
          joystickGestureRef.current,
        );
      }
    };

    const tick = (timestamp: number) => {
      // Raw frame seconds; the Rust core caps a late frame.
      const dt = lastTimestamp === 0 ? 0 : (timestamp - lastTimestamp) / 1000;
      lastTimestamp = timestamp;

      const state = useGameStore.getState();
      const world = state.world;
      if (world) {
        const indoors = showCraftingRef.current || isPlayerIndoors(world.player.position, [
          ...(world.buildings ?? []),
          ...(world.homeBuildings ?? []),
        ]);
        seasonal.update({
          season: world.season,
          weather: world.currentWeather,
          hour: world.dayTime / 60,
          indoors,
        });

        if (dt > 0) {
          const player = world.player;
          motion.exhausted = playerIsExhausted(player);
          const step = moveTick({
            velocity: motion,
            keys,
            stick: joystickRef.current,
            position: player.position,
            dt,
          });
          motion.vx = step.vx;
          motion.vy = step.vy;

          if (step.moved) {
            state.movePlayer({ x: step.x, y: step.y, z: step.z });
            if (player.mountedVehicleId) {
              stepCarry = 0;
            } else {
              stepCarry += step.traveled;
              if (stepCarry >= 1.1) {
                stepCarry = 0;
                AudioManager.getInstance().playFootstep(footstepSurface(step.x, step.y));
              }
            }
          }
        }
      }

      // Redraw while exhausted so the sweat bubble keeps floating between moves.
      if (world && playerIsExhausted(world.player)) {
        state.syncExhaustion();
        const latest = useGameStore.getState().world;
        if (latest) rendererRef.current?.render(latest);
      }

      frameId = window.requestAnimationFrame(tick);
    };

    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('keyup', onKeyUp);
    window.addEventListener('blur', onBlur);
    window.addEventListener('pointerdown', resumeAudio);
    window.addEventListener('touchmove', blockScrollWhileDragging, { passive: false });
    frameId = window.requestAnimationFrame(tick);

    return () => {
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('keyup', onKeyUp);
      window.removeEventListener('blur', onBlur);
      window.removeEventListener('pointerdown', resumeAudio);
      window.removeEventListener('touchmove', blockScrollWhileDragging);
      window.cancelAnimationFrame(frameId);
      if (waterStopRef.current) {
        clearTimeout(waterStopRef.current);
        waterStopRef.current = null;
      }
      AudioManager.getInstance().stopWaterLoop();
      seasonal.stop();
    };
  }, []);

  // 1–0 selects a slot. The wheel moves one slot and wraps. Walk keys stay in the effect above.
  useEffect(() => {
    if (typeof window === 'undefined') return;

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || event.altKey) return;
      if (isTypingTarget(event.target)) return;
      const slot = hotbarSlotFromKey(event.code, event.key);
      if (slot === null) return;
      event.preventDefault();
      setSelectedHotbarSlot(slot);
    };

    const onWheel = (event: WheelEvent) => {
      if (isTypingTarget(event.target)) return;
      const delta = hotbarWheelDelta(event.deltaY);
      if (delta === 0) return;
      setSelectedHotbarSlot((current) => cycleHotbarSlot(current, delta));
    };

    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('wheel', onWheel, { passive: true });
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('wheel', onWheel);
    };
  }, []);

  const CROP_TYPES = {
    wheat: { name: 'Wheat', emoji: '🌾', growthDays: 3, sellValue: 50, color: '#DAA520' },
    carrot: { name: 'Carrot', emoji: '🥕', growthDays: 2, sellValue: 40, color: '#FF8C00' },
    tomato: { name: 'Tomato', emoji: '🍅', growthDays: 4, sellValue: 60, color: '#DC143C' },
    apple: { name: 'Apple Tree', emoji: '🍎', growthDays: 5, sellValue: 100, color: '#D32F2F' },
  };

  const BUILDING_TYPES = {
    barn: { name: 'Barn', emoji: '🪜', cost: 200, color: '#8B4513' },
    shed: { name: 'Shed', emoji: '🏠', cost: 150, color: '#8B6914' },
    house: { name: 'House', emoji: '🏡', cost: 300, color: '#DEB887' },
  };

  const FERTILIZER_TYPES = {
    speed: { name: 'Speed-Grow', emoji: '⚡', description: '50% faster growth' },
    quality: { name: 'Quality', emoji: '⭐', description: 'Better crops' },
    water: { name: 'Retaining Soil', emoji: '💧', description: '50% less water' },
  };

  // Initialize isometric renderer and load assets
  useEffect(() => {
    const initializeGame = async () => {
      if (canvasRef.current && !rendererRef.current) {
        // Initialize renderer
        const renderer = new IsometricRenderer(canvasRef.current);
        rendererRef.current = renderer;

        // Initialize AssetManager to get all registered assets
        const assetManager = new AssetManager();
        const allAssets = assetManager.getAllAssets();

        // Filter for assets we want to preload
        const assetsToLoad = allAssets.filter(a =>
          ['tile', 'building', 'crop', 'decoration', 'vehicle'].includes(a.category)
        );

        const tm = TextureManager.getInstance();

        // Map to texture configs
        const textureConfigs = assetsToLoad.map(a => ({
          id: a.id,
          path: a.path as string,
        }));

        await tm.preloadTextures(textureConfigs);
        console.log(`Assets loaded! (${assetsToLoad.length} assets)`);
      }
    };

    initializeGame();
  }, []);

  // Render game world
  useEffect(() => {
    if (rendererRef.current && world) {
      rendererRef.current.render(world);
    }
  }, [world, cameraOffset]);

  const publishJoystick = (gesture: JoystickGesture) => {
    joystickGestureRef.current = gesture;
    joystickRef.current = { dx: gesture.dx, dy: gesture.dy };
    if (joystickRingRef.current && joystickNubRef.current) {
      applyJoystickPlacement(joystickRingRef.current, joystickNubRef.current, gesture);
    }
  };

  const onJoystickTouchStart = (event: JoystickTouchEvent) => {
    if (showCrafting) return;
    if (isJoystickIgnoredTarget(event.target ?? null)) return;
    const touch = joystickPointFromEvent(event, 'touches');
    if (!touch) return;
    const screenWidth = typeof window !== 'undefined' ? window.innerWidth : SCREEN_WIDTH;
    const next = joystickTouchStart(joystickGestureRef.current, touch, screenWidth);
    if (next === joystickGestureRef.current) return;
    publishJoystick(next);
  };

  const onJoystickTouchMove = (event: JoystickTouchEvent) => {
    const gesture = joystickGestureRef.current;
    if (gesture.activeId === null) return;
    const touch = joystickPointFromEvent(event, 'touches', gesture.activeId);
    if (!touch) return;
    publishJoystick(joystickTouchMove(gesture, touch));
  };

  const onJoystickTouchEnd = (event: JoystickTouchEvent) => {
    const gesture = joystickGestureRef.current;
    if (gesture.activeId === null) return;
    const touch = joystickPointFromEvent(event, 'changedTouches', gesture.activeId);
    if (!touch) return;
    if (gesture.dragged) suppressClickUntilRef.current = Date.now() + 400;
    publishJoystick(joystickTouchEnd(gesture, touch.identifier));
  };

  // Handle canvas click for voxel interaction
  const handleCanvasClick = (event: React.MouseEvent<HTMLCanvasElement>) => {
    if (Date.now() < suppressClickUntilRef.current) {
      suppressClickUntilRef.current = 0;
      return;
    }
    if (!rendererRef.current || !world) return;

    const canvas = canvasRef.current!;
    const rect = canvas.getBoundingClientRect();
    const x = event.clientX - rect.left;
    const y = event.clientY - rect.top;

    const voxel = rendererRef.current.screenToVoxel(x, y);
    if (!voxel) return;

    // Find if there's a farm plot at this position
    const plot = world.farmPlots.find(p =>
      Math.floor(p.position.x) === voxel.x && Math.floor(p.position.y) === voxel.y
    );

    // Find vehicle
    const vehicle = world.vehicles.find(v =>
      Math.floor(v.position.x) === voxel.x && Math.floor(v.position.y) === voxel.y
    );

    const tree = world.woodSources?.find((source) =>
      Math.floor(source.position.x) === voxel.x && Math.floor(source.position.y) === voxel.y
    );
    if (tree && tree.health >= 50) {
      if (!checkTool(ToolType.AXE)) return;
      harvestWood(tree.id);
      const audio = AudioManager.getInstance();
      audio.playChopSound();
      audio.playPickupChime();
      return;
    }

    if (vehicle) {
      if (world.player.mountedVehicleId === vehicle.id) {
        dismountVehicle();
        setNotification('🚶 Dismounted');
      } else {
        mountVehicle(vehicle.id);
        setNotification(`🚜 Mounted ${vehicle.type}!`);
      }
      return;
    }

    if (plot) {
      handlePlotInteraction(plot);
    } else {
      handleEmptyVoxel(voxel);
    }
  };

  // Check tool availability
  const checkTool = (type: ToolType): boolean => {
    if (!world) return false;
    const tool = world.player.tools[type];
    if (!tool) {
      showNotification(`❌ No ${type} equipped!`);
      return false;
    }
    if (tool.durability <= 0) {
      showNotification(`❌ ${tool.name} is broken!`);
      return false;
    }
    return true;
  };

  const handlePlotInteraction = (plot: any) => {
    if (selectedAction === 'plant' && !plot.crop) {
      plantCrop(plot.id, selectedCropType);
      const cropInfo = CROP_TYPES[selectedCropType];
      showNotification(`🌱 Planted ${cropInfo.name}!`);
      addExperience(10);
      setSelectedAction(null);
    } else if (selectedAction === 'water' && plot.crop) {
      if (refuseExhausted()) return;
      if (!checkTool(ToolType.WATERING_CAN)) return;
      waterCrop(plot.id);
      startWaterSplash();
      showNotification('💧 Watered crop!');
      addExperience(5);
      setSelectedAction(null);
    } else if (selectedAction === 'harvest' && plot.crop && plot.crop.stage === CropStage.HARVESTABLE) {
      const cropInfo = CROP_TYPES[selectedCropType];
      harvestCrop(plot.id);
      const audio = AudioManager.getInstance();
      audio.playScytheSound();
      audio.playHarvestPop();
      audio.playPickupChime();
      audio.playRegisterRattle();
      addCoins(cropInfo.sellValue);
      addExperience(25);
      showNotification(`🌾 Harvested ${plot.crop.type}! +${cropInfo.sellValue} coins!`);
      setSelectedAction(null);
    } else if (selectedAction === 'fertilize' && plot.tilled) {
      if (plot.fertilizerType) {
        showNotification('❌ Fertilizer already applied!');
        return;
      }

      // Find fertilizer in inventory
      const fertilizerItem = world?.player.inventory.find(i =>
        i.name.toLowerCase().includes(selectedFertilizerType) ||
        i.id.includes(selectedFertilizerType)
      );

      if (!fertilizerItem) {
        showNotification(`❌ No ${selectedFertilizerType} fertilizer!`);
        return;
      }

      applyFertilizer(
        { x: Math.floor(plot.position.x), y: Math.floor(plot.position.y) },
        selectedFertilizerType,
      );
      showNotification(`🩹 Applied ${selectedFertilizerType} fertilizer!`);
      setSelectedAction(null);
    } else if (plot.crop) {
      // Show crop info
      Alert.alert(
        'Crop Info',
        `Type: ${plot.crop.type}\nStage: ${CropStage[plot.crop.stage]}\nHealth: ${Math.round(plot.crop.health)}%\nWater: ${Math.round(plot.crop.waterLevel)}%`,
        [{ text: 'OK' }]
      );
    }
  };

  const handleEmptyVoxel = (voxel: { x: number; y: number }) => {
    if (selectedAction === 'build_road' && world) {
      const existingRoad = world.roads.find(r =>
        Math.floor(r.position.x) === voxel.x && Math.floor(r.position.y) === voxel.y
      );

      if (existingRoad) {
        upgradeRoad({ x: voxel.x, y: voxel.y });
        showNotification('✨ Road Upgraded!');
      } else {
        buildRoad({ x: voxel.x, y: voxel.y }, selectedRoadType, 1);
        showNotification(`🛣️ Built ${selectedRoadType} road!`);
        addExperience(5);
      }
      // Don't clear selectedAction so user can build multiple roads
    }
    else if (selectedAction === 'spawn_vehicle') {
      const cost = selectedVehicleType === 'tractor' ? 500 : 800;
      if (world && world.player.coins >= cost) {
        spawnVehicle(selectedVehicleType, { x: voxel.x, y: voxel.y, z: 0 });
        addCoins(-cost);
        AudioManager.getInstance().playRegisterRattle();
        setNotification(`🚜 Purchased ${selectedVehicleType}!`);
        setSelectedAction(null);
      } else {
        setNotification(`❌ Need ${cost} coins!`);
      }
    } else if (selectedAction === 'build') {
      const buildingInfo = BUILDING_TYPES[selectedBuildingType];
      if (world && world.player.coins < buildingInfo.cost) {
        showNotification(`❌ Not enough coins! Need ${buildingInfo.cost}`);
        return;
      }

      const newBuilding = {
        id: `building_${Date.now()}`,
        type: selectedBuildingType,
        position: { x: voxel.x, y: voxel.y, z: 0 },
        rotation: 0,
        unlocked: true,
        level: 1,
        spriteId: selectedBuildingType,
      };

      placeBuilding(newBuilding);
      addCoins(-buildingInfo.cost);
      AudioManager.getInstance().playRegisterRattle();
      addExperience(15);
      showNotification(`🏗️ Built ${buildingInfo.name}!`);
      setSelectedAction(null);
    } else if (selectedAction === 'mine') {
      createOreDeposit({ x: voxel.x, y: voxel.y }, 'copper', 1);
      showNotification('🌍 Created ore deposit!');
      setSelectedAction(null);
    } else if (selectedAction === 'plant') {
      // Plant action on empty soil -> Till
      if (refuseExhausted()) return;
      if (!checkTool(ToolType.HOE)) return;
      createFarmPlot({ x: voxel.x, y: voxel.y });
      AudioManager.getInstance().playTillSound();
      showNotification('📍 Tilled soil!');
    }
  };

  const handleMining = () => {
    if (refuseExhausted()) return;
    if (!world || world.oreDeposits.length === 0) {
      showNotification('❌ No ore deposits found!');
      return;
    }

    if (!checkTool(ToolType.PICKAXE)) return;

    const deposit = world.oreDeposits[Math.floor(Math.random() * world.oreDeposits.length)];
    if (deposit) {
      mineOre(deposit.id);
      const audio = AudioManager.getInstance();
      audio.playMineSound();
      audio.playPickupChime();
      audio.playRegisterRattle();
      addCoins(75);
      addExperience(20);
      showNotification(`⛏️ Mined ${deposit.oreType}! +75 coins`);
      setSelectedAction(null);
    }
  };

  // Camera controls
  const moveCamera = (dx: number, dy: number) => {
    if (rendererRef.current) {
      rendererRef.current.moveCamera(dx, dy, 0);
      setCameraOffset(prev => ({ x: prev.x + dx, y: prev.y + dy }));
    }
  };

  const shipping = useEndOfDayShipping(world, advanceTime);

  if (!world) {
    return (
      <View style={styles.container}>
        <Text>Loading game...</Text>
      </View>
    );
  }

  const joystickRest = joystickRestPosition();
  const joystickSize = JOYSTICK_OUTER_RADIUS * 2;
  const screenView = screenHud(selectedHotbarSlot);
  const staminaGauge = staminaGaugeFromLogic(screenView.stamina);
  const clockHud = screenView.clock;
  const hotbar = hotbarLayoutFromLogic(screenView.hotbar);

  return (
    <JoystickTouchRoot
      style={styles.gameContainer}
      onTouchStart={onJoystickTouchStart}
      onTouchMove={onJoystickTouchMove}
      onTouchEnd={onJoystickTouchEnd}
      onTouchCancel={onJoystickTouchEnd}
    >
      {showCrafting && (
        <CraftingMenu
          onClose={() => {
            AudioManager.getInstance().playMenuClick();
            setShowCrafting(false);
          }}
        />
      )}
      <View style={styles.header}>
        <View style={styles.titleContainer}>
          <Text style={styles.title}>🌾 Cozy Haven</Text>
          <Text style={styles.subtitle}>2.5D Isometric World</Text>
        </View>
        <View style={styles.headerAside}>
          <button
            type="button"
            data-cozy-audio-mute="true"
            aria-pressed={soundMuted}
            aria-label={soundMuted ? 'Unmute sound' : 'Mute sound'}
            onClick={toggleMute}
            style={{
              marginBottom: 8,
              padding: '6px 12px',
              borderRadius: 999,
              border: `2px solid ${theme.colors.cocoa}`,
              background: theme.colors.cream,
              color: theme.colors.cocoa,
              fontWeight: 700,
              cursor: 'pointer',
            }}
          >
            {soundMuted ? '🔇 Unmute' : '🔊 Mute'}
          </button>
          <View style={styles.clockHud} accessibilityLabel="In-game clock">
            <Text style={styles.clockDate}>{clockHud.weekdayDate}</Text>
            <Text style={styles.clockSeason}>{clockHud.seasonBadge}</Text>
            <Text style={styles.clockTime}>{clockHud.clock}</Text>
            <Text style={styles.clockGold}>{clockHud.gold}</Text>
          </View>
          <View style={styles.statsContainer}>
            <View style={styles.statChip}>
              <Text style={styles.statText}>💰 {world.player.coins}</Text>
            </View>
            <View style={styles.statChip}>
              <Text style={styles.statText}>⭐ {world.player.level}</Text>
            </View>
            <View style={styles.statChip}>
              <Text style={styles.statText}>✨ {Math.floor(world.player.experience / 100)}</Text>
            </View>
          </View>
        </View>
      </View>

      {notification ? <Text style={styles.notification}>{notification}</Text> : null}

      {/* 3D Isometric Canvas */}
      <View style={styles.canvasContainer}>
        <canvas
          ref={canvasRef}
          width={SCREEN_WIDTH - 20}
          height={500}
          style={{
            border: '2px solid #8B4513',
            borderRadius: '12px',
            display: 'block',
            backgroundColor: '#87CEEB',
            cursor: 'crosshair'
          }}
          onClick={handleCanvasClick}
        />

        {/* Camera Controls */}
        <View style={styles.cameraControls}>
          <TouchableOpacity style={styles.cameraButton} onPress={() => moveCamera(0, -20)}>
            <Text style={styles.cameraArrow}>⬆️</Text>
          </TouchableOpacity>
          <View style={styles.cameraRow}>
            <TouchableOpacity style={styles.cameraButton} onPress={() => moveCamera(-20, 0)}>
              <Text style={styles.cameraArrow}>⬅️</Text>
            </TouchableOpacity>
            <TouchableOpacity style={styles.cameraButton} onPress={() => moveCamera(20, 0)}>
              <Text style={styles.cameraArrow}>➡️</Text>
            </TouchableOpacity>
          </View>
          <TouchableOpacity style={styles.cameraButton} onPress={() => moveCamera(0, 20)}>
            <Text style={styles.cameraArrow}>⬇️</Text>
          </TouchableOpacity>
        </View>
      </View>

      {/* Action Buttons Row 1 */}
      <View style={styles.actionButtons}>
        <CozyIconButton
          emoji="🛣️"
          label="Road"
          isActive={selectedAction === 'build_road'}
          onPress={() => toggleAction('build_road')}
        />

        <CozyIconButton
          emoji="🚜"
          label="Vehicles"
          isActive={selectedAction === 'spawn_vehicle'}
          onPress={() => toggleAction('spawn_vehicle')}
        />
      </View>

      {/* Action Buttons Row 2 */}
      <View style={styles.actionButtons}>
        <CozyIconButton
          emoji="🌱"
          label="Plant"
          isActive={selectedAction === 'plant'}
          onPress={() => toggleAction('plant')}
          durability={world && world.player.tools[ToolType.HOE]
            ? world.player.tools[ToolType.HOE]!.durability / world.player.tools[ToolType.HOE]!.maxDurability
            : undefined}
        />

        <CozyIconButton
          emoji="💧"
          label="Water"
          isActive={selectedAction === 'water'}
          onPress={() => toggleAction('water')}
          durability={world && world.player.tools[ToolType.WATERING_CAN]
            ? world.player.tools[ToolType.WATERING_CAN]!.durability / world.player.tools[ToolType.WATERING_CAN]!.maxDurability
            : undefined}
        />

        <CozyIconButton
          emoji="🌾"
          label="Harvest"
          isActive={selectedAction === 'harvest'}
          onPress={() => toggleAction('harvest')}
        />

        <CozyIconButton
          emoji="🩹"
          label="Fertilize"
          isActive={selectedAction === 'fertilize'}
          onPress={() => toggleAction('fertilize')}
        />

        <CozyIconButton
          emoji="🏗️"
          label="Build"
          isActive={selectedAction === 'build'}
          onPress={() => toggleAction('build')}
        />

        <CozyIconButton
          emoji="⛏️"
          label="Mine"
          isActive={selectedAction === 'mine'}
          onPress={() => toggleAction('mine')}
          durability={world && world.player.tools[ToolType.PICKAXE]
            ? world.player.tools[ToolType.PICKAXE]!.durability / world.player.tools[ToolType.PICKAXE]!.maxDurability
            : undefined}
        />
      </View>

      {/* Selection Panels */}
      {selectedAction === 'plant' && (
        <View style={styles.selectionPanel}>
          <Text style={styles.selectionTitle}>Choose Crop:</Text>
          <View style={styles.selectionGrid}>
            {(Object.entries(CROP_TYPES) as Array<[keyof typeof CROP_TYPES, typeof CROP_TYPES.wheat]>).map(([cropType, cropInfo]) => (
              <TouchableOpacity
                key={cropType}
                style={[
                  styles.selectionOption,
                  selectedCropType === cropType && styles.selectionOptionSelected,
                ]}
                onPress={() => setSelectedCropType(cropType)}
              >
                <Text style={styles.selectionEmoji}>{cropInfo.emoji}</Text>
                <Text style={styles.selectionName}>{cropInfo.name}</Text>
                <Text style={styles.selectionDetails}>{cropInfo.growthDays}d • ${cropInfo.sellValue}</Text>
              </TouchableOpacity>
            ))}
          </View>
        </View>
      )}

      {selectedAction === 'fertilize' && (
        <View style={styles.selectionPanel}>
          <Text style={styles.selectionTitle}>Choose Fertilizer:</Text>
          <View style={styles.selectionGrid}>
            {(Object.entries(FERTILIZER_TYPES) as Array<[keyof typeof FERTILIZER_TYPES, typeof FERTILIZER_TYPES.speed]>).map(([fertType, fertInfo]) => {
              const count = world?.player.inventory.filter(i =>
                i.name.toLowerCase().includes(fertType) || i.id.includes(fertType)
              ).reduce((sum, i) => sum + i.quantity, 0) || 0;

              return (
                <TouchableOpacity
                  key={fertType}
                  style={[
                    styles.selectionOption,
                    selectedFertilizerType === fertType && styles.selectionOptionSelected,
                    count === 0 && styles.selectionOptionDisabled
                  ]}
                  onPress={() => setSelectedFertilizerType(fertType)}
                >
                  <Text style={styles.selectionEmoji}>{fertInfo.emoji}</Text>
                  <Text style={styles.selectionName}>{fertInfo.name}</Text>
                  <Text style={styles.selectionDetails}>{count > 0 ? `Have: ${count}` : 'Out of stock'}</Text>
                </TouchableOpacity>
              );
            })}
          </View>
        </View>
      )}

      {selectedAction === 'build_road' && (
        <View style={styles.selectionPanel}>
          <Text style={styles.selectionTitle}>Choose Road Type:</Text>
          <View style={styles.selectionGrid}>
            <TouchableOpacity
              style={[
                styles.selectionOption,
                selectedRoadType === 'gravel' && styles.selectionOptionSelected,
              ]}
              onPress={() => setSelectedRoadType('gravel')}
            >
              <Text style={styles.selectionEmoji}>🟤</Text>
              <Text style={styles.selectionName}>Gravel Road</Text>
              <Text style={styles.selectionDetails}>Cheap</Text>
            </TouchableOpacity>
            <TouchableOpacity
              style={[
                styles.selectionOption,
                selectedRoadType === 'paved' && styles.selectionOptionSelected,
              ]}
              onPress={() => setSelectedRoadType('paved')}
            >
              <Text style={styles.selectionEmoji}>⬛</Text>
              <Text style={styles.selectionName}>Paved Road</Text>
              <Text style={styles.selectionDetails}>High Performance</Text>
            </TouchableOpacity>
          </View>
          <Text style={[styles.selectionDetails, { textAlign: 'center', marginTop: 10, fontStyle: 'italic' }]}>
            Tip: Click an existing road to upgrade it!
          </Text>
        </View>
      )}

      {selectedAction === 'spawn_vehicle' && (
        <View style={styles.selectionPanel}>
          <Text style={styles.selectionTitle}>Vehicle Shop (Click Map to Place):</Text>
          <View style={styles.selectionGrid}>
            <TouchableOpacity
              style={[
                styles.selectionOption,
                selectedVehicleType === 'tractor' && styles.selectionOptionSelected
              ]}
              onPress={() => setSelectedVehicleType('tractor')}
            >
              <Text style={styles.selectionEmoji}>🚜</Text>
              <Text style={styles.selectionName}>Tractor</Text>
              <Text style={styles.selectionDetails}>$500</Text>
            </TouchableOpacity>

            <TouchableOpacity
              style={[
                styles.selectionOption,
                selectedVehicleType === 'truck' && styles.selectionOptionSelected
              ]}
              onPress={() => setSelectedVehicleType('truck')}
            >
              <Text style={styles.selectionEmoji}>🚚</Text>
              <Text style={styles.selectionName}>Truck</Text>
              <Text style={styles.selectionDetails}>$800</Text>
            </TouchableOpacity>
          </View>
        </View>
      )}

      {selectedAction === 'build' && (
        <View style={styles.selectionPanel}>
          <Text style={styles.selectionTitle}>Choose Building:</Text>
          <View style={styles.selectionGrid}>
            {(Object.entries(BUILDING_TYPES) as Array<[keyof typeof BUILDING_TYPES, typeof BUILDING_TYPES.barn]>).map(([buildingType, buildingInfo]) => {
              const canAfford = world && world.player.coins >= buildingInfo.cost;
              return (
                <TouchableOpacity
                  key={buildingType}
                  style={[
                    styles.selectionOption,
                    selectedBuildingType === buildingType && styles.selectionOptionSelected,
                    !canAfford && styles.selectionOptionDisabled,
                  ]}
                  onPress={() => canAfford && setSelectedBuildingType(buildingType)}
                  disabled={!canAfford}
                >
                  <Text style={styles.selectionEmoji}>{buildingInfo.emoji}</Text>
                  <Text style={styles.selectionName}>{buildingInfo.name}</Text>
                  <Text style={styles.selectionDetails}>${buildingInfo.cost}</Text>
                </TouchableOpacity>
              );
            })}
          </View>
        </View>
      )}

      {/* Crafting Button */}
      <TouchableOpacity
        style={[styles.saveButton, { backgroundColor: '#8FBC8F', marginBottom: 10 }]}
        onPress={() => {
          AudioManager.getInstance().playMenuClick();
          setShowCrafting(true);
        }}
      >
        <Text style={styles.saveText}>🔨 Craft & Upgrade</Text>
      </TouchableOpacity>

      {/* Save Button */}
      <TouchableOpacity style={styles.saveButton} onPress={onSave}>
        <Text style={styles.saveText}>💾 Save Game</Text>
      </TouchableOpacity>

      {/* Instructions */}
      <View style={styles.instructions}>
        <Text style={styles.instructionTitle}>🎮 How to Play:</Text>
        <Text style={styles.instructionText}>• Click on voxels to interact with them</Text>
        <Text style={styles.instructionText}>• Use arrow buttons to move camera</Text>
        <Text style={styles.instructionText}>• WASD or arrow keys walk across the farm</Text>
        <Text style={styles.instructionText}>• Keys 1-0, the scroll wheel, or a tap selects the hotbar</Text>
        <Text style={styles.instructionText}>• Drag the left half of the screen to walk</Text>
        <Text style={styles.instructionText}>• Select actions then click to place/build</Text>
        <Text style={styles.instructionText}>• Watch your crops grow in beautiful 3D!</Text>
      </View>

      <div
        ref={joystickRingRef}
        aria-hidden
        style={{
          position: 'fixed',
          left: joystickRest.left,
          bottom: joystickRest.bottom,
          width: joystickSize,
          height: joystickSize,
          borderRadius: JOYSTICK_OUTER_RADIUS,
          boxSizing: 'border-box',
          border: `3px solid ${theme.colors.cocoa}`,
          backgroundColor: 'rgba(253, 251, 247, 0.55)',
          zIndex: 30,
          pointerEvents: 'none',
          touchAction: 'none',
        }}
      >
        <div
          ref={joystickNubRef}
          style={{
            position: 'absolute',
            left: JOYSTICK_OUTER_RADIUS - JOYSTICK_INNER_RADIUS,
            top: JOYSTICK_OUTER_RADIUS - JOYSTICK_INNER_RADIUS,
            width: JOYSTICK_INNER_RADIUS * 2,
            height: JOYSTICK_INNER_RADIUS * 2,
            borderRadius: JOYSTICK_INNER_RADIUS,
            boxSizing: 'border-box',
            border: `2px solid ${theme.colors.cocoa}`,
            backgroundColor: theme.colors.sage,
            pointerEvents: 'none',
          }}
        />
      </div>

      <style>{STAMINA_PULSE_CSS}</style>
      <div
        aria-label="Stamina"
        style={{
          position: 'fixed',
          right: 16,
          bottom: 16,
          width: staminaGauge.width,
          height: staminaGauge.height,
          zIndex: 30,
          pointerEvents: 'none',
        }}
      >
        <div
          style={{
            position: 'absolute',
            inset: 0,
            width: staminaGauge.width,
            height: staminaGauge.height,
            borderRadius: staminaGauge.borderRadius,
            overflow: 'hidden',
            backgroundColor: 'rgba(93, 64, 55, 0.28)',
            boxSizing: 'border-box',
          }}
        >
          <div
            className={staminaGauge.pulseClass || undefined}
            style={{
              position: 'absolute',
              left: 0,
              right: 0,
              bottom: 0,
              height: staminaGauge.fillHeight,
              backgroundColor: staminaGauge.color,
              borderRadius: staminaGauge.borderRadius,
              ...staminaGauge.pulseStyle,
            }}
          />
        </div>
        <div
          style={{
            position: 'absolute',
            left: '50%',
            top: '50%',
            transform: 'translate(-50%, -50%) rotate(-90deg)',
            color: theme.colors.cream,
            fontSize: 12,
            fontWeight: 700,
            whiteSpace: 'nowrap',
            textShadow: '0 1px 2px rgba(0,0,0,0.7)',
          }}
        >
          {staminaGauge.label}
        </div>
      </div>

      <div
        aria-label="Hotbar"
        style={{
          position: 'fixed',
          left: '50%',
          bottom: 12,
          transform: 'translateX(-50%)',
          display: 'flex',
          flexDirection: 'row',
          alignItems: 'center',
          gap: hotbar.gap,
          maxWidth: 'calc(100% - 24px)',
          overflowX: 'auto',
          zIndex: 25,
          pointerEvents: 'auto',
        }}
      >
        {hotbar.slots.map((slot) => (
          <button
            key={slot.index}
            type="button"
            aria-label={slot.accessibilityLabel}
            aria-pressed={slot.selected}
            onClick={() => setSelectedHotbarSlot(selectHotbarSlot(slot.index))}
            style={{
              width: slot.size,
              height: slot.size,
              padding: 0,
              margin: 0,
              boxSizing: 'border-box',
              position: 'relative',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              flexShrink: 0,
              borderRadius: 8,
              border: `2px solid ${slot.borderColor}`,
              background: theme.colors.glassBg,
              boxShadow: slot.selected ? `0 0 10px ${slot.borderColor}` : theme.shadows.crisp,
              cursor: 'pointer',
            }}
          >
            <span
              aria-hidden
              style={{
                position: 'absolute',
                top: 1,
                left: 3,
                fontSize: 9,
                fontWeight: 700,
                lineHeight: '10px',
                color: theme.colors.cocoa,
                opacity: 0.75,
              }}
            >
              {slot.keyLabel}
            </span>
            {slot.icon ? (
              <span aria-hidden style={{ fontSize: 22, lineHeight: '24px' }}>{slot.icon}</span>
            ) : null}
            {slot.quantityLabel !== null ? (
              <span
                aria-hidden
                style={{
                  position: 'absolute',
                  right: 2,
                  bottom: slot.meter ? 6 : 1,
                  fontSize: 10,
                  fontWeight: 700,
                  lineHeight: '12px',
                  color: theme.colors.cocoa,
                  textShadow: '0 0 2px #fff',
                }}
              >
                {slot.quantityLabel}
              </span>
            ) : null}
            {slot.meter ? (
              <span
                aria-hidden
                style={{
                  position: 'absolute',
                  left: 4,
                  right: 4,
                  bottom: 3,
                  height: 4,
                  borderRadius: 2,
                  background: 'rgba(93, 64, 55, 0.18)',
                  overflow: 'hidden',
                }}
              >
                <span
                  style={{
                    display: 'block',
                    height: '100%',
                    width: slot.meter.width,
                    background: slot.meter.color,
                  }}
                />
              </span>
            ) : null}
          </button>
        ))}
      </div>
      <ShippingSummaryModal
        visible={shipping.open}
        rows={shipping.rows}
        onContinue={shipping.onContinue}
      />
      {dialogue ? (
        <DialogueBox
          speaker={dialogue.speaker}
          line={dialogue.line}
          expression={dialogue.expression}
          options={dialogue.options}
          onContinue={dialogue.onContinue}
          onSelectOption={dialogue.onSelectOption}
        />
      ) : null}
    </JoystickTouchRoot>
  );
};

const styles = StyleSheet.create({
  gameContainer: {
    flex: 1,
    backgroundColor: theme.colors.cream,
    padding: 10,
  },
  container: {
    flex: 1,
    justifyContent: 'center',
    alignItems: 'center',
    backgroundColor: theme.colors.cream,
  },
  header: {
    flexDirection: 'row',
    justifyContent: 'space-between',
    alignItems: 'center',
    paddingHorizontal: 15,
    paddingVertical: 15,
    marginBottom: 10,
  },
  titleContainer: {
    flexDirection: 'column',
  },
  title: {
    fontSize: 28,
    fontWeight: theme.typography.weights.bold as any,
    color: theme.colors.sage,
    textShadowColor: 'rgba(0,0,0,0.1)',
    textShadowOffset: { width: 1, height: 1 },
    textShadowRadius: 2,
  },
  subtitle: {
    fontSize: 14,
    color: theme.colors.cocoa,
    opacity: 0.7,
    marginTop: 2,
    fontFamily: theme.typography.fontFamily,
  },
  headerAside: {
    alignItems: 'flex-end',
  },
  clockHud: {
    backgroundColor: theme.colors.cocoa,
    borderRadius: 12,
    borderWidth: 2,
    borderColor: theme.colors.clay,
    paddingVertical: 8,
    paddingHorizontal: 12,
    alignItems: 'flex-end',
    marginBottom: 8,
  },
  clockDate: {
    color: theme.colors.cream,
    fontSize: 13,
    fontWeight: '600',
  },
  clockSeason: {
    color: theme.colors.cream,
    fontSize: 13,
    marginTop: 2,
  },
  clockTime: {
    color: theme.colors.cream,
    fontSize: 20,
    fontWeight: '700',
    marginTop: 2,
  },
  clockGold: {
    color: theme.colors.cream,
    fontSize: 14,
    fontWeight: '600',
    marginTop: 2,
  },
  statsContainer: {
    flexDirection: 'row',
    gap: 8,
  },
  statChip: {
    backgroundColor: theme.colors.glassBg,
    paddingVertical: 6,
    paddingHorizontal: 12,
    borderRadius: theme.borderRadius.l,
    borderWidth: 1,
    borderColor: theme.colors.glassBorder,
    shadowColor: '#000',
    shadowOffset: { width: 0, height: 2 },
    shadowOpacity: 0.05,
    shadowRadius: 4,
  },
  statText: {
    fontSize: 14,
    fontWeight: '600',
    color: theme.colors.cocoa,
  },
  notification: {
    position: 'absolute',
    top: 90,
    alignSelf: 'center',
    zIndex: 100,
    backgroundColor: theme.colors.glassBg,
    color: theme.colors.cocoa,
    paddingVertical: 12,
    paddingHorizontal: 24,
    borderRadius: theme.borderRadius.xl,
    borderWidth: 1,
    borderColor: theme.colors.success,
    textAlign: 'center',
    fontSize: 16,
    fontWeight: 'bold',
    overflow: 'hidden',
    shadowColor: theme.colors.sage,
    shadowOffset: { width: 0, height: 4 },
    shadowOpacity: 0.2,
    shadowRadius: 8,
  },
  canvasContainer: {
    position: 'relative',
    marginVertical: 10,
    alignItems: 'center',
    borderRadius: theme.borderRadius.m,
    overflow: 'hidden',
    borderWidth: 4,
    borderColor: theme.colors.cream,
    shadowColor: '#000',
    shadowOffset: { width: 0, height: 8 },
    shadowOpacity: 0.1,
    shadowRadius: 12,
  },
  cameraControls: {
    position: 'absolute',
    right: 15,
    top: 15,
    backgroundColor: theme.colors.glassBg,
    borderRadius: theme.borderRadius.m,
    padding: 8,
    borderWidth: 1,
    borderColor: theme.colors.glassBorder,
  },
  cameraRow: {
    flexDirection: 'row',
    justifyContent: 'space-between',
    marginVertical: 2,
  },
  cameraButton: {
    width: 36,
    height: 36,
    backgroundColor: 'rgba(255,255,255,0.8)',
    borderRadius: theme.borderRadius.s,
    justifyContent: 'center',
    alignItems: 'center',
    margin: 2,
  },
  cameraArrow: {
    fontSize: 18,
    color: theme.colors.cocoa,
  },
  actionButtons: {
    flexDirection: 'row',
    justifyContent: 'center',
    marginVertical: 10,
    gap: 12,
    paddingHorizontal: 10,
  },
  selectionPanel: {
    backgroundColor: theme.colors.glassBg,
    borderRadius: theme.borderRadius.l,
    padding: 20,
    marginVertical: 10,
    marginHorizontal: 10,
    borderWidth: 1,
    borderColor: theme.colors.glassBorder,
    shadowColor: '#000',
    shadowOffset: { width: 0, height: 4 },
    shadowOpacity: 0.1,
    shadowRadius: 12,
  },
  selectionTitle: {
    fontSize: 16,
    fontWeight: 'bold',
    color: theme.colors.cocoa,
    marginBottom: 15,
    textAlign: 'center',
    textTransform: 'uppercase',
    letterSpacing: 1,
  },
  selectionGrid: {
    flexDirection: 'row',
    flexWrap: 'wrap',
    justifyContent: 'center',
    gap: 12,
  },
  selectionOption: {
    width: '30%',
    backgroundColor: 'rgba(255,255,255,0.5)',
    borderRadius: theme.borderRadius.m,
    padding: 12,
    alignItems: 'center',
    borderWidth: 1,
    borderColor: 'transparent',
  },
  selectionOptionSelected: {
    backgroundColor: 'white',
    borderColor: theme.colors.sage,
    borderWidth: 2,
    shadowColor: theme.colors.sage,
    shadowOffset: { width: 0, height: 4 },
    shadowOpacity: 0.2,
    shadowRadius: 8,
  },
  selectionOptionDisabled: {
    opacity: 0.5,
    backgroundColor: '#eee',
  },
  selectionEmoji: {
    fontSize: 32,
    marginBottom: 8,
  },
  selectionName: {
    fontSize: 13,
    fontWeight: '600',
    color: theme.colors.cocoa,
    marginBottom: 4,
    textAlign: 'center',
  },
  selectionDetails: {
    fontSize: 11,
    color: theme.colors.cocoa,
    opacity: 0.7,
    textAlign: 'center',
  },
  saveButton: {
    backgroundColor: theme.colors.clay,
    padding: 15,
    borderRadius: theme.borderRadius.xl,
    alignItems: 'center',
    marginHorizontal: 20,
    marginTop: 5,
    shadowColor: theme.colors.clay,
    shadowOffset: { width: 0, height: 4 },
    shadowOpacity: 0.3,
    shadowRadius: 8,
  },
  saveText: {
    color: 'white',
    fontSize: 16,
    fontWeight: 'bold',
  },
  instructionTitle: {
    fontSize: 14,
    fontWeight: 'bold',
    color: theme.colors.cocoa,
    marginBottom: 5,
  },
  instructions: {
    marginTop: 20,
    padding: 15,
    backgroundColor: 'rgba(255,255,255,0.3)',
    borderRadius: theme.borderRadius.m,
  },
  instructionText: {
    fontSize: 12,
    color: theme.colors.cocoa,
    marginVertical: 2,
  },
});
