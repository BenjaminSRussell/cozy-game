import { it } from 'vitest';
import { withSeed, writeGolden, plain } from '../helper';
import { EconomySystem, demandMultiplierForVolume, volumeSoldInWindow } from '@base/src/systems/EconomySystem';

function run(input: { seed: number; ops: any[] }) {
  return withSeed(input.seed, () => {
    (EconomySystem as any).instance = undefined;
    const e: any = EconomySystem.getInstance();
    const out: any[] = [];
    const snap = (result: any) => out.push(plain({ result, save: e.getSaveData(), trend: e.state.trend, news: e.news.map((n: any) => ({ id: n.id, headline: n.headline, description: n.description, duration: n.duration, active: n.active })), day: e.day, season: e.season }));
    snap(null);
    for (const op of input.ops) {
      let result: any = null;
      Date.now = () => op.now ?? 1_700_000_000_000;
      switch (op.op) {
        case 'advance': e.advanceDay(op.season); break;
        case 'sell': result = e.sellItem(op.id, op.qty); break;
        case 'note': e.noteSale(op.id, op.qty); break;
        case 'price': result = [e.getPrice(op.id), e.getTrend(op.id), e.getDemandMultiplier(op.id), e.getRecentSoldVolume(op.id)]; break;
        case 'load': e.loadSaveData(op.data === null ? null : structuredClone(op.data)); break;
      }
      snap(result);
    }
    return out;
  });
}

it('economy system golden', () => {
  const ids = ['wheat', 'corn', 'potato', 'wood', 'stone', 'iron', 'pumpkin', 'strawberry', 'diamond', 'unknown'];
  const seasons = ['spring', 'summer', 'autumn', 'winter'];
  const cases: any[] = [];
  for (const seed of [1, 2, 3, 4, 5]) {
    const ops: any[] = [];
    for (let i = 0; i < 70; i++) {
      ops.push({ op: 'advance', season: seasons[Math.floor(i / 5) % 4], now: 1_700_000_000_000 + i });
      if (i % 3 === 0) ops.push({ op: 'sell', id: ids[i % 10], qty: 1 + (i % 12) });
      if (i % 4 === 1) ops.push({ op: 'note', id: ids[(i * 3) % 10], qty: (i % 5) + 0.7 });
      if (i % 5 === 2) for (const id of ids) ops.push({ op: 'price', id });
    }
    ops.push({ op: 'note', id: 'wheat', qty: -4 }, { op: 'note', id: '', qty: 4 }, { op: 'sell', id: 'wheat', qty: 0 });
    ops.push({ op: 'load', data: { prices: { wheat: 42 }, day: 5, sales: [{ itemId: 'wheat', day: 3, quantity: 10 }] } });
    ops.push({ op: 'price', id: 'wheat' }, { op: 'load', data: null }, { op: 'load', data: { day: 'x', sales: 'y' } }, { op: 'advance', season: 'winter' });
    cases.push({ input: { seed, ops }, output: run({ seed, ops }) });
  }
  const vols = [0, 1, 2.9, 10, 25, 26, 50, 100, -1, 0.5, 13];
  vols.forEach((v) => cases.push({ input: { mult: v }, output: demandMultiplierForVolume(v) }));
  const sales = [{ day: 1, quantity: 3 }, { day: 5, quantity: 4 }, { day: 9, quantity: 2 }, { day: 10, quantity: -1 }, { day: 2, quantity: 5 }];
  for (const t of [1, 5, 8, 9, 12]) cases.push({ input: { sales, today: t }, output: volumeSoldInWindow(sales, t) });
  writeGolden('economy_system', cases);
});
