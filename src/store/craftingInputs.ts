import type { Item } from '../types/game';
import { callPure } from '../wasm';

type CraftingStack = Pick<Item, 'id' | 'type' | 'name' | 'quantity'>;

/** Rust-backed (crates/cozy-core crafting_inputs): units of a recipe input held across matching stacks. */
export function countCraftingInput(inventory: readonly CraftingStack[], inputId: string): number {
  return callPure<number>('crafting', 'count', { inventory, inputId });
}

/** True when the inventory can pay the full recipe input cost. */
export function hasCraftingInputs(inventory: readonly CraftingStack[], inputs: Record<string, number>): boolean {
  return callPure<boolean>('crafting', 'has', { inventory, inputs });
}

/** Inventory after paying the recipe inputs, or null when it cannot pay. */
export function consumeCraftingInputs<T extends CraftingStack>(
  inventory: readonly T[],
  inputs: Record<string, number>,
): T[] | null {
  return callPure<T[] | null>('crafting', 'consume', { inventory, inputs });
}
