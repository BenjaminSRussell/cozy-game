import { Renderer2D5, Camera, GameCanvas } from './Renderer2D5';
import { batchActions, useGameStore } from '../store/gameStore';
import { Vector2D, Vector3D } from '../types/game';
import { call } from '../wasm';

/**
 * Core Game Engine for Cozy Haven
 *
 * Manages the complete game loop including:
 * - Frame timing (configurable target FPS, typically 60)
 * - Game time progression (independent of real time)
 * - Renderer synchronization
 * - Camera positioning and following
 * - Input event handling
 * - Performance statistics tracking
 *
 * Features:
 * - Frame-rate independent updates (uses delta time)
 * - Time scaling for slow-motion/fast-forward effects
 * - Pause/resume functionality with time tracking
 * - Debug mode for performance profiling
 * - Physics simulation support (ready for future physics)
 * - FPS counter and performance metrics
 *
 * The engine runs on requestAnimationFrame, so a hidden tab pauses the
 * loop. Frame time is capped at 0.25s and consumed in fixed 1/60s steps
 * so a late frame cannot fast-forward the simulation.
 *
 * Shell only: the frame accumulator, game clock, fixed-step schedule, camera follow math, terrain tile
 * generation and sprite tables live in Rust (crates/cozy-core/src/game_engine.rs, wasm module `engine`).
 * This class owns rAF scheduling, canvas input listeners, renderer queueing and the debug overlay.
 */

/**
 * Game Engine configuration options
 * Customize engine behavior (frame rate, time scale, debug mode)
 */
export interface GameEngineConfig {
  /** Target frames per second (default: 60) */
  targetFPS: number;
  /** Game time multiplier (1.0 = normal, 2.0 = 2x speed) */
  timeScale: number;
  /** Enable debug mode for performance profiling */
  enableDebug: boolean;
  /** Enable physics simulation (future feature) */
  enablePhysics: boolean;
}

/**
 * Engine performance statistics
 * Real-time metrics for debugging and optimization
 */
export interface EngineStats {
  /** Current frames per second */
  fps: number;
  /** Time since last frame in seconds */
  deltaTime: number;
  /** Total elapsed game time in seconds */
  totalElapsedTime: number;
  /** Number of objects rendered in last frame */
  renderedObjects: number;
  /** Estimated memory usage in bytes */
  memoryUsage: number;
}

/**
 * Offscreen surface used when the caller has no canvas.
 * The simulation loop still runs; drawing is a no-op until sprites exist.
 */
function createHeadlessCanvas(): GameCanvas {
  const canvas = {
    addEventListener() {},
    removeEventListener() {},
  } as unknown as HTMLCanvasElement;

  const context = {
    canvas,
    save() {},
    restore() {},
    fillRect() {},
    createLinearGradient() {
      return { addColorStop() {} };
    },
  } as unknown as CanvasRenderingContext2D;

  return { context, width: 1, height: 1 };
}

/**
 * Squared Euclidean distance. Radius checks compare this to radius * radius
 * and skip Math.sqrt.
 */
export function distanceSq(a: Vector2D, b: Vector2D): number {
  return call<number>('engine', 'distanceSq', { a, b });
}

/**
 * Game Engine class
 * Core game loop and rendering orchestration
 */
export class GameEngine {
  /** Canvas element for rendering */
  private canvas: GameCanvas;

  /** 2.5D renderer instance */
  private renderer: Renderer2D5;

  /** Engine configuration */
  private config: GameEngineConfig;

  /** Objects queued in the last frame (renderer bookkeeping; the clock/fps stats live in Rust). */
  private renderedObjects = 0;

  /** requestAnimationFrame id, cancelled by stop() */
  private rafId: number = 0;

  /** Loop scheduling flag (rAF shell state); the frame clock itself lives in Rust. */
  private scheduled = false;

  /** Fixed simulation step in seconds (60 Hz). */
  private readonly FIXED_STEP = 1 / 60;

  // ========== Input handling ==========

  /** Map of input event callbacks */
  private inputCallbacks: Map<string, Function> = new Map();

  /** Bound canvas listeners. The same references are added and removed. */
  private _onTouchStart: (e: TouchEvent) => void;
  private _onTouchMove: (e: TouchEvent) => void;
  private _onTouchEnd: (e: TouchEvent) => void;
  private _onMouseDown: (e: MouseEvent) => void;

  /** True while the four canvas listeners above are attached. */
  private inputListenersAttached = false;

  /**
   * Create Game Engine instance
   * @param canvas - Canvas to draw into. When omitted, the loop still ticks
   *   on an offscreen surface and the mounted view draws itself.
   * @param config - Optional engine configuration overrides
   */
  constructor(canvas: GameCanvas = createHeadlessCanvas(), config: Partial<GameEngineConfig> = {}) {
    this.canvas = canvas;
    this.renderer = new Renderer2D5(canvas);

    this.config = {
      targetFPS: 60,
      timeScale: 1,
      enableDebug: false,
      enablePhysics: true,
      ...config,
    };
    call('engine', 'init', { config: this.config });

    this._onTouchStart = this.handleTouchStart.bind(this);
    this._onTouchMove = this.handleTouchMove.bind(this);
    this._onTouchEnd = this.handleTouchEnd.bind(this);
    this._onMouseDown = this.handleMouseDown.bind(this);

    this.setupEventListeners();
  }

  /**
   * Start the game loop
   * Begins rendering and game updates
   * Safe to call multiple times - will ignore if already running
   */
  start(): void {
    if (!call<boolean>('engine', 'start', { perfNow: performance.now(), dateNow: Date.now() })) return;

    this.scheduled = true;
    this.setupEventListeners();
    this.rafId = requestAnimationFrame(this.loop.bind(this));
  }

  /**
   * Stop the game loop
   * Halts rendering and updates
   * Cancels the pending animation frame and drops canvas listeners
   */
  stop(): void {
    call('engine', 'stop');
    this.scheduled = false;
    cancelAnimationFrame(this.rafId);
    this.rafId = 0;

    const canvas = this.canvas.context.canvas;
    canvas.removeEventListener('touchstart', this._onTouchStart);
    canvas.removeEventListener('touchmove', this._onTouchMove);
    canvas.removeEventListener('touchend', this._onTouchEnd);
    canvas.removeEventListener('mousedown', this._onMouseDown);
    this.inputListenersAttached = false;
  }

  /**
   * Pause the game
   * Freezes game time and rendering without stopping the engine
   * Call resume() to continue
   */
  pause(): void {
    call('engine', 'pause', { dateNow: Date.now() });
  }

  /**
   * Resume the game after pause
   * Adjusts time tracking to account for pause duration
   */
  resume(): void {
    call('engine', 'resume', { dateNow: Date.now() });
  }

  /**
   * Main game loop. `timestamp` comes from requestAnimationFrame, which does not
   * fire while the tab is hidden. Simulation runs at a fixed 60 Hz; drawing
   * runs once per frame with the leftover step fraction.
   */
  private loop(timestamp: number): void {
    // The core caps a late frame, banks it in the accumulator and says how many fixed steps to run.
    const frame = call<{ steps: number; alpha: number } | null>('engine', 'beginFrame', { timestamp });
    if (!frame) return;

    // The Rust core runs every step immediately; the store snapshot is refreshed once per frame.
    batchActions(() => this.runFixedSteps(frame.steps));

    this.render(frame.alpha);

    // Auto-save cadence and the FPS counter are counted by the core (once per displayed frame).
    const end = call<{ autosaveDue: boolean; fpsUpdated: boolean }>('engine', 'endFrame', { timestamp });
    if (end.autosaveDue) {
      const store = useGameStore.getState();
      if (store.world) {
        store.saveGame();
      }
    }
    if (end.fpsUpdated && this.config.enableDebug) {
      const stats = this.getStats();
      console.log(`FPS: ${stats.fps}, Memory: ${this.getMemoryUsage()}MB`);
    }

    if (!this.scheduled) return;
    this.rafId = requestAnimationFrame(this.loop.bind(this));
  }

  /**
   * Advance clock, crop growth and weather by `count` fixed steps. The core decides what each step
   * does (game minutes, whether the camera follows); the store actions apply it.
   */
  private runFixedSteps(count: number): void {
    if (count <= 0) return;
    const store = useGameStore.getState();
    const outputs = call<
      Array<{ step: number; gameMinutes: number; updateCamera: boolean; updatePhysics: boolean } | null>
    >('engine', 'fixedUpdates', { count, step: this.FIXED_STEP, hasWorld: !!store.world });
    for (const out of outputs) {
      if (!out) continue;
      store.advanceTime(out.gameMinutes);
      store.updateCropGrowth(out.step);
      store.updateWeatherEvents(out.step);
      if (out.updateCamera) this.updateCamera();
    }
  }

  /**
   * Update camera position (smooth follow); the interpolation is computed in Rust.
   */
  private updateCamera(): void {
    const camera = this.renderer['camera'] as Camera;
    const next = call<[number, number] | null>('engine', 'updateCamera', { x: camera.x, y: camera.y });
    if (!next) return;
    camera.x = next[0];
    camera.y = next[1];
  }

  /**
   * Draw one frame. `alpha` is the unconsumed fraction of FIXED_STEP and is
   * only for interpolation; simulation does not run here.
   */
  private render(alpha: number): void {
    const store = useGameStore.getState();

    if (!store.world) return;

    // Queue all renderable objects
    this.queueGameObjects();

    // Render
    this.renderer.render();

    // Render debug info if enabled
    if (this.config.enableDebug) {
      this.renderDebugInfo(alpha);
    }
  }

  /**
   * Queue game objects for rendering
   */
  private queueGameObjects(): void {
    const store = useGameStore.getState();

    if (!store.world) return;

    // Queue terrain/tiles first
    this.queueTerrain();

    // Queue farm plots
    this.queueFarmPlots();

    // Queue buildings
    this.queueBuildings();

    // Queue resources
    this.queueResources();

    // Queue weather effects
    this.queueWeatherEffects();

    // Queue player/NPCs
    this.queueCharacters();

    this.renderedObjects = 0; // Reset counter
  }

  /**
   * Queue terrain tiles with randomization
   */
  private queueTerrain(): void {
    const store = useGameStore.getState();
    if (!store.world) return;

    // Terrain tile layout (seeded variation) comes from the Rust core.
    const tiles = call<
      Array<{ id: string; spriteId: string; x: number; y: number; scale: number; rotation: number; opacity: number }>
    >('engine', 'terrainTiles', { mapW: store.world.mapSize.x, mapH: store.world.mapSize.y });
    for (const tile of tiles) {
      this.renderer.queueRender({
        id: tile.id,
        spriteId: tile.spriteId,
        position: { x: tile.x, y: tile.y, z: 0 },
        scale: tile.scale,
        rotation: tile.rotation,
        opacity: tile.opacity,
      });

      this.renderedObjects++;
    }
  }

  /**
   * Queue farm plots with enhanced visual details
   */
  private queueFarmPlots(): void {
    const store = useGameStore.getState();
    if (!store.world) return;

    const random = Math.random;

    // One batched call for every crop's sprite id (per-frame hot path: no per-crop marshalling).
    const cropSprites = call<string[]>('engine', 'cropSprites', {
      items: store.world.farmPlots.filter((p) => p.crop).map((p) => ({ cropType: p.crop!.type, stage: p.crop!.stage })),
    });
    let cropIndex = 0;

    store.world.farmPlots.forEach((plot) => {
      // Draw tilled soil with variation
      if (plot.tilled) {
        const soilVariation = Math.floor(random() * 2);
        const spriteId = soilVariation === 0 ? 'dirt' : 'dirt_variant1';
        
        this.renderer.queueRender({
          id: `plot_${plot.id}`,
          spriteId: spriteId,
          position: { x: plot.position.x, y: plot.position.y, z: 0 },
          scale: 0.98 + random() * 0.04,
          rotation: random() > 0.9 ? Math.PI / 4 : 0,
          opacity: 0.95 + random() * 0.05,
        });

        this.renderedObjects++;
      }

      // Draw crop if present with enhanced details
      if (plot.crop) {
        const cropStageSprite = cropSprites[cropIndex++];
        const swayOffset = Math.sin(Date.now() / 1000 + plot.position.x) * 0.02; // Gentle swaying
        
        this.renderer.queueRender({
          id: `crop_${plot.crop.id}`,
          spriteId: cropStageSprite,
          position: { 
            x: plot.position.x + swayOffset, 
            y: plot.position.y, 
            z: 0.5 
          },
          scale: 0.9 + random() * 0.2,
          rotation: swayOffset,
          opacity: Math.max(0.5, plot.crop.health / 100) * (0.9 + random() * 0.1),
          shadowOffset: 0.2 + random() * 0.1,
        });

        this.renderedObjects++;
      }
    });
  }

  /**
   * Queue buildings
   */
  private queueBuildings(): void {
    const store = useGameStore.getState();
    if (!store.world) return;

    store.world.buildings.forEach((building) => {
      this.renderer.queueRender({
        id: `building_${building.id}`,
        spriteId: building.spriteId,
        position: building.position,
        scale: 1.5,
        rotation: building.rotation,
        opacity: 1,
        tint: building.customization?.primaryColor,
        shadowOffset: 0.3,
      });

      this.renderedObjects++;
    });
  }

  /**
   * Queue resource deposits
   */
  private queueResources(): void {
    const store = useGameStore.getState();
    if (!store.world) return;

    // Ore deposits
    store.world.oreDeposits.forEach((ore) => {
      this.renderer.queueRender({
        id: `ore_${ore.id}`,
        spriteId: ore.oreType,
        position: { x: ore.position.x, y: ore.position.y, z: 0 },
        scale: 1,
        rotation: 0,
        opacity: ore.durability / 100,
        shadowOffset: 0.1,
      });

      this.renderedObjects++;
    });

    // Wood sources
    store.world.woodSources.forEach((wood) => {
      if (wood.health > 0) {
        this.renderer.queueRender({
          id: `wood_${wood.id}`,
          spriteId: wood.treeType,
          position: { x: wood.position.x, y: wood.position.y, z: 1 },
          scale: 2,
          rotation: 0,
          opacity: wood.health / 100,
          shadowOffset: 0.4,
        });

        this.renderedObjects++;
      }
    });
  }

  /**
   * Queue weather effects and events
   */
  private queueWeatherEffects(): void {
    const store = useGameStore.getState();
    if (!store.world) return;

    // Render active weather events
    store.world.activeWeatherEvents.forEach((event) => {
      if (!event.active) return;

      const { center, radius } = event.affectedArea;
      const anchor: Vector2D = { x: center.x, y: center.y };
      // Affected-area membership is a squared compare, not Math.sqrt.
      // The overlay sits on the event center, so only a non-positive radius misses.
      if (!(distanceSq(anchor, center) < radius * radius)) {
        return;
      }

      // Sprite, base opacity and tint for the weather type come from the Rust core (null = no visual).
      const overlay = call<{ spriteId: string; opacity: number; tint: string } | null>('engine', 'weatherOverlay', {
        kind: event.type,
      });
      if (!overlay) return;
      const { spriteId, opacity, tint } = overlay;

      // Render weather effect as overlay
      this.renderer.queueRender({
        id: `weather_${event.id}`,
        spriteId,
        position: { x: anchor.x, y: anchor.y, z: 10 }, // Render above everything
        scale: radius / 10, // Scale based on affected area
        rotation: 0,
        opacity: opacity * (event.severity / 5), // Opacity based on severity
        tint,
      });

      this.renderedObjects++;
    });

    // Render dam buildings
    store.world.damBuildings.forEach((dam) => {
      if (!dam.operational) return;

      // Render dam structure
      const damSprite = call<string>('engine', 'damSprite', { type: dam.type });

      this.renderer.queueRender({
        id: `dam_${dam.id}`,
        spriteId: damSprite,
        position: dam.position,
        scale: dam.size.x / 2, // Scale based on dam size
        rotation: dam.rotation,
        opacity: dam.integrity / 100, // Fade if damaged
        tint: dam.integrity < 50 ? '#FF6B6B' : '#8B4513', // Red tint if damaged
        shadowOffset: 0.5,
      });

      this.renderedObjects++;

      // Render protection area indicator (subtle)
      if (dam.protectedAreas.length > 0) {
        this.renderer.queueRender({
          id: `protection_${dam.id}`,
          spriteId: 'protection_area',
          position: dam.position,
          scale: Math.sqrt(dam.protectedAreas.length) / 2,
          rotation: 0,
          opacity: 0.1,
          tint: '#00FF00', // Green tint for protection
        });

        this.renderedObjects++;
      }
    });
  }

  /**
   * Queue characters and NPCs for rendering
   * Renders player character and any NPCs in the world
   * Player x/y come from world.player.position; z stays 1 (above ground).
   * A missing position falls back to the map center and does not throw.
   */
  private queueCharacters(): void {
    const store = useGameStore.getState();
    if (!store.world) return;

    const player = store.world.player;
    const position = player?.position;
    const playerPosition: Vector3D = position
      ? { x: position.x, y: position.y, z: 1 }
      : {
          x: store.world.mapSize.x / 2,
          y: store.world.mapSize.y / 2,
          z: 1,
        };

    this.renderer.queueRender({
      id: `player_${player?.id ?? 'player'}`,
      spriteId: 'player', // Default player sprite - can be customized
      position: playerPosition,
      scale: 1.2,
      rotation: 0,
      opacity: 1,
      shadowOffset: 0.3,
    });

    this.renderedObjects++;

    // Future: Render NPCs when NPC system is implemented
    // Example:
    // store.world.npcs?.forEach((npc) => {
    //   this.renderer.queueRender({
    //     id: `npc_${npc.id}`,
    //     spriteId: npc.spriteId,
    //     position: npc.position,
    //     scale: 1,
    //     rotation: 0,
    //     opacity: 1,
    //     shadowOffset: 0.2,
    //   });
    //   this.renderedObjects++;
    // });
  }

  /**
   * Render debug information
   */
  private renderDebugInfo(alpha: number): void {
    const ctx = this.canvas.context;

    ctx.save();
    ctx.fillStyle = '#000000';
    ctx.font = '12px monospace';
    ctx.textBaseline = 'top';

    const stats = this.getStats();
    const debugText = [
      `FPS: ${stats.fps}`,
      `DeltaTime: ${stats.deltaTime.toFixed(3)}s`,
      `Alpha: ${alpha.toFixed(3)}`,
      `Game Time: ${(stats.totalElapsedTime / 60).toFixed(1)}m`,
      `Objects: ${stats.renderedObjects}`,
      `Memory: ${this.getMemoryUsage()}MB`,
    ];

    debugText.forEach((text, i) => {
      ctx.fillText(text, 10, 10 + i * 15);
    });

    ctx.restore();
  }

  /**
   * Set camera target
   */
  setCameraTarget(target: Vector3D, lerpSpeed: number = 0.1): void {
    call('engine', 'setCameraTarget', { target, lerpSpeed });
  }

  /**
   * Get current game time (seconds)
   */
  getGameTime(): number {
    return call<number>('engine', 'getGameTime');
  }

  /**
   * Get engine statistics
   */
  getStats(): EngineStats {
    return { ...call<EngineStats>('engine', 'getStats'), renderedObjects: this.renderedObjects };
  }

  /**
   * Get memory usage (rough estimate)
   */
  private getMemoryUsage(): number {
    if ((performance as any).memory) {
      return Math.round((performance as any).memory.usedJSHeapSize / 1024 / 1024);
    }
    return 0;
  }

  /**
   * Set up event listeners
   */
  private setupEventListeners(): void {
    if (this.inputListenersAttached) return;

    const canvas = this.canvas.context.canvas;
    canvas.addEventListener('touchstart', this._onTouchStart);
    canvas.addEventListener('touchmove', this._onTouchMove);
    canvas.addEventListener('touchend', this._onTouchEnd);
    canvas.addEventListener('mousedown', this._onMouseDown);
    this.inputListenersAttached = true;
  }

  /**
   * Handle touch start
   */
  private handleTouchStart(e: TouchEvent): void {
    const touch = e.touches[0];
    const pos = { x: touch.clientX, y: touch.clientY };
    this.inputCallbacks.forEach((callback) => callback('touchstart', pos));
  }

  /**
   * Handle touch move
   */
  private handleTouchMove(e: TouchEvent): void {
    const touch = e.touches[0];
    const pos = { x: touch.clientX, y: touch.clientY };
    this.inputCallbacks.forEach((callback) => callback('touchmove', pos));
  }

  /**
   * Handle touch end
   */
  private handleTouchEnd(e: TouchEvent): void {
    this.inputCallbacks.forEach((callback) => callback('touchend', null));
  }

  /**
   * Handle mouse down
   */
  private handleMouseDown(e: MouseEvent): void {
    const pos = { x: e.clientX, y: e.clientY };
    this.inputCallbacks.forEach((callback) => callback('mousedown', pos));
  }

  /**
   * Register input callback
   */
  onInput(id: string, callback: Function): void {
    this.inputCallbacks.set(id, callback);
  }

  /**
   * Unregister input callback
   */
  offInput(id: string): void {
    this.inputCallbacks.delete(id);
  }

  /**
   * Get renderer reference
   */
  getRenderer(): Renderer2D5 {
    return this.renderer;
  }

  /**
   * Regenerate terrain with new seed for variety
   */
  regenerateTerrain(): void {
    call('engine', 'regenerateTerrain');
  }
}
