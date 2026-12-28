import { expect, it } from 'vitest';
import type { FandomRow } from '../api/types';
import { similarFandoms } from './fandomGroups';
import { joinPairings, splitPairings, tidyPairing } from './pairings';

const rows = (...names: string[]): FandomRow[] => names.map((name, i) => ({ id: i + 1, name, colour: '#1d2f4a', fics: 1, merged: [] }));
const seen = (...names: string[]) => similarFandoms(rows(...names)).map((g) => [g.name, g.rows.length]);

it('finds the fandoms that go by several names', () => {
  expect(seen('Star Wars', 'Star Wars: The Clone Wars', 'Star Trek', 'Star Trek: Voyager', 'Tidewatch')).toEqual([
    ['Star Wars', 2],
    ['Star Trek', 2],
  ]);
  expect(seen('The Avengers (Marvel Movies)', 'Iron Man', 'Post-Avengers: Age of Ultron (Movie)')).toEqual([['Marvel Cinematic Universe', 3]]);
  expect(seen('Quay Song', 'Quay Song: The Return')).toEqual([['Quay Song', 2]]);
});

it('does not join fandoms that only share a word', () => {
  expect(seen('Star Trek', 'Star Wars', 'The Star', 'Stargate', 'Quay Song', 'Quay Bay', 'Iron Fist')).toEqual([]);
});

it('keeps several pairings in one line', () => {
  expect(splitPairings('Ada / Ben, Cara / Dev')).toEqual(['Ada / Ben', 'Cara / Dev']);
  expect(splitPairings(null)).toEqual([]);
  expect(joinPairings([])).toBeNull();
  expect(tidyPairing(' Ada/Ben ')).toBe('Ada / Ben');
});
