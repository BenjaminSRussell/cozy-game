import { call, game } from '../wasm';

/**
 * Cozy Wind System (shell). The wind field and ambient particles are simulated in Rust
 * (crates/cozy-core/src/wind_system.rs, shared wasm `Game`); this class keeps the singleton API and the
 * Web Audio loop (playback stays in TypeScript).
 */

export interface WindVector {
    x: number;
    y: number;
    strength: number; // 0.0 to 1.0
}

export interface WindParticle {
    id: number;
    x: number;
    y: number;
    z: number;
    vx: number;
    vy: number;
    vz: number;
    life: number;
    maxLife: number;
    type: 'dandelion' | 'leaf' | 'pollen' | 'exhaust';
    scale: number;
    rotation: number;
    rotationSpeed: number;
}

export class WindSystem {
    private static instance: WindSystem;
    private audioContext: AudioContext | null = null;
    /** Playing loop, if any. A second enable() must not start another node. */
    private windSource: AudioBufferSourceNode | null = null;
    private windGain: GainNode | null = null;

    private constructor() { }

    static getInstance(): WindSystem {
        if (!this.instance) {
            this.instance = new WindSystem();
        }
        return this.instance;
    }

    /**
     * Resume wind motion and start the synthesized ambient loop.
     * Calling this while the loop is already playing does not stack a second node.
     */
    enable(): void {
        call('wind', 'enable');
        this.startWindAudio();
    }

    /**
     * Freeze wind motion and stop the ambient wind Audio node.
     */
    disable(): void {
        call('wind', 'disable');
        this.stopWindAudio();
    }

    /**
     * Halt sway and stop the wind Audio node. Same contract as disable().
     */
    stop(): void {
        call('wind', 'stop');
        this.stopWindAudio();
    }

    /**
     * Advance the wind field and particles.
     * @param dt Delta time in seconds
     */
    update(dt: number): void {
        game().wind_update(dt);
    }

    /**
     * Manually add a particle (e.g. from vehicle exhaust)
     */
    addParticle(particle: Omit<WindParticle, 'id'>): void {
        call('wind', 'addParticle', particle);
    }

    /**
     * Wind vector at a world position (direct wasm call, no JSON: runs per crop per frame).
     */
    getWindAt(x: number, y: number): WindVector {
        const v = game().wind_at(x, y);
        return { x: v[0], y: v[1], strength: v[2] };
    }

    /**
     * Get all active particles for rendering
     */
    getParticles(): WindParticle[] {
        return call<WindParticle[]>('wind', 'getParticles');
    }

    /**
     * One AudioContext for this system. Missing or blocked hosts stay silent.
     */
    private ensureAudioContext(): AudioContext | null {
        if (this.audioContext) return this.audioContext;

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
        return this.audioContext;
    }

    /**
     * Looping filtered noise. No recorded sample. No-op if a loop is already running.
     */
    private startWindAudio(): void {
        if (this.windSource) return;

        const ctx = this.ensureAudioContext();
        if (!ctx) return;

        const rate = ctx.sampleRate > 0 ? ctx.sampleRate : 44100;
        const samples = game().synth('ambientWind', 1, rate, '');
        const buffer = ctx.createBuffer(1, samples.length, rate);
        buffer.getChannelData(0).set(samples);

        const gain = ctx.createGain();
        gain.gain.value = 0.3;
        gain.connect(ctx.destination);

        const source = ctx.createBufferSource();
        source.buffer = buffer;
        source.loop = true;
        source.connect(gain);

        try {
            source.start();
        } catch {
            try { source.disconnect(); } catch { /* already disconnected */ }
            try { gain.disconnect(); } catch { /* already disconnected */ }
            return;
        }

        this.windSource = source;
        this.windGain = gain;
    }

    /**
     * Stop the wind Audio node once. A second call is a no-op so stop() does not throw.
     */
    private stopWindAudio(): void {
        const source = this.windSource;
        const gain = this.windGain;
        this.windSource = null;
        this.windGain = null;
        if (!source) return;

        try {
            source.stop();
        } catch {
            // Already stopped, or start() never succeeded.
        }
        try {
            source.disconnect();
        } catch {
            // Already disconnected.
        }
        if (gain) {
            try {
                gain.disconnect();
            } catch {
                // Already disconnected.
            }
        }
    }
}
