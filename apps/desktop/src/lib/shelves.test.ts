import { expect, it } from 'vitest';
import type { FicSummary, SeriesPart } from '../api/types';
import { applyFilters, parseFilters, serializeFilters } from './filters';
import { makeFic } from './fixtures';
import { pickOne } from './pickFor';
import { nextInSeries, seriesIn } from './series';
import { shelvesOf, type ShelfOrder } from './shelves';
import { lifetime } from './stats';

const part = (name: string, no: number, number: string | null = '7'): SeriesPart => ({ number, name, part: no });
const lamp = { id: 1, name: 'Lamp', colour: '#111111' };
const tide = { id: 2, name: 'Tide', colour: '#222222' };
const fics: FicSummary[] = [
  makeFic({ id: 1, title: 'Zinc', series: [part('Harbour', 1)], fandoms: [lamp], reading_status: 'read', words: 200_000, chapters: 10, author: 'ila', shelves: ['Comfort'] }),
  makeFic({ id: 2, title: 'Amber', series: [part('Harbour', 2)], fandoms: [lamp, tide], reading_status: 'to_read', words: 3000, shelves: ['Comfort', 'Plane'] }),
  makeFic({ id: 3, title: 'Birch', series: [part('Harbour', 4)], fandoms: [lamp], reading_status: 'to_read', words: 90_000, shelves: [] }),
  makeFic({ id: 4, title: 'Beacon', series: [], fandoms: [], reading_status: 'read', words: 70_000, chapters: 5, author: 'ila', shelves: [] }),
  makeFic({ id: 5, title: 'Gone', series: [], fandoms: [tide], reading_status: 'read', words: 1, removed: true, shelves: ['Old'] }),
];
const titles = (list: FicSummary[]) => list.map((f) => f.title);

it('groups the library three ways, with the parts of a series together and each shelf sorted its own way', () => {
  const by = (g: 'status' | 'fandoms' | 'mine', sorts = {}) => shelvesOf(fics, g, sorts).map((s) => [s.title, titles(s.list)]);
  expect(by('status')).toEqual([
    ['To read', ['Amber', 'Birch']],
    ['Read', ['Beacon', 'Zinc']],
  ]);
  // Amber sorts first and brings its series along, in its order.
  expect(by('fandoms')).toEqual([
    ['Lamp', ['Zinc', 'Amber', 'Birch']],
    ['Tide', ['Amber']],
    ['No fandom', ['Beacon']],
  ]);
  expect(by('mine')).toEqual([
    ['Comfort', ['Zinc', 'Amber']],
    ['Plane', ['Amber']],
    ['Not on a shelf of yours', ['Beacon', 'Birch']],
  ]);
  expect(by('fandoms', { 'fandom-1': 'short' })[0]).toEqual(['Lamp', ['Amber', 'Birch', 'Zinc']]);
});

it('puts the shelves themselves in the order that was chosen, with the leftovers last', () => {
  const at = (id: number, name: string, read: number, unread: number, last: string | null) =>
    [...Array(read + unread)].map((_, i) => makeFic({ id: id * 100 + i, title: `${name} ${i}`, fandoms: [{ id, name, colour: '#111111' }], reading_status: i < read ? 'read' : 'to_read', last_read_at: i === 0 ? last : null }));
  const list = [...at(1, 'Tide', 2, 0, '2026-01-01'), ...at(2, 'Lamp', 1, 3, '2026-03-01'), ...at(3, 'Oak', 0, 3, null), makeFic({ id: 9, title: 'Lone' })];
  const order = (o?: ShelfOrder) => shelvesOf(list, 'fandoms', {}, o).map((s) => s.title);
  expect(order()).toEqual(['Lamp', 'Oak', 'Tide', 'No fandom']);
  expect(order('fewest')).toEqual(['Tide', 'Oak', 'Lamp', 'No fandom']);
  expect(order('name')).toEqual(['Lamp', 'Oak', 'Tide', 'No fandom']);
  expect(order('read')).toEqual(['Tide', 'Lamp', 'Oak', 'No fandom']);
  expect(order('unread')).toEqual(['Oak', 'Lamp', 'Tide', 'No fandom']);
  expect(order('recent')).toEqual(['Lamp', 'Tide', 'Oak', 'No fandom']);
});

it('finds series links, the next part, and the fics of one series or shelf in All fics', () => {
  expect(seriesIn('x https://archiveofourown.org/series/12?page=2 http://www.archiveofourown.org/series/12 https://archiveofourown.org/works/3')).toEqual(['12']);
  expect(nextInSeries(fics, 1)).toMatchObject({ fic: { id: 2 }, missing: false });
  expect(nextInSeries(fics, 2)).toMatchObject({ fic: { id: 3 }, missing: true });
  expect(nextInSeries(fics, 3)).toBeNull();
  const only = (q: string) => titles(applyFilters(fics, parseFilters(new URLSearchParams(q))));
  expect(only('series=7')).toEqual(['Zinc', 'Amber', 'Birch']);
  expect(only('shelf=Plane')).toEqual(['Amber']);
  expect(only('shelf=none')).toEqual(['Beacon', 'Birch']);
  expect(only('q=harbour')).toHaveLength(3);
  expect(serializeFilters(parseFilters(new URLSearchParams('shelf=Plane&series=7'))).toString()).toBe('shelf=Plane&series=7');
});

it('picks an unread fic, the first unread part of its series, and not the same one twice', () => {
  const any = { lengths: [], fandoms: [], unread: true };
  expect(pickOne(fics, any, new Set(), () => 0.99)?.id).toBe(2);
  expect(pickOne(fics, { ...any, unread: false }, new Set([1, 2, 3]), () => 0)?.id).toBe(4);
  expect(pickOne(fics, { ...any, lengths: ['over200'] }, new Set())).toBeNull();
  expect(pickOne(fics, { ...any, fandoms: ['2'] }, new Set([2]), () => 0)?.id).toBe(2);
});

it('counts everything read once', () => {
  const s = lifetime(fics);
  expect([s.fics, s.words, s.chapters]).toEqual([2, 270_000, 15]);
  expect(s.authors).toEqual([{ name: 'ila', fics: 2, words: 270_000 }]);
  expect(s.longest.map((f) => f.id)).toEqual([1, 4]);
});
