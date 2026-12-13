import { it } from 'vitest';
import { plain, withSeed, writeGolden } from '../helper';
import { TimeSystem } from '@base/src/systems/TimeSystem';

const tzAt = (now: number) => -new Date(now).getTimezoneOffset();
const midAt = (now: number) => new Date(now).setHours(0, 0, 0, 0);
const H = 3600_000;
const D = 24 * H;

function scenario(seed: number, start: number, deltas: number[]) {
  const ops: any[] = [{ op: 'new', now: start, tz: tzAt(start), mid: midAt(start) }];
  let now = start;
  deltas.forEach((d, i) => {
    now += d;
    ops.push({ op: 'update', now, tz: tzAt(now), mid: midAt(now) });
    if (i % 3 === 0) ops.push({ op: 'mineRock', id: `rock_${i % 7}`, now });
    if (i % 4 === 1) ops.push({ op: 'excavate', id: `fossil_${i % 5}`, now });
    if (i % 5 === 2) ops.push({ op: 'advance' });
    if (i % 7 === 3) ops.push({ op: 'setCal', season: ['spring', 'summer', 'autumn', 'winter'][i % 4], day: [27, 28, 0, 99, 5.7][i % 5] });
  });
  return { seed, ops };
}

function run(input: { seed: number; ops: any[] }) {
  return withSeed(input.seed, () => {
    let sys!: TimeSystem;
    const out: any[] = [];
    for (const op of input.ops) {
      let result: unknown = null;
      if (op.op === 'new') {
        Date.now = () => op.now;
        sys = new TimeSystem();
      } else if (op.op === 'update') {
        Date.now = () => op.now;
        sys.update(16);
      } else if (op.op === 'mineRock') {
        Date.now = () => op.now;
        result = sys.mineRock(op.id);
      } else if (op.op === 'excavate') {
        Date.now = () => op.now;
        result = sys.excavateFossil(op.id);
      } else if (op.op === 'advance') {
        result = sys.advanceSeasonCalendar();
      } else if (op.op === 'setCal') {
        sys.setSeasonCalendar(op.season, op.day);
      }
      out.push(plain({
        result,
        save: sys.save(),
        timeString: sys.getTimeString(),
        morning: sys.isMorning(),
        evening: sys.isEvening(),
        rocks: sys.getAvailableRocks().length,
        fossils: sys.getAvailableFossils().length,
      }));
    }
    return out;
  });
}

it('time golden', () => {
  const starts = [Date.UTC(2024, 2, 1, 5, 0), Date.UTC(2024, 11, 31, 23, 30), Date.UTC(2025, 6, 15, 12, 0), Date.UTC(2023, 9, 29, 22, 0)];
  const deltas = [[1000, 20 * 60_000, 3 * H, 5 * H, D, 90_000, 2 * D, 11 * H, 40 * D, 6 * H],
    [30_000, 12 * H, 13 * H, 7 * D, 59_000, 1 * H, 31 * D, 9 * H]];
  const cases = starts.flatMap((s, i) => deltas.map((d, j) => {
    const input = scenario(11 + i * 10 + j, s, d);
    return { input, output: run(input) };
  }));
  writeGolden('time', cases);
});
