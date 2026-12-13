import type { Season } from '../types/game';
import { call, callPure } from '../wasm';

/**
 * Market simulation. The rules (prices, demand window, news, seeded randomness) live in Rust
 * (crates/cozy-core economy_system); this singleton is a thin handle on the shared WASM game.
 */

export interface MarketItem {
    id: string;
    name: string;
    basePrice: number;
    elasticity: number;
    volatility: number;
    category: 'staple' | 'luxury' | 'material';
}

export interface MarketState {
    inventory: Record<string, number>;
    prices: Record<string, number>;
    trend: Record<string, 'up' | 'down' | 'stable'>;
    history: Record<string, number[]>;
}

export interface Contract {
    id: string;
    requester: string;
    item: string;
    quantity: number;
    qualityMin: number;
    reward: number;
    deadline: number;
}

/** In-game days of player sales that still move the sell price. */
export const DEMAND_WINDOW_DAYS = 7;

export function demandMultiplierForVolume(volume: number): number {
    return callPure<number>('economy', 'demandMultiplierForVolume', { volume });
}

export function volumeSoldInWindow(
    sales: readonly { day: number; quantity: number }[],
    today: number,
    windowDays = DEMAND_WINDOW_DAYS,
): number {
    return callPure<number>('economy', 'volumeSoldInWindow', { sales, today, windowDays });
}

export class EconomySystem {
    private static instance: EconomySystem;

    private constructor() {}

    public static getInstance(): EconomySystem {
        if (!EconomySystem.instance) {
            EconomySystem.instance = new EconomySystem();
        }
        return EconomySystem.instance;
    }

    private rpc<T>(func: string, args?: Record<string, unknown>): T {
        return call<T>('economy', func, args);
    }

    public advanceDay(currentSeason: Season) {
        call('store', 'set_now', Date.now());
        this.rpc('advanceDay', { season: currentSeason });
    }

    public getPrice(itemId: string): number {
        return this.rpc<number>('getPrice', { itemId });
    }

    public getTrend(itemId: string): 'up' | 'down' | 'stable' {
        return this.rpc<'up' | 'down' | 'stable'>('getTrend', { itemId });
    }

    public sellItem(itemId: string, quantity: number): number {
        return this.rpc<number>('sellItem', { itemId, quantity });
    }

    public noteSale(itemId: string, quantity: number): void {
        this.rpc('noteSale', { itemId, quantity });
    }

    public getRecentSoldVolume(itemId: string): number {
        return this.rpc<number>('getRecentSoldVolume', { itemId });
    }

    public getDemandMultiplier(itemId: string): number {
        return this.rpc<number>('getDemandMultiplier', { itemId });
    }

    public getSaveData() {
        return this.rpc<{
            inventory: Record<string, number>;
            prices: Record<string, number>;
            history: Record<string, number[]>;
            sales: { itemId: string; day: number; quantity: number }[];
            day: number;
        }>('getSaveData');
    }

    public loadSaveData(data: any) {
        this.rpc('loadSaveData', data ?? {});
    }
}
