import { it } from 'vitest';
import { writeGolden } from '../helper';
import * as D from '@base/src/components/dialogueScript';

it('dialogue_script golden', () => {
  const cases: { input: any; output: any }[] = [];
  const add = (input: any, output: any) => cases.push({ input, output });
  const lines = ['', 'abcdefghijklmnopqrstuvwxyz0123', 'Hi there!', 'tea \u{1F375} time'];
  const nums = [0, 1, 4, 15, 29, 30, 99, -3, 2.9, Number.NaN, Number.POSITIVE_INFINITY];
  for (const v of ['neutral', 'happy', 'surprised', 'sad', 'angry', undefined, '']) add({ fn: 'expression', value: v }, D.dialogueExpression(v as any));
  for (const ms of [0, -5, Number.NaN, 33, 34, 500, 999, 1000, 12345.6, Number.POSITIVE_INFINITY]) add({ fn: 'chars', elapsedMs: ms }, D.dialogueCharsForElapsed(ms));
  for (const line of lines) for (const typed of nums) for (const rm of [false, true]) {
    if (typed === Number.POSITIVE_INFINITY) continue;
    add({ fn: 'reveal', line, typed, reducedMotion: rm }, D.revealedDialogueText(line, typed, rm));
  }
  for (const i of [0, 1, 9]) add({ fn: 'label', index: i, label: 'Branch' }, D.dialogueOptionLabel(i, 'Branch'));
  for (const len of [0, 5, 30, 2.5, -4, Number.NaN]) for (const rev of nums) for (const opt of [false, true]) {
    add({ fn: 'press', revealed: rev, lineLength: len, hasOptions: opt }, D.dialoguePressResult(rev, len, opt));
  }
  for (const len of [0, 30, 7.5, Number.NaN]) for (const cur of nums) for (const el of [0, 5, 31, Number.NaN, -1]) {
    add({ fn: 'next', current: cur, elapsedCount: el, lineLength: len }, D.nextTypedCount(cur, el, len));
  }
  writeGolden('dialogue_script', cases);
});
