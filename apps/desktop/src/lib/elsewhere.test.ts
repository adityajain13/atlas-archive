import { expect, it } from 'vitest';
import { knownTitle, searchUrl, sitesToTry } from './elsewhere';

it('makes a search on the other site from a title', () => {
  expect(sitesToTry('ffnet')).toEqual(['ao3']);
  expect(sitesToTry('ao3')).toEqual(['ffnet']);
  expect(sitesToTry('other')).toEqual(['ao3', 'ffnet']);
  expect(searchUrl('ao3', 'Lamps & Quays: Part 2')).toBe('https://archiveofourown.org/works/search?work_search%5Btitle%5D=Lamps%20Quays%20Part%202');
  expect(searchUrl('ffnet', 'Tin Crown')).toBe('https://www.fanfiction.net/search/?ready=1&type=story&keywords=Tin%20Crown');
  expect(searchUrl('ao3', null)).toBe('https://archiveofourown.org/works/search');
});

it('knows a title from the entry or from the address', () => {
  expect(knownTitle('Tin Crown', null)).toBe('Tin Crown');
  expect(knownTitle('FF.net story 12', 'https://www.fanfiction.net/s/12/1/Tin-Crown')).toBe('Tin Crown');
  expect(knownTitle('FF.net story 12', 'https://www.fanfiction.net/s/12')).toBeNull();
});
