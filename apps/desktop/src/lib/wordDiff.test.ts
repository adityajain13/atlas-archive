import { expect, it } from 'vitest';
import { wordDiff } from './wordDiff';

const changed = (a: string, b: string) => wordDiff(a, b).filter((p) => p.old !== p.new);

it('finds the one word that changed in a long line', () => {
  expect(wordDiff('She told he the tide was in.', 'She told her the tide was in.')).toEqual([
    { old: 'She told', new: 'She told' },
    { old: 'he', new: 'her' },
    { old: 'the tide was in.', new: 'the tide was in.' },
  ]);
});

it('knows a split, an added and a removed word', () => {
  expect(changed('It seemed thatPell was late.', 'It seemed that Pell was late.')).toEqual([{ old: 'thatPell', new: 'that Pell' }]);
  expect(changed('He went the quay.', 'He went to the quay.')).toEqual([{ old: '', new: 'to' }]);
  expect(changed('He had had the lamp.', 'He had the lamp.')).toEqual([{ old: 'had', new: '' }]);
});

it('keeps two changes apart', () => {
  expect(changed('a teh c d fo g', 'a the c d of g')).toEqual([
    { old: 'teh', new: 'the' },
    { old: 'fo', new: 'of' },
  ]);
});
