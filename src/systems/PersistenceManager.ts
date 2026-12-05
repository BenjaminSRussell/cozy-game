import type { GameWorld } from '../types/game';
import { call, callPure } from '../wasm';
import { worldToWire } from '../wasm/wire';

/**
 * Persistence Manager for Cozy Haven.
 *
 * The save-slot logic, world (de)serialization defaults, slot summaries, import/export encoding and the
 * cloud-sync state machine live in Rust (crates/cozy-core persistence_manager). This file only owns the
 * host side: the actual localStorage (or in-memory fallback) and `fetch`. Each call mirrors the
 * `cozy_*` entries into the core, runs the operation, then replays the core's writes on the storage.
 */

/**
 * Save slot metadata
 * Represents a single saved game in the save file list
 * Contains quick-access info without loading full world
 */
export interface SaveSlot {
  /** Unique identifier for this save slot */
  id: string;
  /** ID of the GameWorld this slot contains */
  worldId: string;
  /** Player name (for display in save list) */
  playerName: string;
  /** Timestamp when game was created */
  createdAt: number;
  /** Timestamp of last play session */
  lastPlayedAt: number;
  /** Total play time in minutes */
  playTime: number;
  /** Player level (for quick reference) */
  level: number;
  /** Optional thumbnail image (base64) for save preview */
  thumbnail?: string;
}

/** Fixed local save slots. Metadata lives under cozy_slot_1 … cozy_slot_3. */
export const LOCAL_SAVE_SLOT_COUNT = 3;

export type LocalSaveSlotId = 1 | 2 | 3;

/**
 * One of the three local slots.
 * Fields are omitted when the save does not have them.
 * Thumbnail is omitted when there is no image, so the card stays blank.
 */
export interface LocalSaveSlot {
  slotId: LocalSaveSlotId;
  worldId?: string;
  farmName?: string;
  playerName?: string;
  date?: string;
  gold?: number;
  playTimeMinutes?: number;
  thumbnailDataUrl?: string;
}

/** Text and thumbnail the slot card can show. Missing facts are absent. */
export interface LocalSlotCardContent {
  occupied: boolean;
  title: string;
  playerName?: string;
  dateLabel?: string;
  goldLabel?: string;
  playTimeLabel?: string;
  thumbnailDataUrl?: string;
}

/**
 * Cloud synchronization status
 * Tracks ongoing sync operations and last sync result
 */
export interface CloudSyncStatus {
  /** Whether a sync operation is currently in progress */
  syncing: boolean;
  /** Timestamp of last successful sync */
  lastSync: number;
  /** Error message from last failed sync (if any) */
  lastError?: string;
}

/**
 * Copy a value for JSON.stringify, dropping back-edges only.
 * A building that points at its GameWorld would otherwise throw
 * "Converting circular structure to JSON". The live object is not mutated,
 * and a repeated (non-cyclic) reference is still serialized twice.
 */
function stripCycles(value: unknown): unknown {
  const stack = new WeakSet<object>();

  const walk = (current: unknown): unknown => {
    if (typeof current !== 'object' || current === null) {
      return current;
    }
    if (stack.has(current)) {
      return undefined;
    }
    if (typeof (current as { toJSON?: unknown }).toJSON === 'function') {
      return current;
    }

    stack.add(current);
    try {
      if (Array.isArray(current)) {
        return current.map((item) => walk(item));
      }

      const copy: Record<string, unknown> = {};
      for (const key of Object.keys(current)) {
        const next = walk((current as Record<string, unknown>)[key]);
        if (next !== undefined) {
          copy[key] = next;
        }
      }
      return copy;
    } finally {
      stack.delete(current);
    }
  };

  return walk(value);
}

interface WebStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
  key(index: number): string | null;
  readonly length: number;
}

interface KeyValueStore {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
  keys(): string[];
}

const memoryStore = new Map<string, string>();

function readLocalStorage(): WebStorage | null {
  try {
    const candidate = (globalThis as { localStorage?: WebStorage }).localStorage;
    if (
      candidate == null ||
      typeof candidate.getItem !== 'function' ||
      typeof candidate.setItem !== 'function' ||
      typeof candidate.removeItem !== 'function' ||
      typeof candidate.key !== 'function'
    ) {
      return null;
    }
    return candidate;
  } catch {
    return null;
  }
}

function storageKeys(candidate: WebStorage): string[] {
  const found: string[] = [];
  for (let index = 0; index < candidate.length; index += 1) {
    const key = candidate.key(index);
    if (key !== null) {
      found.push(key);
    }
  }
  return found;
}

/**
 * Browser localStorage when it works. A memory map otherwise, so a native
 * runtime without localStorage still accepts save and load calls.
 */
function store(): KeyValueStore {
  const local = readLocalStorage();
  if (local) {
    return {
      getItem: (key) => local.getItem(key),
      setItem: (key, value) => {
        local.setItem(key, value);
      },
      removeItem: (key) => {
        local.removeItem(key);
      },
      keys: () => storageKeys(local),
    };
  }

  return {
    getItem: (key) => (memoryStore.has(key) ? memoryStore.get(key) ?? null : null),
    setItem: (key, value) => {
      memoryStore.set(key, value);
    },
    removeItem: (key) => {
      memoryStore.delete(key);
    },
    keys: () => Array.from(memoryStore.keys()),
  };
}

const LOCAL_PREFIX = 'cozy_';

/** Run one persistence operation in the Rust core against the current storage contents. */
function run<T>(func: string, args: Record<string, unknown> = {}): T {
  const saved = store();
  const entries: Record<string, string> = {};
  for (const key of saved.keys()) {
    if (!key.startsWith(LOCAL_PREFIX)) continue;
    const value = saved.getItem(key);
    if (value !== null) entries[key] = value;
  }
  call('persist', 'load_store', entries);
  try {
    return call<T>('persist', func, { ...args, now: Date.now() });
  } finally {
    for (const [key, value] of call<Array<[string, string | null]>>('persist', 'take_writes')) {
      if (value === null) saved.removeItem(key);
      else saved.setItem(key, value);
    }
  }
}

/** A world as plain JSON for the core: back-edges dropped, `unlocks` as an array. */
function wire(world: GameWorld): unknown {
  return stripCycles(worldToWire(world as GameWorld));
}

export function isLocalSaveSlotId(slotId: number): slotId is LocalSaveSlotId {
  return slotId === 1 || slotId === 2 || slotId === 3;
}

export function localSlotCardContent(slot: LocalSaveSlot | null): LocalSlotCardContent {
  return callPure<LocalSlotCardContent>('persist', 'localSlotCardContent', { slot });
}

export class PersistenceManager {
  constructor() {
    const endpoint = process.env.REACT_APP_CLOUD_ENDPOINT;
    if (endpoint) this.setCloudEndpoint(endpoint);
  }

  setCloudEndpoint(endpoint: string): void {
    run('setCloudEndpoint', { endpoint });
  }

  getCloudEndpoint(): string {
    return run<string>('getCloudEndpoint');
  }

  /** Loads existing save slots and the device id. Called once during app startup in App.tsx. */
  async initialize(): Promise<void> {
    try {
      run('initialize');
    } catch (error) {
      console.error('Failed to initialize persistence:', error);
    }
  }

  async saveWorld(world: GameWorld): Promise<void> {
    try {
      run('saveWorld', { world: wire(world) });
    } catch (error) {
      console.error('Failed to save world:', error);
    }
  }

  /** Slots from cozy_meta_*, newest first. Does not load world blobs. */
  listSlots(): SaveSlot[] {
    return run<SaveSlot[]>('listSlots');
  }

  async loadWorld(worldId: string): Promise<GameWorld | null> {
    try {
      return run<GameWorld | null>('loadWorld', { worldId });
    } catch (error) {
      console.error('Failed to load world:', error);
      return null;
    }
  }

  async createSaveSlot(world: GameWorld): Promise<SaveSlot> {
    return run<SaveSlot>('createSaveSlot', { world: wire(world) });
  }

  async getSaveSlots(): Promise<SaveSlot[]> {
    return run<SaveSlot[]>('getSaveSlots');
  }

  listLocalSlots(): Array<LocalSaveSlot | null> {
    return run<Array<LocalSaveSlot | null>>('listLocalSlots');
  }

  async saveLocalSlot(
    slotId: number,
    world: GameWorld,
    options: { farmName?: string; thumbnailDataUrl?: string } = {},
  ): Promise<LocalSaveSlot | null> {
    return run<LocalSaveSlot | null>('saveLocalSlot', { slotId, world: wire(world), ...options });
  }

  async loadLocalSlot(slotId: number): Promise<GameWorld | null> {
    return run<GameWorld | null>('loadLocalSlot', { slotId });
  }

  async deleteLocalSlot(slotId: number): Promise<void> {
    run('deleteLocalSlot', { slotId });
  }

  async materializeSlotCards(): Promise<Array<LocalSaveSlot | null>> {
    return run<Array<LocalSaveSlot | null>>('materializeSlotCards');
  }

  async deleteSaveSlot(worldId: string): Promise<void> {
    run('deleteSaveSlot', { worldId });
  }

  /** Saves locally, then POSTs to the cloud endpoint. False when already syncing or on failure. */
  async syncToCloud(world: GameWorld): Promise<boolean> {
    if (!run<boolean>('beginCloudSync')) return false;
    try {
      await this.saveWorld(world);
      const request = run<{ url: string; body: string }>('cloudSyncRequest', { world: wire(world) });
      const response = await fetch(request.url, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: request.body,
      });
      if (!response.ok) throw new Error(`Cloud sync failed: ${response.statusText}`);
      run('finishCloudSync');
      return true;
    } catch (error) {
      const errorMsg = error instanceof Error ? error.message : 'Unknown error';
      run('finishCloudSync', { error: errorMsg });
      console.error('Cloud sync failed:', errorMsg);
      return false;
    }
  }

  async restoreFromCloud(worldId: string): Promise<GameWorld | null> {
    try {
      const response = await fetch(run<string>('cloudRestoreUrl', { worldId }), {
        method: 'GET',
        headers: { 'Device-ID': '' },
      });
      if (!response.ok) throw new Error(`Cloud restore failed: ${response.statusText}`);
      const data = await response.json();
      return run<GameWorld | null>('finishCloudRestore', { response: data });
    } catch (error) {
      console.error('Cloud restore failed:', error);
      return null;
    }
  }

  getSyncStatus(): CloudSyncStatus {
    return run<CloudSyncStatus>('getSyncStatus');
  }

  async exportSave(worldId: string): Promise<string | null> {
    try {
      return run<string | null>('exportSave', { worldId });
    } catch (error) {
      console.error('Failed to export save:', error);
      return null;
    }
  }

  /** Accepts JSON text or a data URL. */
  async importSave(filePath: string): Promise<GameWorld | null> {
    try {
      return run<GameWorld | null>('importSave', { source: filePath });
    } catch (error) {
      console.error('Failed to import save:', error);
      return null;
    }
  }

  async clearAllData(): Promise<void> {
    try {
      run('clearAllData');
    } catch (error) {
      console.error('Failed to clear data:', error);
    }
  }

  public async saveSetting(key: string, value: string): Promise<void> {
    try {
      run('saveSetting', { key, value });
    } catch (error) {
      console.error(`Failed to save setting ${key}:`, error);
    }
  }

  public async getSetting(key: string): Promise<string | null> {
    try {
      return run<string | null>('getSetting', { key });
    } catch (error) {
      console.error(`Failed to get setting ${key}:`, error);
      return null;
    }
  }

  public async saveEconomyState(state: any): Promise<void> {
    try {
      run('saveEconomyState', { state });
    } catch (error) {
      console.error('Failed to save economy state:', error);
    }
  }

  public async loadEconomyState(): Promise<any | null> {
    try {
      return run<any | null>('loadEconomyState');
    } catch (error) {
      console.error('Failed to load economy state:', error);
      return null;
    }
  }
}
