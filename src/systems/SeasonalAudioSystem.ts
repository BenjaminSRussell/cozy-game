import { AudioManager } from './AudioManager';
import { game } from '../wasm';
import { canonicalSeason, isCricketHour, isRainyWeather, isPlayerIndoors, type BgmSeason } from '../wasm/ui';

/**
 * Season/weather/hour classification, the indoor test and all sample synthesis run in Rust
 * (crates/cozy-core/src/seasonal_audio_system.rs via src/wasm/ui.ts and the wasm `Game.synth`).
 * This file keeps only the Web Audio graph, gain fades and the mute button.
 */
export { canonicalSeason, isCricketHour, isRainyWeather, isPlayerIndoors };
export type { BgmSeason };

/** Outdoor bed vs the ducked level used while the player is indoors. */
export const OUTDOOR_MUSIC_GAIN = 0.22;
export const INDOOR_MUSIC_GAIN = 0.05;
export const MUSIC_FADE_SECONDS = 0.8;

export interface SeasonalAudioState {
  season: string;
  weather?: string;
  /** Hour of the game day, 0–24. */
  hour?: number;
  indoors?: boolean;
}

interface PlayingNode {
  source: AudioBufferSourceNode;
  gain: GainNode;
  filter: BiquadFilterNode | null;
}

/** Mono bed synthesized by the Rust core. */
type Bed = 'bgm' | 'rain' | 'wind' | 'crickets' | 'thunder';

export class SeasonalAudioSystem {
  private audioContext: AudioContext | null = null;
  private masterGain: GainNode | null = null;
  private musicGain: GainNode | null = null;
  private musicSource: AudioBufferSourceNode | null = null;
  private rain: PlayingNode | null = null;
  private wind: PlayingNode | null = null;
  private crickets: PlayingNode | null = null;
  private thunder: PlayingNode | null = null;
  private season = '';
  private weather = '';
  private hour = 12;
  private indoors = false;
  private muted = false;
  private nextThunderAt = 0;
  private ownedButton: HTMLButtonElement | null = null;
  private muteControlReady = false;

  /**
   * Drive every bed from the current world.
   * Same inputs do not stack another loop.
   */
  public update(state: SeasonalAudioState): void {
    this.ensureMuteButton();
    const ctx = this.ensureContext();
    if (ctx) this.ensureGraph(ctx);
    if (typeof state.indoors === 'boolean') this.setIndoors(state.indoors);
    if (state.hour !== undefined) this.applyHour(state.hour);
    if (state.weather !== undefined) this.applyWeather(state.weather);
    if (state.season !== undefined) this.applySeason(state.season);
    if (isRainyWeather(this.weather)) this.maybeThunder(false);
  }

  /** Season-only entry used by the 3D renderer. Weather and hour stay as last set. */
  public updateSeason(season: string): void {
    this.update({ season });
  }

  public setIndoors(indoors: boolean): void {
    if (this.indoors === indoors) return;
    this.indoors = indoors;
    if (this.audioContext && this.musicSource && this.musicGain) {
      this.fadeMusic(this.audioContext, false);
    }
  }

  public mute(): void {
    this.muted = true;
    this.setMaster(0);
    this.syncOwnedButton();
  }

  public unmute(): void {
    this.muted = false;
    this.setMaster(1);
    this.syncOwnedButton();
  }

  public isMuted(): boolean {
    return this.muted;
  }

  /** Resume a suspended context after a user gesture. Does not start a new loop. */
  public resume(): void {
    const ctx = this.ensureContext();
    if (ctx) this.resumeContext(ctx);
  }

  /** Stop every loop. Mute state is kept so the next update stays silent until unmute. */
  public stop(): void {
    this.stopMusicSource();
    this.stopRain();
    this.stopWind();
    this.stopCrickets();
    this.stopThunder();
  }

  private applySeason(season: string): void {
    const next = canonicalSeason(season);
    if (this.season !== next || !this.musicSource) {
      this.season = next;
      this.startMusic(next);
    }
    if (next === 'autumn' || next === 'winter') this.startWind();
    else this.stopWind();
  }

  private applyWeather(weather: string): void {
    const next = weather.trim().toLowerCase();
    const changed = next !== this.weather;
    this.weather = next;
    if (isRainyWeather(next)) {
      if (changed || !this.rain) this.startRain();
      if (changed) this.maybeThunder(true);
      return;
    }
    if (changed) {
      this.stopRain();
      this.stopThunder();
      this.nextThunderAt = 0;
    }
  }

  private applyHour(hour: number): void {
    this.hour = hour;
    if (isCricketHour(hour)) this.startCrickets();
    else this.stopCrickets();
  }

  private ensureContext(): AudioContext | null {
    if (this.audioContext) {
      this.resumeContext(this.audioContext);
      return this.audioContext;
    }
    const scope = globalThis as typeof globalThis & {
      AudioContext?: new () => AudioContext;
      webkitAudioContext?: new () => AudioContext;
    };
    const AudioCtx = scope.AudioContext ?? scope.webkitAudioContext;
    if (typeof AudioCtx !== 'function') return null;
    try {
      this.audioContext = new AudioCtx();
    } catch {
      return null;
    }
    this.resumeContext(this.audioContext);
    return this.audioContext;
  }

  private resumeContext(ctx: AudioContext): void {
    if (ctx.state !== 'suspended') return;
    const pending = ctx.resume();
    if (pending && typeof pending.catch === 'function') void pending.catch(() => undefined);
  }

  private ensureGraph(ctx: AudioContext): void {
    if (!this.masterGain) {
      this.masterGain = ctx.createGain();
      this.setAt(this.masterGain.gain, this.muted ? 0 : 1, ctx.currentTime || 0);
      this.masterGain.connect(ctx.destination);
    }
    if (!this.musicGain) {
      this.musicGain = ctx.createGain();
      this.setAt(this.musicGain.gain, 0.0001, ctx.currentTime || 0);
      this.musicGain.connect(this.masterGain);
    }
  }

  private setMaster(level: number): void {
    const param = this.masterGain?.gain;
    if (!param) return;
    const now = this.audioContext?.currentTime || 0;
    if (typeof param.cancelScheduledValues === 'function') param.cancelScheduledValues(now);
    this.setAt(param, level, now);
  }

  private setAt(param: AudioParam, value: number, time: number): void {
    if (typeof param.setValueAtTime === 'function') param.setValueAtTime(value, time);
    else param.value = value;
  }

  private fadeMusic(ctx: AudioContext, fromSilent: boolean): void {
    const param = this.musicGain?.gain;
    if (!param) return;
    const target = this.indoors ? INDOOR_MUSIC_GAIN : OUTDOOR_MUSIC_GAIN;
    const now = ctx.currentTime || 0;
    if (typeof param.cancelScheduledValues === 'function') param.cancelScheduledValues(now);
    const current = typeof param.value === 'number' && param.value > 0 ? param.value : target;
    const start = fromSilent ? 0.0001 : Math.max(0.0001, current);
    this.setAt(param, start, now);
    const end = now + MUSIC_FADE_SECONDS;
    if (typeof param.linearRampToValueAtTime === 'function') param.linearRampToValueAtTime(target, end);
    else param.value = target;
  }

  private makeBuffer(ctx: AudioContext, seconds: number, bed: Bed, season = ''): AudioBuffer | null {
    const rate = ctx.sampleRate > 0 ? ctx.sampleRate : 44100;
    const samples = game().synth(bed, seconds, rate, season);
    let buffer: AudioBuffer;
    try {
      buffer = ctx.createBuffer(1, samples.length, rate);
    } catch {
      return null;
    }
    buffer.getChannelData(0).set(samples);
    return buffer;
  }

  private startMusic(season: BgmSeason): void {
    const ctx = this.ensureContext();
    if (!ctx) return;
    this.ensureGraph(ctx);
    if (!this.musicGain) return;
    const buffer = this.makeBuffer(ctx, 2, 'bgm', season);
    if (!buffer) return;
    this.stopMusicSource();
    const source = ctx.createBufferSource();
    source.buffer = buffer;
    source.loop = true;
    source.connect(this.musicGain);
    try {
      source.start(ctx.currentTime || 0);
    } catch {
      try { source.disconnect(); } catch { /* already disconnected */ }
      return;
    }
    this.musicSource = source;
    this.fadeMusic(ctx, true);
  }

  private startRain(): void {
    if (this.rain) return;
    this.rain = this.startBed(1, 0.2, { type: 'lowpass', frequency: 900 }, 'rain');
  }

  private startWind(): void {
    if (this.wind) return;
    this.wind = this.startBed(2, 0.12, { type: 'lowpass', frequency: 420 }, 'wind');
  }

  private startCrickets(): void {
    if (this.crickets) return;
    this.crickets = this.startBed(1, 0.08, null, 'crickets');
  }

  private maybeThunder(force: boolean): void {
    if (!isRainyWeather(this.weather)) return;
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime || 0;
    if (!force && now < this.nextThunderAt) return;
    this.stopThunder();
    this.thunder = this.startBed(0.7, 0.4, null, 'thunder', false);
    this.nextThunderAt = now + 7;
  }

  private startBed(
    seconds: number,
    gainValue: number,
    filterSpec: { type: BiquadFilterType; frequency: number } | null,
    bed: Bed,
    loop = true,
  ): PlayingNode | null {
    const ctx = this.ensureContext();
    if (!ctx || !this.masterGain) return null;
    const buffer = this.makeBuffer(ctx, seconds, bed);
    if (!buffer) return null;
    const now = ctx.currentTime || 0;
    const gain = ctx.createGain();
    this.setAt(gain.gain, gainValue, now);
    gain.connect(this.masterGain);
    let filter: BiquadFilterNode | null = null;
    const source = ctx.createBufferSource();
    source.buffer = buffer;
    source.loop = loop;
    if (filterSpec) {
      filter = ctx.createBiquadFilter();
      filter.type = filterSpec.type;
      this.setAt(filter.frequency, filterSpec.frequency, now);
      if (typeof filter.Q.setValueAtTime === 'function') filter.Q.setValueAtTime(0.7, now);
      source.connect(filter);
      filter.connect(gain);
    } else {
      source.connect(gain);
    }
    try {
      source.start(now);
    } catch {
      try { source.disconnect(); } catch { /* already disconnected */ }
      try { gain.disconnect(); } catch { /* already disconnected */ }
      if (filter) {
        try { filter.disconnect(); } catch { /* already disconnected */ }
      }
      return null;
    }
    return { source, gain, filter };
  }

  private stopMusicSource(): void {
    const source = this.musicSource;
    this.musicSource = null;
    if (!source) return;
    try { source.stop(); } catch { /* already stopped */ }
    try { source.disconnect(); } catch { /* already disconnected */ }
  }

  private stopRain(): void {
    this.halt(this.rain);
    this.rain = null;
  }

  private stopWind(): void {
    this.halt(this.wind);
    this.wind = null;
  }

  private stopCrickets(): void {
    this.halt(this.crickets);
    this.crickets = null;
  }

  private stopThunder(): void {
    this.halt(this.thunder);
    this.thunder = null;
  }

  private halt(playing: PlayingNode | null): void {
    if (!playing) return;
    try { playing.source.stop(); } catch { /* already stopped */ }
    try { playing.source.disconnect(); } catch { /* already disconnected */ }
    try { playing.gain.disconnect(); } catch { /* already disconnected */ }
    if (playing.filter) {
      try { playing.filter.disconnect(); } catch { /* already disconnected */ }
    }
  }

  /**
   * One mute control for hosts that do not render their own.
   * An existing `[data-cozy-audio-mute]` button is left in place.
   */
  private ensureMuteButton(): void {
    if (this.muteControlReady || this.ownedButton) return;
    try {
      if (typeof document === 'undefined' || !document.body || typeof document.createElement !== 'function') return;
      if (document.querySelector('[data-cozy-audio-mute]')) {
        this.muteControlReady = true;
        return;
      }
      const button = document.createElement('button');
      button.type = 'button';
      button.setAttribute('data-cozy-audio-mute', 'true');
      button.style.cssText = [
        'position:fixed',
        'top:12px',
        'left:12px',
        'z-index:10000',
        'padding:8px 12px',
        'border-radius:999px',
        'border:2px solid #5D4037',
        'background:#FDFBF7',
        'color:#5D4037',
        'font:600 14px sans-serif',
        'cursor:pointer',
      ].join(';');
      button.addEventListener('click', () => {
        if (this.muted) {
          this.unmute();
          AudioManager.getInstance().unmuteAll();
        } else {
          this.mute();
          AudioManager.getInstance().muteAll();
        }
      });
      document.body.appendChild(button);
      this.ownedButton = button;
      this.muteControlReady = true;
      this.syncOwnedButton();
    } catch {
      // No DOM on this host. The game screen still exposes mute.
    }
  }

  private syncOwnedButton(): void {
    const button = this.ownedButton;
    if (!button) return;
    const label = this.muted ? 'Unmute sound' : 'Mute sound';
    button.textContent = label;
    button.setAttribute('aria-label', label);
    button.setAttribute('aria-pressed', this.muted ? 'true' : 'false');
  }
}
