import { it } from 'vitest';
import { plain, withSeed, writeGolden } from '../helper';
import { EconomyManager } from '@base/src/systems/EconomyManager';
import { InventoryManager } from '@base/src/systems/InventoryManager';
import { TimeSystem } from '@base/src/systems/TimeSystem';

const tzAt = (now: number) => -new Date(now).getTimezoneOffset();
const midAt = (now: number) => new Date(now).setHours(0, 0, 0, 0);

function run(input: { seed: number; start: number; ops: any[] }) {
  return withSeed(input.seed, () => {
    Date.now = () => input.start;
    const time = new TimeSystem();
    const inv = new InventoryManager();
    const eco = new EconomyManager(inv, time);
    const out: any[] = [];
    const snap = (result: any) => out.push(plain({
      result, eco: eco.save(), coins: eco.getCurrencyAmount('coins'), gems: eco.getCurrencyAmount('gems'),
      inv: inv.getInventory('player_main'), time: time.getCurrentTime(),
    }));
    snap(null);
    for (const op of input.ops) {
      let result: any = null;
      Date.now = () => op.now;
      switch (op.op) {
        case 'setTime': { const s = time.save(); s.time.gameTime = op.gameTime; s.time.day = op.day; s.time.isNewDay = op.isNewDay; time.load(s); break; }
        case 'tUpdate': time.update(16); break;
        case 'addItem': inv.addItem('player_main', op.item, op.qty); break;
        case 'buy': result = eco.buyItem(op.shop, op.id, op.qty); break;
        case 'sell': result = eco.sellItem(op.shop, op.id, op.qty); break;
        case 'note': eco.noteSale(op.id, op.qty, op.day); break;
        case 'update': eco.update(16); break;
        case 'addCur': result = eco.addCurrency(op.id, op.amount); break;
        case 'remCur': result = eco.removeCurrency(op.id, op.amount); break;
        case 'quote': result = eco.quoteSellPrice(op.base, op.id, op.qty, op.mult); break;
        case 'demand': result = [eco.getDemandMultiplier(op.id), eco.getRecentSoldQuantity(op.id)]; break;
        case 'stats': result = eco.getEconomyStats(); break;
        case 'history': result = [eco.getTransactionHistory(op.limit), eco.getPriceHistory(op.id), eco.getShop(op.shop)?.id ?? null, eco.getAllShops().length, eco.getCurrencyAmount(op.id)]; break;
        case 'reload': { const s = JSON.parse(JSON.stringify(eco.save())); eco.load(s); break; }
      }
      snap(result);
    }
    return out;
  });
}

it('economy manager golden', () => {
  const crops = [
    { id: 'wheat', name: 'Wheat', type: 'crop', quantity: 1, sellValue: 7, spriteId: 'w', rarity: 'common' },
    { id: 'egg', name: 'Egg', type: 'animal_product', quantity: 1, sellValue: 13, spriteId: 'e', rarity: 'uncommon' },
  ];
  const cases: any[] = [];
  [Date.UTC(2024, 4, 3, 9, 0), Date.UTC(2024, 8, 21, 15, 0)].forEach((start, k) => {
    const ops: any[] = [];
    let now = start;
    let day = 19800 + k;
    const shopIds = ['wheat_seeds', 'carrot_seeds', 'tomato_seeds', 'corn_seeds', 'basic_fertilizer', 'watering_can', 'nope'];
    for (let i = 0; i < 90; i++) {
      now += [5_000, 3 * 3600_000, 26 * 3600_000][i % 3];
      const open = i % 5 !== 0;
      ops.push({ op: 'setTime', gameTime: open ? 600 + (i * 37) % 700 : 120, day: day + Math.floor(i / 4), isNewDay: i % 6 === 0, now });
      if (i % 3 === 0) ops.push({ op: 'update', now });
      if (i % 4 === 1) ops.push({ op: 'addItem', item: crops[i % 2], qty: 1 + (i % 9), now });
      ops.push({ op: 'buy', shop: i % 17 === 4 ? 'zzz' : 'general_store', id: shopIds[i % 7], qty: 1 + (i % 4) * 3, now });
      ops.push({ op: 'sell', shop: 'general_store', id: ['wheat', 'egg', 'wheat_seeds'][i % 3], qty: 1 + (i % 5), now });
      if (i % 6 === 2) ops.push({ op: 'note', id: 'milk', qty: 3.9, now }, { op: 'note', id: 'wheat', qty: 2, day: day - 3, now });
      if (i % 7 === 3) ops.push({ op: 'quote', base: 10, id: 'wheat', qty: 2, now }, { op: 'quote', base: 10, id: 'egg', qty: Infinity, mult: 0.5, now }, { op: 'demand', id: 'wheat', now });
      if (i % 10 === 4) ops.push({ op: 'stats', now }, { op: 'history', limit: 5, id: 'wheat', shop: 'general_store', now }, { op: 'addCur', id: 'coins', amount: 300, now }, { op: 'remCur', id: 'gems', amount: 3, now });
      if (i % 25 === 24) ops.push({ op: 'reload', now });
    }
    ops.push({ op: 'history', limit: 50, id: 'coins', shop: 'x', now }, { op: 'stats', now });
    const input = { seed: 40 + k, start, ops };
    cases.push({ input, output: run(input) });
  });
  writeGolden('economy_manager', cases);
});
